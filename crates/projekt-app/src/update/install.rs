//! Installation of a version: in-memory download, verification (size, SHA-256, signature),
//! extraction into a neighbouring temporary folder, then replacement of the application files
//! with rollback on failure.
//!
//! Nothing is written to the application folder before the archive is verified.

use projekt_i18n::t;
use std::fs;
use std::io::{self, Cursor};
use std::path::{Path, PathBuf};

use super::manifest::{Archive, verify_archive};
use super::network::{Step, Progress, download_bytes};

/// Suffix of replaced files, deleted as soon as possible (at the next startup on Windows,
/// where a running executable cannot be deleted).
pub const SUFFIX_OLD: &str = ".old";
/// List of the `.old` files that could not be deleted, read again at the next startup.
const FILE_LEFTOVERS: &str = ".projekt-update-leftovers.txt";

/// Name of the executable in the application folder.
pub fn name_executable() -> &'static str {
    if cfg!(windows) { "projekt.exe" } else { "projekt" }
}

/// True for a development binary (`target/debug`, `target/release`): never replaced.
pub fn is_dev_build(folder_app: &Path) -> bool {
    folder_app.join(".fingerprint").exists() || folder_app.join("deps").is_dir()
}

/// Temporary folder next to the application folder (same volume, fast replacement), or
/// failing that a hidden folder inside it. `None`: the folder is not writable.
fn create_folder_temp(folder_app: &Path) -> Option<PathBuf> {
    let name = folder_app.file_name()?.to_string_lossy().into_owned();
    let mut candidates = vec![];
    if let Some(parent) = folder_app.parent() {
        candidates.push(parent.join(format!(".{name}-update-{}", std::process::id())));
    }
    candidates.push(folder_app.join(format!(".update-{}", std::process::id())));
    candidates.into_iter().find(|c| {
        let _ = fs::remove_dir_all(c);
        fs::create_dir(c).is_ok()
    })
}

/// Can the application folder be updated in place? Otherwise (system installation, read-only
/// folder, development build), the download page is opened.
pub fn can_install(folder_app: &Path) -> bool {
    if is_dev_build(folder_app) {
        return false;
    }
    // The files to replace must be modifiable: the executable itself is tested.
    let exe = folder_app.join(name_executable());
    if !exe.is_file() || fs::metadata(&exe).is_ok_and(|m| m.permissions().readonly()) {
        return false;
    }
    match create_folder_temp(folder_app) {
        Some(d) => {
            let _ = fs::remove_dir_all(d);
            true
        }
        None => false,
    }
}

/// Deletes the temporary folder at the end, successful or not.
struct Cleanup(PathBuf);

impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Downloads, verifies and installs `archive` into `folder_app`.
pub fn install(archive: &Archive, key_public: &[u8], folder_app: &Path, progress: &Progress) -> Result<(), String> {
    progress.advance_to(Step::Preparation);
    let temp = create_folder_temp(folder_app).ok_or_else(|| t!("update.error.folder_not_writable"))?;
    let _cleanup = Cleanup(temp.clone());

    progress.advance_to(Step::Download);
    let bytes = download_bytes(&archive.url, archive.size, progress)?;
    install_from_bytes(&bytes, archive, key_public, folder_app, &temp, progress)
}

/// Continuation of [`install`] for an already received archive: verifies, extracts into
/// `temp`, replaces the files of `folder_app`.
pub fn install_from_bytes(
    bytes: &[u8],
    archive: &Archive,
    key_public: &[u8],
    folder_app: &Path,
    temp: &Path,
    progress: &Progress,
) -> Result<(), String> {
    progress.advance_to(Step::Check);
    verify_archive(bytes, archive, key_public)?;

    progress.advance_to(Step::Extraction);
    let content = temp.join("content");
    fs::create_dir_all(&content).map_err(|e| t!("io.create", path = content.display(), error = e))?;
    extract(bytes, &content)?;
    let root = content_root(&content)?;

    progress.advance_to(Step::Replacement);
    replace_files(&root, folder_app)?;
    progress.advance_to(Step::Finished);
    Ok(())
}

/// Extracts a zip or tar.gz archive (recognised by its first bytes) into `folder`.
pub fn extract(bytes: &[u8], folder: &Path) -> Result<(), String> {
    if bytes.starts_with(b"PK\x03\x04") {
        extract_zip(bytes, folder)
    } else if bytes.starts_with(&[0x1f, 0x8b]) {
        let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(bytes));
        tar.set_preserve_permissions(true);
        tar.unpack(folder).map_err(|e| t!("update.error.extract_tar", error = e))
    } else {
        Err(t!("update.error.unknown_archive"))
    }
}

fn extract_zip(bytes: &[u8], folder: &Path) -> Result<(), String> {
    let error = |e: &dyn std::fmt::Display| t!("update.error.extract_zip", error = e);
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| error(&e))?;
    for i in 0..zip.len() {
        let mut input = zip.by_index(i).map_err(|e| error(&e))?;
        let relative = input.enclosed_name().ok_or_else(|| t!("update.error.unsafe_path", path = input.name()))?;
        let target = folder.join(relative);
        if input.is_dir() {
            fs::create_dir_all(&target).map_err(|e| error(&e))?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| error(&e))?;
        }
        let mut output = fs::File::create(&target).map_err(|e| error(&e))?;
        io::copy(&mut input, &mut output).map_err(|e| error(&e))?;
        #[cfg(unix)]
        if let Some(mode) = input.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&target, fs::Permissions::from_mode(mode & 0o777));
        }
    }
    Ok(())
}

/// Folder that contains the executable: the extracted root, or its only subfolder.
fn content_root(extracted: &Path) -> Result<PathBuf, String> {
    if extracted.join(name_executable()).is_file() {
        return Ok(extracted.to_path_buf());
    }
    let subfolders: Vec<PathBuf> = fs::read_dir(extracted)
        .map_err(|e| t!("io.read", path = extracted.display(), error = e))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    subfolders
        .into_iter()
        .find(|d| d.join(name_executable()).is_file())
        .ok_or_else(|| t!("update.error.missing_executable", name = name_executable()))
}

/// A placed file: where, and the old content set aside (to roll back).
struct Placed {
    target: PathBuf,
    old: Option<PathBuf>,
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(suffix);
    path.with_file_name(name)
}

/// Replaces the files of `target` with those of `source` (same tree). Each file is first
/// copied next to it (`.new`), the old one is renamed to `.old` (allowed on Windows even for
/// the running executable), then the new one takes its place. A failure restores everything.
/// Files of `target` absent from `source` are not touched.
pub fn replace_files(source: &Path, target: &Path) -> Result<(), String> {
    let mut placed = vec![];
    if let Err(e) = copy_folder(source, target, &mut placed) {
        roll_back(&placed);
        return Err(t!("update.error.rolled_back", error = e));
    }
    let leftovers: Vec<PathBuf> = placed
        .iter()
        .filter_map(|p| p.old.as_ref())
        .filter(|old| fs::remove_file(old).is_err())
        .cloned()
        .collect();
    if !leftovers.is_empty() {
        note_leftovers(target, &leftovers);
    }
    Ok(())
}

fn copy_folder(source: &Path, target: &Path, placed: &mut Vec<Placed>) -> Result<(), String> {
    fs::create_dir_all(target).map_err(|e| t!("io.create", path = target.display(), error = e))?;
    let inputs = fs::read_dir(source).map_err(|e| t!("io.read", path = source.display(), error = e))?;
    for input in inputs {
        let input = input.map_err(|e| e.to_string())?;
        let src = input.path();
        let dest = target.join(input.file_name());
        let type_ = input.file_type().map_err(|e| e.to_string())?;
        if type_.is_dir() {
            copy_folder(&src, &dest, placed)?;
        } else {
            place_file(&src, &dest, type_.is_symlink(), placed)?;
        }
    }
    Ok(())
}

fn place_file(src: &Path, dest: &Path, link: bool, placed: &mut Vec<Placed>) -> Result<(), String> {
    let new = with_suffix(dest, ".new");
    let _ = fs::remove_file(&new);
    let failure = |what: String, e: io::Error| format!("{what} {} : {e}", dest.display());
    if link {
        copy_link(src, &new).map_err(|e| failure(t!("update.step.create_link"), e))?;
    } else {
        fs::copy(src, &new).map_err(|e| failure(t!("update.step.copy_to"), e))?;
        #[cfg(unix)]
        if dest.file_name().is_some_and(|n| n == name_executable() || n.to_string_lossy().ends_with(".sh")) {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&new, fs::Permissions::from_mode(0o755));
        }
    }
    let old = if dest.symlink_metadata().is_ok() {
        let old = with_suffix(dest, SUFFIX_OLD);
        let _ = fs::remove_file(&old);
        if let Err(e) = fs::rename(dest, &old) {
            let _ = fs::remove_file(&new);
            return Err(failure(t!("update.step.replace"), e));
        }
        Some(old)
    } else {
        None
    };
    if let Err(e) = fs::rename(&new, dest) {
        if let Some(a) = &old {
            let _ = fs::rename(a, dest);
        }
        let _ = fs::remove_file(&new);
        return Err(failure(t!("update.step.place"), e));
    }
    placed.push(Placed { target: dest.to_path_buf(), old });
    Ok(())
}

#[cfg(unix)]
fn copy_link(src: &Path, dest: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(fs::read_link(src)?, dest)
}

#[cfg(not(unix))]
fn copy_link(src: &Path, dest: &Path) -> io::Result<()> {
    fs::copy(src, dest).map(|_| ())
}

fn roll_back(placed: &[Placed]) {
    for p in placed.iter().rev() {
        let _ = fs::remove_file(&p.target);
        if let Some(a) = &p.old {
            let _ = fs::rename(a, &p.target);
        }
    }
}

fn note_leftovers(folder_app: &Path, leftovers: &[PathBuf]) {
    let file = folder_app.join(FILE_LEFTOVERS);
    let mut text = fs::read_to_string(&file).unwrap_or_default();
    for r in leftovers {
        if let Ok(relative) = r.strip_prefix(folder_app) {
            text.push_str(&relative.to_string_lossy());
            text.push('\n');
        }
    }
    let _ = fs::write(file, text);
}

/// Deletes the `.old` files left by a previous update (at startup). Returns the number of
/// deleted files. Only the files noted by the installation are touched.
pub fn clean_old(folder_app: &Path) -> usize {
    let file = folder_app.join(FILE_LEFTOVERS);
    let Ok(text) = fs::read_to_string(&file) else { return 0 };
    let (mut deleted, mut remaining) = (0, String::new());
    for line in text.lines().filter(|l| !l.is_empty()) {
        // Only `.old` paths relative to the application folder are accepted.
        if !line.ends_with(SUFFIX_OLD) || line.contains("..") || Path::new(line).is_absolute() {
            continue;
        }
        let path = folder_app.join(line);
        if !path.exists() {
            continue;
        }
        if fs::remove_file(&path).is_ok() {
            deleted += 1;
        } else {
            remaining.push_str(line);
            remaining.push('\n');
        }
    }
    if remaining.is_empty() {
        let _ = fs::remove_file(&file);
    } else {
        let _ = fs::write(&file, remaining);
    }
    deleted
}

#[cfg(test)]
mod tests {
    use super::super::manifest::fixtures::{signed_archive, keys};
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("projekt-update-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// Zip of a version: a root folder, the executable, a library and a data file.
    fn version_zip(mark: &str) -> Vec<u8> {
        use std::io::Write;
        let mut output = Cursor::new(vec![]);
        let mut z = zip::ZipWriter::new(&mut output);
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (name, content) in [
            (format!("Projekt/{}", name_executable()), format!("exe {mark}")),
            ("Projekt/lib/libx.so".to_string(), format!("lib {mark}")),
            ("Projekt/new.txt".to_string(), format!("fresh {mark}")),
        ] {
            z.start_file(name, options).unwrap();
            z.write_all(content.as_bytes()).unwrap();
        }
        z.finish().unwrap();
        output.into_inner()
    }

    fn version_tar_gz(mark: &str) -> Vec<u8> {
        let mut builder = tar::Builder::new(flate2::write::GzEncoder::new(vec![], flate2::Compression::fast()));
        for (name, content) in [(name_executable(), format!("exe {mark}")), ("lib/libx.so", format!("lib {mark}"))] {
            let mut header = tar::Header::new_gnu();
            header.set_size(content.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder.append_data(&mut header, name, content.as_bytes()).unwrap();
        }
        builder.into_inner().unwrap().finish().unwrap()
    }

    /// Existing application folder: old executable, old library, user's own file.
    fn application(name: &str) -> PathBuf {
        let app = folder(name).join("Projekt");
        fs::create_dir_all(app.join("lib")).unwrap();
        fs::write(app.join(name_executable()), "exe old").unwrap();
        fs::write(app.join("lib/libx.so"), "lib old").unwrap();
        fs::write(app.join("own.txt"), "mine").unwrap();
        app
    }

    fn content(path: PathBuf) -> String {
        fs::read_to_string(path).unwrap()
    }

    fn list(d: &Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }

    #[test]
    fn a_zip_update_replaces_the_files() {
        let app = application("zip");
        let (key, _) = keys();
        let bytes = version_zip("v2");
        let archive = signed_archive(&bytes, "http://x/a.zip");
        let temp = folder("zip-temp");
        install_from_bytes(&bytes, &archive, &key, &app, &temp, &Progress::default()).unwrap();
        assert_eq!(content(app.join(name_executable())), "exe v2");
        assert_eq!(content(app.join("lib/libx.so")), "lib v2");
        assert_eq!(content(app.join("new.txt")), "fresh v2");
        assert_eq!(content(app.join("own.txt")), "mine");
        // No leftovers: neither `.old` nor `.new`.
        assert_eq!(list(&app), ["lib", "new.txt", "own.txt", name_executable()].map(String::from));
        assert_eq!(list(&app.join("lib")), ["libx.so"]);
    }

    #[test]
    fn a_tar_gz_update_replaces_the_files() {
        let app = application("targz");
        let (key, _) = keys();
        let bytes = version_tar_gz("v3");
        let archive = signed_archive(&bytes, "http://x/a.tar.gz");
        let temp = folder("targz-temp");
        install_from_bytes(&bytes, &archive, &key, &app, &temp, &Progress::default()).unwrap();
        assert_eq!(content(app.join(name_executable())), "exe v3");
        assert_eq!(content(app.join("lib/libx.so")), "lib v3");
        assert_eq!(content(app.join("own.txt")), "mine");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(app.join(name_executable())).unwrap().permissions().mode();
            assert_eq!(mode & 0o111, 0o111, "the executable stays executable");
        }
    }

    #[test]
    fn an_invalid_archive_is_rejected_without_writing_anything() {
        let app = application("refusal");
        let before = list(&app);
        let (key, _) = keys();
        let bytes = version_zip("v2");
        let temp = folder("refusal-temp");

        let mut bad_sha = signed_archive(&bytes, "http://x/a.zip");
        bad_sha.sha256 = "00".repeat(32);
        let mut bad_signature = signed_archive(&bytes, "http://x/a.zip");
        bad_signature.signature = signed_archive(b"other", "").signature;
        for archive in [bad_sha, bad_signature] {
            let e = install_from_bytes(&bytes, &archive, &key, &app, &temp, &Progress::default()).unwrap_err();
            assert!(e.contains("SHA-256") || e.contains("signature"), "{e}");
            assert_eq!(list(&app), before);
            assert_eq!(content(app.join(name_executable())), "exe old");
            // Nothing in the temporary folder either: extraction has not started.
            assert!(list(&temp).is_empty());
        }
    }

    #[test]
    fn a_failure_during_replacement_restores_the_old_version() {
        let app = application("rollback");
        let source = folder("rollback-source");
        fs::write(source.join(name_executable()), "exe new").unwrap();
        // `sub` is a folder in the source but a file in the application: placing fails.
        fs::create_dir(source.join("sub")).unwrap();
        fs::write(source.join("sub/f.txt"), "x").unwrap();
        fs::write(app.join("sub"), "file").unwrap();
        let e = replace_files(&source, &app).unwrap_err();
        assert!(e.contains("rétablie"), "{e}");
        assert_eq!(content(app.join(name_executable())), "exe old");
        assert_eq!(content(app.join("lib/libx.so")), "lib old");
        assert_eq!(content(app.join("own.txt")), "mine");
        assert_eq!(content(app.join("sub")), "file");
        assert_eq!(list(&app), ["lib", "own.txt", name_executable(), "sub"].map(String::from));
    }

    #[test]
    fn unknown_formats_and_dangerous_paths_are_rejected() {
        let d = folder("extraction");
        assert!(extract(b"anything", &d).unwrap_err().contains("format"));
        assert!(extract(b"PK\x03\x04truncated", &d).is_err());
        // An archive without an executable is rejected before any replacement.
        let without_exe = folder("no-exe");
        fs::write(without_exe.join("readme.txt"), "x").unwrap();
        assert!(content_root(&without_exe).is_err());
    }

    #[test]
    fn the_noted_old_files_are_cleaned_at_startup() {
        let app = application("cleanup");
        fs::write(app.join("projekt.old"), "x").unwrap();
        fs::write(app.join("user.old"), "mine, not noted").unwrap();
        note_leftovers(&app, &[app.join("projekt.old")]);
        assert_eq!(clean_old(&app), 1);
        assert!(!app.join("projekt.old").exists());
        assert!(app.join("user.old").exists(), "a .old that was not noted is left alone");
        assert!(!app.join(FILE_LEFTOVERS).exists());
        assert_eq!(clean_old(&app), 0);
    }

    #[test]
    fn a_development_build_is_never_replaced() {
        let app = application("dev");
        assert!(can_install(&app));
        fs::create_dir(app.join("deps")).unwrap();
        assert!(!can_install(&app));
        assert!(!can_install(&app.join("missing")));
    }
}
