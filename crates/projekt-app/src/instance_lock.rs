//! Lock file held by a running instance. The system releases it when the process ends, even on a
//! crash: unlike a process id, it cannot be mistaken for another process. (`File::try_lock` is
//! newer than the minimum Rust version of the project.)

use std::fs::{File, OpenOptions};
use std::io;
use std::path::Path;

/// A lock held by this instance, released when dropped.
#[derive(Debug)]
pub struct Held(#[cfg_attr(not(unix), expect(dead_code, reason = "held, never read"))] File);

impl Drop for Held {
    /// Closing the file is not enough: the lock lasts as long as any copy of the descriptor, and a
    /// child process being started holds one until it runs its program.
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            use std::os::fd::AsRawFd;
            // SAFETY: the descriptor belongs to the file of this guard, still open here.
            if unsafe { libc::flock(self.0.as_raw_fd(), libc::LOCK_UN) } != 0 {
                log::warn!("instance lock not released: {}", io::Error::last_os_error());
            }
        }
    }
}

/// State of a lock file seen by someone who wants it.
pub enum Lock {
    /// Taken: nobody else holds it until the guard is dropped.
    Acquired(Held),
    /// Held by a running instance.
    Busy,
    /// No lock file: nobody ever took it.
    Missing,
    /// The system cannot tell: nothing may be deleted on this answer.
    Unknown(io::Error),
}

/// Takes the lock of `path`, creating the file if `create`.
pub fn acquire(path: &Path, create: bool) -> Lock {
    let mut options = OpenOptions::new();
    options.write(true).create(create).truncate(false);
    #[cfg(windows)]
    {
        // No sharing: any other open fails while this one lasts.
        std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 0);
    }
    let file = match options.open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound && !create => return Lock::Missing,
        // ERROR_SHARING_VIOLATION
        Err(e) if cfg!(windows) && e.raw_os_error() == Some(32) => return Lock::Busy,
        Err(e) => return Lock::Unknown(e),
    };
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        // SAFETY: the descriptor belongs to `file`, open for the whole call.
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            let e = io::Error::last_os_error();
            return if e.kind() == io::ErrorKind::WouldBlock { Lock::Busy } else { Lock::Unknown(e) };
        }
    }
    Lock::Acquired(Held(file))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_dropped_lock_is_free_even_with_a_copy_of_its_descriptor() {
        let path = std::env::temp_dir().join(format!("projekt-instance-lock-{}", std::process::id()));
        let Lock::Acquired(held) = acquire(&path, true) else { panic!("not taken") };
        // What a child process holds between its creation and the start of its program.
        let copy = held.0.try_clone().unwrap();
        assert!(matches!(acquire(&path, false), Lock::Busy));
        drop(held);
        assert!(matches!(acquire(&path, false), Lock::Acquired(_)));
        drop(copy);
        let _ = std::fs::remove_file(path);
    }
}
