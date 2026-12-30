//! Lock file held by a running instance. The system releases it when the process ends, even on a
//! crash: unlike a process id, it cannot be mistaken for another process. (`File::try_lock` is
//! newer than the minimum Rust version of the project.)

use std::fs::{File, OpenOptions};
use std::io;
use std::path::Path;

/// State of a lock file seen by someone who wants it.
pub enum Lock {
    /// Taken: nobody else holds it as long as the file stays open.
    Acquired(File),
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
    Lock::Acquired(file)
}
