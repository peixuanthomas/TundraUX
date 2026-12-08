use crate::supervisor::ParentExitResource;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use workspace_protocol::ProcessResource;

struct Resources {
    accepting: bool,
    cleaning: bool,
    trees: BTreeMap<ProcessResource, ParentExitResource>,
    retiring: BTreeSet<ProcessResource>,
    next_retirement: Instant,
}

static RESOURCES: OnceLock<Mutex<Resources>> = OnceLock::new();
const CLEANUP_TIMEOUT: Duration = Duration::from_millis(500);

fn lock_resources(resources: &Mutex<Resources>) -> MutexGuard<'_, Resources> {
    resources.lock().unwrap_or_else(|error| error.into_inner())
}

pub(crate) fn track_resource(resource: ProcessResource) -> io::Result<()> {
    if let Some(resources) = RESOURCES.get() {
        let tree = ParentExitResource::attach(resource)?;
        let now = Instant::now();
        let retired = {
            let mut resources = lock_resources(resources);
            if !resources.accepting {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            resources.trees.entry(resource).or_insert(tree);
            if now >= resources.next_retirement {
                resources.next_retirement = now + Duration::from_millis(250);
                resources.retiring.clone()
            } else {
                BTreeSet::new()
            }
        };
        for resource in retired {
            retire_resource(resource);
        }
    }
    Ok(())
}

pub(crate) fn retire_resource(resource: ProcessResource) {
    if let Some(resources) = RESOURCES.get() {
        let tree = lock_resources(resources).trees.get(&resource).cloned();
        if let Some(mut tree) = tree {
            let finished = matches!(tree.refresh(), Ok(true));
            let mut resources = lock_resources(resources);
            if finished {
                resources.trees.remove(&resource);
                resources.retiring.remove(&resource);
            } else if let Some(registered) = resources.trees.get_mut(&resource) {
                registered.remember(tree);
                resources.retiring.insert(resource);
            }
        }
    }
}

pub(crate) fn discard_resource(resource: ProcessResource) {
    if let Some(resources) = RESOURCES.get() {
        let mut resources = lock_resources(resources);
        resources.trees.remove(&resource);
        resources.retiring.remove(&resource);
    }
}

/// Reaps a registered leader with the supplied nonblocking `try_wait` operation.
/// Keeps its group anchored until surviving members can be identified or stopped.
pub fn try_reap_managed_child<T>(
    pid: u32,
    try_wait: impl FnOnce() -> io::Result<Option<T>>,
) -> io::Result<Option<T>> {
    let Some(resources) = RESOURCES.get() else {
        return try_wait();
    };
    {
        let resources = lock_resources(resources);
        if resources.cleaning {
            return Ok(None);
        }
        if !resources.trees.values().any(|tree| tree.leader().0 == pid) {
            drop(resources);
            return try_wait();
        }
    }
    let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
    if unsafe {
        libc::waitid(
            libc::P_PID,
            pid as _,
            &mut info,
            libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
        )
    } != 0
    {
        let error = io::Error::last_os_error();
        return if error.raw_os_error() == Some(libc::ECHILD) {
            try_wait()
        } else {
            Err(error)
        };
    }
    if unsafe { info.si_pid() } == 0 {
        return Ok(None);
    }
    let birth = ParentExitResource::current_birth(pid)?;
    let tree = {
        let resources = lock_resources(resources);
        if resources.cleaning {
            return Ok(None);
        }
        resources
            .trees
            .iter()
            .find(|(_, tree)| tree.leader() == (pid, birth))
            .map(|(resource, tree)| (*resource, tree.clone()))
    };
    let Some((resource, mut tree)) = tree else {
        return try_wait();
    };
    // Reaping must not remove the last proof that this is the original group.
    if !tree.prepare_to_reap()? {
        return Ok(None);
    }
    let mut resources = lock_resources(resources);
    if let Some(registered) = resources.trees.get_mut(&resource) {
        registered.remember(tree);
    }
    if resources.cleaning {
        return Ok(None);
    }
    let result = try_wait();
    drop(resources);
    result
}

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
    RESOURCES
        .set(Mutex::new(Resources {
            accepting: true,
            cleaning: false,
            trees: BTreeMap::new(),
            retiring: BTreeSet::new(),
            next_retirement: Instant::now(),
        }))
        .map_err(|_| io::ErrorKind::AlreadyExists)?;
    let resources = RESOURCES.get().unwrap();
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
            lock_resources(resources).accepting = false;
            std::thread::sleep(grace);
            let mut trees = {
                let mut resources = lock_resources(resources);
                resources.cleaning = true;
                std::mem::take(&mut resources.trees)
            };
            let deadline = Instant::now() + CLEANUP_TIMEOUT;
            loop {
                trees.retain(|_, tree| !matches!(tree.stop_and_check(), Ok(false)));
                if trees.is_empty() || Instant::now() >= deadline {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            unsafe { libc::_exit(1) };
        })?;
    Ok(())
}

#[cfg(all(test, feature = "native-tests"))]
#[path = "../tests/unit/parent_exit_macos.rs"]
mod tests;
