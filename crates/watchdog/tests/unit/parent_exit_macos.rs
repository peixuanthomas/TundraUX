use super::*;
use std::io::{BufRead, BufReader, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};

const FIXTURE: &str = "parent_exit_macos::tests::parent_death_fixture";
const ROLE: &str = "TUX_TEST_PARENT_EXIT_ROLE";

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
            println!("\nWATCHING {}", std::process::id());
            std::io::stdout().flush().unwrap();
            loop {
                std::thread::park();
            }
        }
        _ => {}
    }
}

#[test]
fn killed_guardian_exits_a_worker_that_never_polls_ipc() {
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
    let worker = loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => break None,
            Ok(_) => {
                if let Some(pid) = line.strip_prefix("WATCHING ") {
                    break pid.trim().parse::<libc::pid_t>().ok();
                }
            }
        }
    };
    let killed = guardian.kill();
    let reaped = guardian.wait();
    let worker = worker.expect("worker never armed its guardian watcher");
    killed.unwrap();
    reaped.unwrap();
    line.clear();
    let eof = reader.read_line(&mut line);
    if !matches!(&eof, Ok(0)) {
        unsafe { libc::kill(worker, libc::SIGKILL) };
    }
    assert_eq!(
        eof.unwrap(),
        0,
        "worker did not exit after its guardian died"
    );
}
