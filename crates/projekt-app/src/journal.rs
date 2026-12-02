//! Journal file of the application: `projekt.log` in the configuration folder (`logs`
//! subfolder), rotating, timestamped, written through the `log` facade that every crate uses.
//!
//! - Level: `PROJEKT_LOG` (`error`, `warn`, `info`, `debug`, `trace`, `off`), `info` by default.
//! - Rotation: [`FILES`] files of [`MAX_BYTES`] (`projekt.log`, `projekt.log.1` ... `.4`).
//! - Nothing sensitive: the home folder (user name) of every path is replaced by `~` or
//!   `%USERPROFILE%` ([`redact`]); no project content, no environment dump.
//! - The audio lines (target `audio`) are also kept in memory, for the "Copy the audio diagnostic"
//!   command of the Help menu.

use std::collections::VecDeque;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use log::{Level, LevelFilter, Log, Metadata, Record};

/// Name of the variable that sets the level of the journal.
pub const VARIABLE_LEVEL: &str = "PROJEKT_LOG";

/// Size beyond which the journal rotates.
pub const MAX_BYTES: u64 = 2 * 1024 * 1024;

/// Number of journal files kept (the current one included).
pub const FILES: usize = 5;

/// Base name of the journal.
pub const BASE_NAME: &str = "projekt.log";

/// Audio lines kept in memory.
const AUDIO_LINES: usize = 400;

/// Last audio lines copied by "Copy the audio diagnostic".
const AUDIO_LINES_COPIED: usize = 120;

static JOURNAL: OnceLock<Journal> = OnceLock::new();

/// Folder of the journal files: `<configuration>/logs` (`~/.config/projekt/logs` on Linux,
/// `%APPDATA%\projekt\logs` on Windows).
pub fn folder() -> PathBuf {
    crate::project::Configuration::standard().folder().join("logs")
}

/// Level from the value of `PROJEKT_LOG` (`info` if absent or not understood).
pub fn parse_level(value: Option<&str>) -> LevelFilter {
    value.and_then(|v| v.trim().parse().ok()).unwrap_or(LevelFilter::Info)
}

/// Installs the file logger (once). Returns the path of the current journal file. Without a
/// writable folder the journal still goes to the console.
pub fn init() -> PathBuf {
    let dir = folder();
    let filter = parse_level(std::env::var(VARIABLE_LEVEL).ok().as_deref());
    let journal = JOURNAL.get_or_init(|| Journal {
        filter,
        home: dirs::home_dir().map(|h| h.display().to_string()),
        inner: Mutex::new(Inner { file: RotatingFile::new(dir.clone(), BASE_NAME, MAX_BYTES, FILES), audio: VecDeque::new() }),
    });
    if log::set_logger(journal).is_ok() {
        log::set_max_level(filter);
    }
    dir.join(BASE_NAME)
}

/// Path of the current journal file.
pub fn file() -> PathBuf {
    folder().join(BASE_NAME)
}

/// Writes the head of the session: version, system, graphics card and backend, project opened;
/// then lists the audio devices.
pub fn session_header(adapter: &str, project: Option<&Path>) {
    log::info!("---- Projekt session ----");
    log::info!("version: {}", crate::version());
    log::info!("system: {} ({})", system_name(), std::env::consts::ARCH);
    log::info!("graphics: {adapter}");
    project_opened(project);
    projekt_audio::diagnostic::log_inventory();
}

/// Writes the path of the project that has just been opened (`None`: unsaved project).
pub fn project_opened(project: Option<&Path>) {
    match project {
        Some(p) => log::info!("project: {}", p.display()),
        None => log::info!("project: (not saved yet)"),
    }
}

fn system_name() -> String {
    #[cfg(target_os = "linux")]
    if let Ok(text) = fs::read_to_string("/etc/os-release")
        && let Some(name) = text.lines().find_map(|l| l.strip_prefix("PRETTY_NAME="))
    {
        return name.trim_matches('"').to_string();
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        if let Ok(out) = std::process::Command::new("cmd").args(["/C", "ver"]).creation_flags(0x0800_0000).output() {
            let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !text.is_empty() {
                return text;
            }
        }
    }
    std::env::consts::OS.to_string()
}

/// Builds the audio diagnostic in a background thread (never blocks the caller): the receiver
/// gets the text once it is ready, then `wake` is called. The receiver is disconnected without a
/// text if the thread cannot start or fails.
pub fn request_audio_diagnostic(wake: impl FnOnce() + Send + 'static) -> Receiver<String> {
    in_background(audio_diagnostic, wake)
}

fn in_background(produce: impl FnOnce() -> String + Send + 'static, wake: impl FnOnce() + Send + 'static) -> Receiver<String> {
    let (tx, rx) = mpsc::channel();
    let spawned = std::thread::Builder::new().name("projekt-audio-diagnostic".into()).spawn(move || {
        let _ = tx.send(produce());
        wake();
    });
    if let Err(e) = spawned {
        log::error!("cannot start the audio diagnostic thread: {e}");
    }
    rx
}

/// Audio part of the journal, to paste into a message: system, then a fresh list of the audio
/// devices, then the last audio lines of the session. Slow: see [`request_audio_diagnostic`].
fn audio_diagnostic() -> String {
    let mut lines = vec![format!("Projekt {} - {} ({})", crate::version(), system_name(), std::env::consts::ARCH)];
    lines.push("-- audio devices now --".into());
    lines.extend(projekt_audio::diagnostic::inventory());
    lines.push("-- audio journal of the session --".into());
    let audio = JOURNAL.get().map(|j| j.audio_tail(AUDIO_LINES_COPIED)).unwrap_or_default();
    lines.extend(audio);
    let home = dirs::home_dir().map(|h| h.display().to_string());
    redact(&lines.join("\n"), home.as_deref())
}

/// Opens the journal folder with the application of the system.
pub fn open_folder() -> Result<(), String> {
    let dir = folder();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    #[cfg(target_os = "windows")]
    let program = "explorer";
    #[cfg(target_os = "macos")]
    let program = "open";
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let program = "xdg-open";
    std::process::Command::new(program).arg(&dir).spawn().map(|_| ()).map_err(|e| format!("{program}: {e}"))
}

struct Inner {
    file: RotatingFile,
    audio: VecDeque<String>,
}

struct Journal {
    filter: LevelFilter,
    home: Option<String>,
    inner: Mutex<Inner>,
}

impl Journal {
    fn audio_tail(&self, n: usize) -> Vec<String> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let skip = inner.audio.len().saturating_sub(n);
        inner.audio.iter().skip(skip).cloned().collect()
    }
}

/// Own lines (and the audio ones) follow the configured level; the other crates (wgpu, naga...)
/// only write their warnings.
fn allowed(target: &str, level: Level, filter: LevelFilter) -> bool {
    let own_target = target.starts_with("projekt") || target == projekt_audio::diagnostic::TARGET;
    let cap = if own_target { filter } else { filter.min(LevelFilter::Warn) };
    level <= cap
}

impl Log for Journal {
    fn enabled(&self, metadata: &Metadata) -> bool {
        allowed(metadata.target(), metadata.level(), self.filter)
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = redact(&format_line(SystemTime::now(), record.level(), record.target(), &record.args().to_string()), self.home.as_deref());
        eprintln!("{line}");
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.file.write_line(&line);
        if record.target() == projekt_audio::diagnostic::TARGET {
            if inner.audio.len() == AUDIO_LINES {
                inner.audio.pop_front();
            }
            inner.audio.push_back(line);
        }
    }

    fn flush(&self) {}
}

/// "2026-12-01T10:20:30.123Z INFO  audio: message" (UTC).
pub fn format_line(at: SystemTime, level: Level, target: &str, message: &str) -> String {
    let d = at.duration_since(UNIX_EPOCH).unwrap_or_default();
    let (y, mo, da, h, mi, s) = civil(d.as_secs());
    // Messages are one line each: line breaks of a message become a visible mark.
    let message = message.replace(['\r', '\n'], " | ");
    format!("{y:04}-{mo:02}-{da:02}T{h:02}:{mi:02}:{s:02}.{:03}Z {level:<5} {target}: {message}", d.subsec_millis())
}

/// Calendar date and time (UTC) of a Unix timestamp.
fn civil(secs: u64) -> (i64, u32, u32, u32, u32, u32) {
    let days = (secs / 86_400) as i64;
    let rest = (secs % 86_400) as u32;
    // Civil date from the day count (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day, rest / 3600, rest % 3600 / 60, rest % 60)
}

/// Replaces the user name in the paths of `text`: the home folder `home` and any
/// `X:\Users\<name>`, `/home/<name>`, `/Users/<name>` become `%USERPROFILE%` (Windows form) or `~`.
pub fn redact(text: &str, home: Option<&str>) -> String {
    let mut out = text.to_string();
    if let Some(home) = home.filter(|h| h.len() > 3) {
        let windows = home.contains('\\');
        let mark = if windows { "%USERPROFILE%" } else { "~" };
        out = out.replace(home, mark);
        let other = if windows { home.replace('\\', "/") } else { home.replace('/', "\\") };
        out = out.replace(&other, mark);
    }
    out = redact_after(&out, "/home/", "~", false);
    out = redact_after(&out, "/Users/", "~", true);
    redact_windows_users(&out)
}

/// Replaces `<marker><name>` by `replacement`. `drive_check`: the marker must not follow a drive
/// letter (that case is handled by [`redact_windows_users`]).
fn redact_after(text: &str, marker: &str, replacement: &str, drive_check: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(marker) {
        let after = &rest[i + marker.len()..];
        let name_len = after.find(|c: char| matches!(c, '/' | '\\' | ' ' | '"' | '\'' | ',' | ';' | ')' | '\n')).unwrap_or(after.len());
        let after_drive = drive_check && rest[..i].ends_with(':');
        out.push_str(&rest[..i]);
        if name_len == 0 || after_drive || after.starts_with('~') {
            out.push_str(marker);
            rest = after;
        } else {
            out.push_str(replacement);
            rest = &after[name_len..];
        }
    }
    out.push_str(rest);
    out
}

/// `C:\Users\<name>` (or with `/`) becomes `%USERPROFILE%`.
fn redact_windows_users(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(found) = ["\\users\\", "/users/"].iter().filter_map(|m| lower[at..].find(m).map(|i| (at + i, m.len()))).min() {
        let (i, len) = found;
        let has_drive = i >= 2 && text.as_bytes()[i - 1] == b':' && text.as_bytes()[i - 2].is_ascii_alphabetic();
        let after = &text[i + len..];
        let name_len = after.find(|c: char| matches!(c, '/' | '\\' | ' ' | '"' | '\'' | ',' | ';' | ')' | '\n')).unwrap_or(after.len());
        if has_drive && name_len > 0 && !after.starts_with('%') {
            out.push_str(&text[at..i - 2]);
            out.push_str("%USERPROFILE%");
            at = i + len + name_len;
        } else {
            out.push_str(&text[at..i + len]);
            at = i + len;
        }
    }
    out.push_str(&text[at..]);
    out
}

/// Journal file that rotates beyond `max_bytes`: `base`, `base.1` ... `base.<keep - 1>`.
pub struct RotatingFile {
    dir: PathBuf,
    base: String,
    max_bytes: u64,
    keep: usize,
    file: Option<File>,
    size: u64,
}

impl RotatingFile {
    pub fn new(dir: PathBuf, base: &str, max_bytes: u64, keep: usize) -> Self {
        Self { dir, base: base.to_string(), max_bytes, keep: keep.max(1), file: None, size: 0 }
    }

    fn path(&self, rank: usize) -> PathBuf {
        if rank == 0 { self.dir.join(&self.base) } else { self.dir.join(format!("{}.{rank}", self.base)) }
    }

    /// Appends a line (a failure to write is ignored: the journal never stops the application).
    pub fn write_line(&mut self, line: &str) {
        let needed = line.len() as u64 + 1;
        if self.file.is_some() && self.size > 0 && self.size + needed > self.max_bytes {
            self.file = None;
            self.rotate();
        }
        if self.file.is_none() {
            let _ = fs::create_dir_all(&self.dir);
            match OpenOptions::new().create(true).append(true).open(self.path(0)) {
                Ok(f) => {
                    self.size = f.metadata().map(|m| m.len()).unwrap_or(0);
                    self.file = Some(f);
                }
                Err(_) => return,
            }
            // A journal already full at startup rotates before the first line.
            if self.size > 0 && self.size + needed > self.max_bytes {
                self.file = None;
                self.rotate();
                return self.write_line(line);
            }
        }
        if let Some(f) = self.file.as_mut()
            && writeln!(f, "{line}").is_ok()
        {
            self.size += needed;
        }
    }

    /// Shifts the files: the oldest is deleted, `base` becomes `base.1`.
    fn rotate(&mut self) {
        let _ = fs::remove_file(self.path(self.keep - 1));
        for rank in (0..self.keep - 1).rev() {
            let _ = fs::rename(self.path(rank), self.path(rank + 1));
        }
        self.size = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("projekt-journal-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn the_audio_diagnostic_is_built_without_blocking_the_caller() {
        let (release, blocked) = mpsc::channel::<()>();
        let (woken, wake) = mpsc::channel::<()>();
        let rx = in_background(
            move || {
                let _ = blocked.recv();
                "diagnostic".into()
            },
            move || {
                let _ = woken.send(());
            },
        );
        assert_eq!(rx.try_recv(), Err(mpsc::TryRecvError::Empty), "the caller does not wait for the text");
        release.send(()).unwrap();
        wake.recv_timeout(Duration::from_secs(30)).expect("the caller is woken");
        assert_eq!(rx.try_recv().as_deref(), Ok("diagnostic"), "the text is there when the caller is woken");
    }

    #[test]
    fn rotation_keeps_the_configured_number_of_files() {
        let dir = temp("rotation");
        let mut f = RotatingFile::new(dir.clone(), "projekt.log", 100, 3);
        for i in 0..40 {
            f.write_line(&format!("line number {i:04} {}", "x".repeat(30)));
        }
        let names: Vec<_> = (0..5).map(|r| f.path(r).exists()).collect();
        assert_eq!(names, [true, true, true, false, false], "projekt.log, .1 and .2 only");
        for rank in 0..3 {
            assert!(fs::metadata(f.path(rank)).unwrap().len() <= 100, "file {rank} within the limit");
        }
        // The newest line is in the current file, older ones in the rotated files.
        assert!(fs::read_to_string(f.path(0)).unwrap().contains("line number 0039"));
        assert!(!fs::read_to_string(f.path(2)).unwrap().contains("line number 0039"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_full_journal_rotates_when_the_application_starts() {
        let dir = temp("restart");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("projekt.log"), "y".repeat(95)).unwrap();
        let mut f = RotatingFile::new(dir.clone(), "projekt.log", 100, 5);
        f.write_line("new session line");
        assert_eq!(fs::read_to_string(dir.join("projekt.log")).unwrap(), "new session line\n");
        assert_eq!(fs::read_to_string(dir.join("projekt.log.1")).unwrap().len(), 95);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn the_default_rotation_is_five_files_of_two_megabytes() {
        assert_eq!((FILES, MAX_BYTES), (5, 2 * 1024 * 1024));
    }

    #[test]
    fn level_follows_the_variable() {
        assert_eq!(parse_level(None), LevelFilter::Info);
        assert_eq!(parse_level(Some("debug")), LevelFilter::Debug);
        assert_eq!(parse_level(Some(" WARN ")), LevelFilter::Warn);
        assert_eq!(parse_level(Some("off")), LevelFilter::Off);
        assert_eq!(parse_level(Some("n'importe quoi")), LevelFilter::Info);
    }

    #[test]
    fn other_crates_only_write_their_warnings() {
        assert!(allowed("audio", Level::Info, LevelFilter::Info));
        assert!(allowed("projekt_app::app", Level::Debug, LevelFilter::Debug));
        assert!(!allowed("wgpu_core", Level::Info, LevelFilter::Info));
        assert!(allowed("wgpu_core", Level::Warn, LevelFilter::Info));
        assert!(!allowed("audio", Level::Info, LevelFilter::Warn));
    }

    #[test]
    fn lines_are_timestamped_in_utc() {
        let at = UNIX_EPOCH + Duration::from_millis(1_764_584_430_123);
        assert_eq!(format_line(at, Level::Info, "audio", "hello"), "2025-12-01T10:20:30.123Z INFO  audio: hello");
        assert_eq!(format_line(at, Level::Warn, "x", "a\nb"), "2025-12-01T10:20:30.123Z WARN  x: a | b");
        assert_eq!(civil(0), (1970, 1, 1, 0, 0, 0));
        assert_eq!(civil(951_782_400), (2000, 2, 29, 0, 0, 0), "leap day");
    }

    #[test]
    fn the_user_name_is_removed_from_the_paths() {
        assert_eq!(redact("open /home/alice/Documents/a.projekt now", Some("/home/alice")), "open ~/Documents/a.projekt now");
        assert_eq!(redact("/home/bob/x and /Users/carol/y", None), "~/x and ~/y");
        assert_eq!(redact(r"C:\Users\Jean Dupont\AppData\a", Some(r"C:\Users\Jean Dupont")), r"%USERPROFILE%\AppData\a");
        assert_eq!(redact(r"D:\Users\bob\x.log", None), r"%USERPROFILE%\x.log");
        assert_eq!(redact("c:/users/bob/x.log", None), "%USERPROFILE%/x.log");
        assert_eq!(redact(r"C:\Users\Jean Dupont\x", Some(r"C:\Users\Jean Dupont")), r"%USERPROFILE%\x");
        // Without user name in the text: unchanged.
        assert_eq!(redact("output: OUT 1-2 (BEHRINGER UMC 404HD 192k)", Some("/home/alice")), "output: OUT 1-2 (BEHRINGER UMC 404HD 192k)");
        assert_eq!(redact("/home/", None), "/home/");
    }
}
