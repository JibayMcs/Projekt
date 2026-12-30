//! System file explorer (rfd), shared by every place of the interface that asks for a path.
//!
//! The explorer runs in its own thread so the interface never freezes:
//!
//! 1. describe the dialog with a [`Request`] (title, folder, filters, suggested name);
//! 2. start it with [`open_file`], [`save_file`] or [`pick_folder`] and keep the [`Pending`];
//! 3. call [`Pending::poll`] on every frame until it returns an [`Outcome`].
//!
//! ```ignore
//! let pending = file_dialogs::open_file(
//!     Request::new(t!("file.dialog.choose"))
//!         .directory(file_dialogs::default_directory(project_path, dirs::document_dir()))
//!         .filter(t!("file.dialog.supported"), &["png"])
//!         .filter(t!("file.dialog.all"), &["*"]),
//! );
//! // Later, each frame:
//! match pending.poll() {
//!     None => {} // still open
//!     Some(Outcome::Chosen(path)) => { /* use it */ }
//!     Some(Outcome::Cancelled) => {}
//!     Some(Outcome::Unavailable) => { /* toast `unavailable_message()`, offer a text field */ }
//! }
//! ```
//!
//! Availability is detected once per process: always true on Windows and macOS; elsewhere it
//! needs the XDG desktop portal with its `FileChooser` interface, or `zenity` in the `PATH`.
//! [`probe`] starts the detection early, [`available`] waits for it, [`known_available`] never
//! waits.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::mpsc::{Receiver, TryRecvError};

use projekt_i18n::t;

/// What can show a file explorer on this machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Backend {
    /// Windows and macOS dialogs.
    #[cfg_attr(not(any(target_os = "windows", target_os = "macos")), allow(dead_code))]
    Native,
    #[cfg_attr(any(target_os = "windows", target_os = "macos"), allow(dead_code))]
    Portal,
    /// Fallback of rfd when the portal does not answer.
    #[cfg_attr(any(target_os = "windows", target_os = "macos"), allow(dead_code))]
    Zenity,
    #[cfg_attr(any(target_os = "windows", target_os = "macos"), allow(dead_code))]
    Missing,
}

static BACKEND: OnceLock<Backend> = OnceLock::new();

fn backend() -> Backend {
    *BACKEND.get_or_init(detect_system)
}

/// Starts the detection in the background (the portal may take a moment to wake up).
pub fn probe() {
    std::thread::spawn(backend);
}

/// True if a file explorer can be shown. Waits for the detection if it is not finished: call it
/// from a background thread, or use [`known_available`] while drawing.
pub fn available() -> bool {
    backend() != Backend::Missing
}

/// Same as [`available`] without ever waiting: false while the detection is still running.
pub fn known_available() -> bool {
    BACKEND.get().is_some_and(|b| *b != Backend::Missing)
}

/// Text of the notification shown when there is no file explorer.
pub fn unavailable_message() -> String {
    t!("toast.file_dialog.unavailable")
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
fn detect_system() -> Backend {
    Backend::Native
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn detect_system() -> Backend {
    let backend = detect(portal_has_file_chooser, std::env::var_os("PATH").as_deref());
    if backend == Backend::Missing {
        log::warn!("no file explorer: neither the XDG desktop portal (FileChooser) nor zenity");
    }
    backend
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn detect(portal: impl FnOnce() -> bool, path: Option<&std::ffi::OsStr>) -> Backend {
    if portal() {
        Backend::Portal
    } else if zenity_in(path) {
        Backend::Zenity
    } else {
        Backend::Missing
    }
}

/// Asks the portal for the version of its `FileChooser` interface (starts the service if needed).
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn portal_has_file_chooser() -> bool {
    let ask = || -> zbus::Result<()> {
        let connection = zbus::blocking::connection::Builder::session()?.method_timeout(std::time::Duration::from_secs(5)).build()?;
        connection.call_method(
            Some("org.freedesktop.portal.Desktop"),
            "/org/freedesktop/portal/desktop",
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &("org.freedesktop.portal.FileChooser", "version"),
        )?;
        Ok(())
    };
    ask().is_ok()
}

/// True if an executable `zenity` is found in the folders of `path` (value of `PATH`).
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn zenity_in(path: Option<&std::ffi::OsStr>) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.is_some_and(|path| {
        std::env::split_paths(path)
            .filter(|folder| !folder.as_os_str().is_empty())
            .any(|folder| std::fs::metadata(folder.join("zenity")).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0))
    })
}

/// Folder the explorer starts in: the one of the current project, otherwise `documents`.
pub fn default_directory(project: Option<&Path>, documents: Option<PathBuf>) -> Option<PathBuf> {
    project.and_then(Path::parent).filter(|p| p.is_dir()).map(Path::to_path_buf).or(documents)
}

/// `path` ending with `.extension`: appended (never replacing a dot of the name) if absent.
pub fn ensure_extension(path: PathBuf, extension: &str) -> PathBuf {
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case(extension)) {
        return path;
    }
    let Some(name) = path.file_name() else { return path };
    let mut name = name.to_os_string();
    name.push(".");
    name.push(extension);
    path.with_file_name(name)
}

/// Description of a dialog.
#[derive(Debug, Clone, Default)]
pub struct Request {
    title: String,
    directory: Option<PathBuf>,
    file_name: Option<String>,
    filters: Vec<(String, Vec<String>)>,
    extension: Option<String>,
}

impl Request {
    pub fn new(title: impl Into<String>) -> Self {
        Self { title: title.into(), ..Self::default() }
    }

    /// Folder shown when the explorer opens.
    pub fn directory(mut self, directory: Option<PathBuf>) -> Self {
        self.directory = directory;
        self
    }

    /// Suggested name (saving).
    pub fn file_name(mut self, name: impl Into<String>) -> Self {
        self.file_name = Some(name.into());
        self
    }

    /// Adds a file type filter; the first one is selected. Extensions have no dot, `*` is all.
    pub fn filter(mut self, name: impl Into<String>, extensions: &[&str]) -> Self {
        self.filters.push((name.into(), extensions.iter().map(|e| e.to_string()).collect()));
        self
    }

    /// Extension appended by [`save_file`] to the chosen path if it does not have it.
    pub fn extension(mut self, extension: impl Into<String>) -> Self {
        self.extension = Some(extension.into());
        self
    }

    fn dialog(&self, backend: Backend) -> rfd::FileDialog {
        let mut d = rfd::FileDialog::new().set_title(&self.title);
        for (name, extensions) in &self.filters {
            d = d.add_filter(name, extensions);
        }
        if let Some(directory) = &self.directory {
            d = d.set_directory(directory);
        }
        // The zenity fallback of rfd ignores the folder: it only reads it from the name.
        match (&self.directory, backend) {
            (Some(directory), Backend::Zenity) => {
                d = d.set_file_name(directory.join(self.file_name.as_deref().unwrap_or_default()).to_string_lossy());
            }
            _ => {
                if let Some(name) = &self.file_name {
                    d = d.set_file_name(name);
                }
            }
        }
        d
    }
}

/// Answer of the explorer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Chosen(PathBuf),
    Cancelled,
    /// No file explorer on this machine: nothing was shown.
    Unavailable,
}

/// Explorer currently open.
pub struct Pending(Receiver<Outcome>);

impl Pending {
    /// The answer once the explorer is closed (only once), `None` while it is open.
    pub fn poll(&self) -> Option<Outcome> {
        match self.0.try_recv() {
            Ok(outcome) => Some(outcome),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Outcome::Cancelled),
        }
    }
}

#[cfg(test)]
impl Pending {
    /// Test helper: an explorer already closed on `outcome`.
    pub(crate) fn answered(outcome: Outcome) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        let _ = tx.send(outcome);
        Self(rx)
    }
}

fn spawn(request: Request, show: impl FnOnce(&Request, rfd::FileDialog) -> Option<PathBuf> + Send + 'static) -> Pending {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let backend = backend();
        let outcome = if backend == Backend::Missing {
            Outcome::Unavailable
        } else {
            show(&request, request.dialog(backend)).map_or(Outcome::Cancelled, Outcome::Chosen)
        };
        let _ = tx.send(outcome);
    });
    Pending(rx)
}

/// Asks for an existing file.
pub fn open_file(request: Request) -> Pending {
    spawn(request, |_, d| d.pick_file())
}

/// Asks where to save a file (see [`Request::extension`]).
pub fn save_file(request: Request) -> Pending {
    spawn(request, |request, d| {
        d.save_file().map(|path| match &request.extension {
            Some(extension) => ensure_extension(path, extension),
            None => path,
        })
    })
}

/// Asks for a folder.
pub fn pick_folder(request: Request) -> Pending {
    spawn(request, |_, d| d.pick_folder())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temporary(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("projekt-dialogs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn the_extension_is_appended_only_if_absent() {
        let ensure = |p: &str| ensure_extension(p.into(), "projekt");
        assert_eq!(ensure("/a/show"), PathBuf::from("/a/show.projekt"));
        assert_eq!(ensure("/a/show.projekt"), PathBuf::from("/a/show.projekt"));
        assert_eq!(ensure("/a/show.PROJEKT"), PathBuf::from("/a/show.PROJEKT"));
        assert_eq!(ensure("/a/show v1.2"), PathBuf::from("/a/show v1.2.projekt"));
        assert_eq!(ensure_extension("/a/blur".into(), "projekt-comp"), PathBuf::from("/a/blur.projekt-comp"));
    }

    #[test]
    fn the_default_folder_is_the_project_one_otherwise_documents() {
        let folder = temporary("folder");
        let documents = Some(PathBuf::from("/home/someone/Documents"));
        assert_eq!(default_directory(Some(&folder.join("a.projekt")), documents.clone()), Some(folder.clone()));
        assert_eq!(default_directory(None, documents.clone()), documents);
        // Folder gone, or bare file name.
        assert_eq!(default_directory(Some(&folder.join("gone/a.projekt")), documents.clone()), documents);
        assert_eq!(default_directory(Some(Path::new("a.projekt")), documents.clone()), documents);
        assert_eq!(default_directory(None, None), None);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    #[test]
    fn the_explorer_is_detected_from_the_portal_or_zenity_in_the_path() {
        use std::os::unix::fs::PermissionsExt;
        let folder = temporary("path");
        let empty = folder.join("empty");
        let bin = folder.join("bin");
        std::fs::create_dir_all(&empty).unwrap();
        std::fs::create_dir_all(&bin).unwrap();
        let path = std::env::join_paths([&empty, &bin]).unwrap();
        assert_eq!(detect(|| false, Some(&path)), Backend::Missing);
        assert_eq!(detect(|| false, None), Backend::Missing);
        assert_eq!(detect(|| true, None), Backend::Portal);
        let zenity = bin.join("zenity");
        std::fs::write(&zenity, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&zenity, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(!zenity_in(Some(&path)), "not executable");
        std::fs::set_permissions(&zenity, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(detect(|| false, Some(&path)), Backend::Zenity);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
