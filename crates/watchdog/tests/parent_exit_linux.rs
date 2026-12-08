#![cfg(all(target_os = "linux", feature = "native-tests"))]

use std::io::{self, Read, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::os::unix::process::ExitStatusExt;
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

const STALL: &str = "TUNDRA_TEST_PARENT_EXIT_STALL";
const PARENT: &str = "TUNDRA_TEST_PARENT_EXIT_PID";
const TIMEOUT: Duration = Duration::from_secs(5);

fn fixture() -> Command {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", "parent_death_fixture"])
        .stdout(Stdio::null());
    command
}

#[test]
fn parent_death_fixture() {
    if let Ok(pid) = std::env::var(PARENT) {
        let mut control = UnixStream::from(io::stdin().as_fd().try_clone_to_owned().unwrap());
        watchdog::exit_after_parent_death(pid.parse().unwrap(), Duration::from_secs(1)).unwrap();
        control.write_all(b"R").unwrap();
        assert_eq!(control.read(&mut [0]).unwrap(), 0);
    } else if let Ok(stall) = std::env::var(STALL) {
        let mut report = UnixStream::from(io::stdin().as_fd().try_clone_to_owned().unwrap());
        let (mut control, worker_control) = UnixStream::pair().unwrap();
        let mut command = fixture();
        command
            .env(PARENT, std::process::id().to_string())
            .stdin(OwnedFd::from(worker_control));
        if stall == "yes" {
            // Keep the IPC peer open in the worker so killing the guardian does not deliver EOF.
            command.stderr(control.as_fd().try_clone_to_owned().unwrap());
        }
        let mut worker = command.spawn().unwrap();
        report.write_all(&worker.id().to_ne_bytes()).unwrap();
        let mut ready = [0];
        control.read_exact(&mut ready).unwrap();
        report.write_all(&ready).unwrap();
        worker.wait().unwrap();
    }
}

fn kill_guardian(stall: &str) -> ExitStatus {
    // Reap the orphaned fixture here even if PID 1 does not reap its children.
    assert_eq!(
        unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0) },
        0
    );
    let (mut report, guardian_report) = UnixStream::pair().unwrap();
    report.set_read_timeout(Some(TIMEOUT)).unwrap();
    let mut guardian = fixture()
        .env(STALL, stall)
        .stdin(OwnedFd::from(guardian_report))
        .spawn()
        .unwrap();
    let mut pid = [0; 4];
    let spawned = report.read_exact(&mut pid);
    let mut ready = [0];
    let armed = spawned.and_then(|_| report.read_exact(&mut ready));
    let killed = guardian.kill();
    guardian.wait().unwrap();
    let pid = libc::pid_t::try_from(u32::from_ne_bytes(pid)).unwrap();
    assert!(pid > 0, "guardian did not start its worker");

    let deadline = Instant::now() + TIMEOUT;
    let mut status = 0;
    loop {
        let result = unsafe { libc::waitpid(pid, &mut status, libc::WNOHANG) };
        if result == pid {
            killed.unwrap();
            armed.expect("worker did not arm its parent watcher");
            assert_eq!(&ready, b"R");
            return ExitStatus::from_raw(status);
        }
        assert_eq!(result, 0, "waitpid failed: {}", io::Error::last_os_error());
        if Instant::now() >= deadline {
            // This adopted child has not yet been reaped, so its PID cannot be reused.
            unsafe {
                libc::kill(pid, libc::SIGKILL);
                libc::waitpid(pid, &mut status, 0);
            }
            panic!("worker did not exit after its guardian died");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn killed_guardian_allows_ipc_cleanup() {
    assert!(kill_guardian("no").success());
}

#[test]
fn killed_guardian_exits_a_worker_stalled_in_ipc() {
    assert_eq!(kill_guardian("yes").code(), Some(1));
}
