//! The received video on the disk: a file of ours, in our own folder, deleted with its guard.
//!
//! The folder is in the cache of the user and not in the temporary folder of the system, which
//! is kept in memory on many Linux distributions. Each video has a lock file held as long as it
//! is needed: what a crash left behind is recognized by its free lock and removed later.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::instance_lock::{Held, Lock, acquire};

const VIDEO: &str = "video";
const LOCK: &str = "lock";

/// Folder of the videos being received.
pub fn standard_folder() -> PathBuf {
    dirs::cache_dir().unwrap_or_else(std::env::temp_dir).join("projekt").join("phone-link")
}

/// Path of a video and its lock; both files are deleted when dropped.
#[derive(Debug)]
struct Files {
    video: PathBuf,
    lock: PathBuf,
    held: Option<Held>,
}

impl Drop for Files {
    fn drop(&mut self) {
        if let Err(e) = fs::remove_file(&self.video)
            && e.kind() != io::ErrorKind::NotFound
        {
            // The lock file stays, so that a next session tries again.
            log::warn!("phone link: video not deleted: {e}");
            return;
        }
        // Windows does not delete an open file.
        self.held = None;
        let _ = fs::remove_file(&self.lock);
    }
}

/// A video being written. Dropped before [`NewVideo::finish`], it leaves nothing.
#[derive(Debug)]
pub struct NewVideo {
    // Before `files`: closed before the deletion.
    file: File,
    files: Files,
}

impl NewVideo {
    pub fn create(folder: &Path) -> io::Result<Self> {
        create_private_folder(folder)?;
        let name = super::random_name::<12>().map_err(io::Error::other)?;
        let lock = folder.join(&name).with_extension(LOCK);
        let held = match acquire(&lock, true) {
            Lock::Acquired(held) => held,
            Lock::Unknown(e) => return Err(e),
            Lock::Busy | Lock::Missing => return Err(io::ErrorKind::WouldBlock.into()),
        };
        let files = Files { video: folder.join(&name).with_extension(VIDEO), lock, held: Some(held) };
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let file = options.open(&files.video)?;
        Ok(Self { file, files })
    }

    /// Closes the file, complete.
    pub fn finish(mut self, bytes: u64) -> io::Result<ReceivedVideo> {
        self.file.flush()?;
        Ok(ReceivedVideo { files: self.files, bytes })
    }
}

impl Write for NewVideo {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.file.write(data)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

/// A complete video. Its file is deleted when this is dropped: keep it as long as it is read.
#[derive(Debug)]
pub struct ReceivedVideo {
    files: Files,
    bytes: u64,
}

impl ReceivedVideo {
    pub fn path(&self) -> &Path {
        &self.files.video
    }

    pub fn bytes(&self) -> u64 {
        self.bytes
    }
}

fn create_private_folder(folder: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(folder)
}

/// Removes the videos of the sessions that ended abruptly. Only the files named by us are
/// looked at, and those of a running session are kept.
pub fn remove_leftovers(folder: &Path) {
    let Ok(entries) = fs::read_dir(folder) else { return };
    for lock in entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == LOCK)) {
        if let Lock::Acquired(held) = acquire(&lock, false) {
            drop(Files { video: lock.with_extension(VIDEO), lock, held: Some(held) });
        }
    }
}

#[cfg(test)]
pub(super) fn test_folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("projekt-phone-link-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    folder
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(folder: &Path) -> usize {
        fs::read_dir(folder).unwrap().count()
    }

    #[test]
    fn a_video_disappears_with_its_guard() {
        let folder = test_folder("guard");
        let mut abandoned = NewVideo::create(&folder).unwrap();
        abandoned.write_all(b"abc").unwrap();
        assert_eq!(count(&folder), 2);
        drop(abandoned);
        assert_eq!(count(&folder), 0);

        let mut video = NewVideo::create(&folder).unwrap();
        video.write_all(b"abc").unwrap();
        let video = video.finish(3).unwrap();
        assert_eq!(fs::read(video.path()).unwrap(), b"abc");
        assert_eq!(video.bytes(), 3);
        drop(video);
        assert_eq!(count(&folder), 0);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn leftovers_are_removed_but_not_the_videos_in_use_nor_other_files() {
        let folder = test_folder("leftovers");
        let used = NewVideo::create(&folder).unwrap();
        fs::write(folder.join("crashed.video"), "x").unwrap();
        fs::write(folder.join("crashed.lock"), "").unwrap();
        fs::write(folder.join("notes.txt"), "x").unwrap();
        remove_leftovers(&folder);
        assert!(used.files.video.exists());
        assert!(!folder.join("crashed.video").exists() && !folder.join("crashed.lock").exists());
        assert!(folder.join("notes.txt").exists());
        drop(used);
        fs::remove_dir_all(folder).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn only_the_user_can_read_a_video() {
        use std::os::unix::fs::PermissionsExt;
        let folder = test_folder("private").join("inside");
        let video = NewVideo::create(&folder).unwrap();
        assert_eq!(fs::metadata(&video.files.video).unwrap().permissions().mode() & 0o077, 0);
        assert_eq!(fs::metadata(&folder).unwrap().permissions().mode() & 0o077, 0);
        drop(video);
        fs::remove_dir_all(folder.parent().unwrap()).unwrap();
    }
}
