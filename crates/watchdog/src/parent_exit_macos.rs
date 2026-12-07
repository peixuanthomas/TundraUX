use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::time::Duration;

/// Exits this worker if its direct parent dies and ordinary cleanup stalls.
pub fn exit_after_parent_death(parent: u32, grace: Duration) -> io::Result<()> {
    let parent = libc::pid_t::try_from(parent).map_err(|_| io::ErrorKind::InvalidInput)?;
    let verify_parent = || {
        if parent <= 1 || unsafe { libc::getppid() } != parent {
            Err(io::Error::from(io::ErrorKind::BrokenPipe))
        } else {
            Ok(())
        }
    };
    verify_parent()?;
    let queue = unsafe { libc::kqueue() };
    if queue < 0 {
        return Err(io::Error::last_os_error());
    }
    let queue = unsafe { OwnedFd::from_raw_fd(queue) };
    if unsafe { libc::fcntl(queue.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
        return Err(io::Error::last_os_error());
    }
    let change = libc::kevent {
        ident: parent as _,
        filter: libc::EVFILT_PROC,
        flags: libc::EV_ADD | libc::EV_ONESHOT,
        fflags: libc::NOTE_EXIT,
        data: 0,
        udata: std::ptr::null_mut(),
    };
    if unsafe {
        libc::kevent(
            queue.as_raw_fd(),
            &change,
            1,
            std::ptr::null_mut(),
            0,
            std::ptr::null(),
        )
    } < 0
    {
        return Err(io::Error::last_os_error());
    }
    // The pid may have been recycled between the first check and registration.
    verify_parent()?;
    std::thread::Builder::new()
        .name("guardian-exit".into())
        .spawn(move || {
            let mut event = std::mem::MaybeUninit::uninit();
            loop {
                let result = unsafe {
                    libc::kevent(
                        queue.as_raw_fd(),
                        std::ptr::null(),
                        0,
                        event.as_mut_ptr(),
                        1,
                        std::ptr::null(),
                    )
                };
                if result != -1 || io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
                    break;
                }
            }
            // Let the control channel's EOF drive cleanup before the hard fallback.
            std::thread::sleep(grace);
            unsafe { libc::_exit(1) };
        })?;
    Ok(())
}

#[cfg(all(test, feature = "native-tests"))]
#[path = "../tests/unit/parent_exit_macos.rs"]
mod tests;
