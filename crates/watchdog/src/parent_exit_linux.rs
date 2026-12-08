use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::time::Duration;

/// Exits this worker if its direct parent dies and ordinary cleanup stalls.
pub fn exit_after_parent_death(parent: u32, grace: Duration) -> io::Result<()> {
    let parent = libc::pid_t::try_from(parent).map_err(|_| io::ErrorKind::InvalidInput)?;
    let verify_parent = || {
        if parent == 0 || unsafe { libc::getppid() } != parent {
            Err(io::Error::from(io::ErrorKind::BrokenPipe))
        } else {
            Ok(())
        }
    };
    verify_parent()?;
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, parent, 0) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    let parent_fd = unsafe { OwnedFd::from_raw_fd(fd as i32) };
    // Do not watch a recycled PID if the guardian died during pidfd_open.
    verify_parent()?;
    std::thread::Builder::new()
        .name("guardian-exit".into())
        .spawn(move || {
            let mut descriptor = libc::pollfd {
                fd: parent_fd.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            loop {
                let result = unsafe { libc::poll(&mut descriptor, 1, -1) };
                if result >= 0 || io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
                    break;
                }
            }
            // Let an IPC-responsive worker clean up before using the hard fallback.
            std::thread::sleep(grace);
            unsafe { libc::_exit(1) };
        })?;
    Ok(())
}
