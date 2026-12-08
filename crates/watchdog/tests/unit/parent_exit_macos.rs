use super::*;
use crate::supervisor::test_process_exited;
use std::io::{BufRead, BufReader, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};

const FIXTURE: &str = "parent_exit_macos::tests::parent_death_fixture";
const ROLE: &str = "TUX_TEST_PARENT_EXIT_ROLE";

fn child_pid(child: &mut Child) -> libc::pid_t {
    let mut pid = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut pid)
        .unwrap();
    pid.trim().parse().unwrap()
}

#[test]
fn parent_death_fixture() {
    match std::env::var(ROLE).as_deref() {
        Ok("parent") => {
            let output = std::io::stdin().as_fd().try_clone_to_owned().unwrap();
            let mut worker = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", FIXTURE, "--nocapture"])
                .env(ROLE, "worker")
                .env("TUX_TEST_PARENT_EXIT_PID", std::process::id().to_string())
                .stdin(Stdio::null())
                .stdout(output)
                .stderr(Stdio::null())
                .spawn()
                .unwrap();
            let _ = worker.wait();
        }
        Ok("worker") => {
            let parent: u32 = std::env::var("TUX_TEST_PARENT_EXIT_PID")
                .unwrap()
                .parse()
                .unwrap();
            exit_after_parent_death(parent, Duration::from_millis(100)).unwrap();
            crate::set_process_resource_registrar(|_| Ok(()), |_| {}).unwrap();
            let mut command = Command::new("/bin/sh");
            command
                .args(["-c", "sleep 30 & echo $!; wait"])
                .stdin(Stdio::null())
                .stdout(Stdio::piped());
            let (mut group, _group_registered) =
                crate::spawn_registered_process_group(&mut command).unwrap();
            let group_child = child_pid(&mut group);

            let mut command = Command::new("/bin/sh");
            command
                .args(["-c", "read start; sleep 30 & echo $!"])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped());
            unsafe {
                command.pre_exec(|| {
                    if libc::setsid() < 0 {
                        Err(io::Error::last_os_error())
                    } else {
                        Ok(())
                    }
                });
            }
            let mut session = command.spawn().unwrap();
            let session_registered = crate::register_process_session(session.id()).unwrap();
            session.stdin.take().unwrap().write_all(b"start\n").unwrap();
            let session_child = child_pid(&mut session);
            let wait_until = Instant::now() + Duration::from_secs(2);
            while !test_process_exited(session.id() as libc::pid_t) {
                assert!(Instant::now() < wait_until, "session leader did not exit");
                std::thread::sleep(Duration::from_millis(10));
            }
            if ParentExitResource::identity_signals_supported() {
                let status = try_reap_managed_child(session.id(), || session.try_wait()).unwrap();
                assert!(status.unwrap().success());
                // Deregistration must not lose a surviving child of a reaped leader.
                drop(session_registered);
            }
            println!(
                "\nWATCHING {} {} {} {}",
                std::process::id(),
                group.id(),
                group_child,
                session_child,
            );
            std::io::stdout().flush().unwrap();
            loop {
                std::thread::park();
            }
        }
        _ => {}
    }
}

#[test]
fn killed_guardian_exits_a_stuck_worker_and_cleans_its_registered_trees() {
    let (parent, child) = UnixStream::pair().unwrap();
    parent
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut guardian = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", FIXTURE, "--nocapture"])
        .env(ROLE, "parent")
        .stdin(OwnedFd::from(child))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut reader = BufReader::new(parent);
    let mut line = String::new();
    let pids = loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => break None,
            Ok(_) => {
                if let Some(pids) = line.strip_prefix("WATCHING ") {
                    break pids
                        .split_whitespace()
                        .map(str::parse::<libc::pid_t>)
                        .collect::<Result<Vec<_>, _>>()
                        .ok()
                        .and_then(|pids| <[libc::pid_t; 4]>::try_from(pids).ok());
                }
            }
        }
    };
    let unrelated = Command::new("/bin/sleep")
        .arg("30")
        .process_group(0)
        .spawn();
    let children_live =
        pids.is_some_and(|pids| pids.into_iter().all(|pid| !test_process_exited(pid)));
    let killed = guardian.kill();
    let reaped = guardian.wait();
    line.clear();
    let eof = reader.read_line(&mut line);
    if !matches!(&eof, Ok(0))
        && let Some([worker, ..]) = pids
    {
        unsafe { libc::kill(worker, libc::SIGKILL) };
    }
    let mut unrelated = unrelated.unwrap();
    let unrelated_running = unrelated.try_wait().unwrap().is_none();
    let _ = unrelated.kill();
    unrelated.wait().unwrap();
    killed.unwrap();
    reaped.unwrap();
    assert!(
        children_live,
        "worker and its managed children were not running"
    );
    assert_eq!(
        eof.unwrap(),
        0,
        "worker did not exit after its guardian died"
    );
    let pids = pids.expect("worker never armed its guardian watcher");
    let deadline = Instant::now() + Duration::from_secs(2);
    while pids.into_iter().any(|pid| !test_process_exited(pid)) {
        assert!(
            Instant::now() < deadline,
            "registered process tree survived"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(unrelated_running, "the unrelated process group was stopped");
}
