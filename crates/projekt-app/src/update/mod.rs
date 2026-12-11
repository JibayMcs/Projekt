//! Automatic update: check for a new version at startup (background thread, never blocking),
//! then download, verification (size, SHA-256, ed25519 signature) and in-place installation.
//! See `docs/mises-a-jour.md`.
//!
//! The logic has no interface: the [`Controller`] is polled every frame by the application,
//! which displays the banner, the notes and the progress.

pub mod indicator;
pub mod install;
pub mod manifest;
pub mod network;

use std::ffi::OsString;

use projekt_i18n::t;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};

pub use manifest::Manifest;
pub use network::{Progress, Step};

/// Address of the manifest published by the CI.
pub const URL_MANIFEST: &str = "https://projekt.jibaymcs.fr/mises-a-jour/latest.json";
/// Environment variable that overrides the manifest address.
pub const VARIABLE_URL: &str = "PROJEKT_UPDATE_URL";
/// `PROJEKT_UPDATE=0` disables the startup check (like `--no-update`).
pub const VARIABLE_ACTIVATION: &str = "PROJEKT_UPDATE";
/// Download page opened when in-place installation is impossible.
pub const DEFAULT_PAGE: &str = "https://projekt.jibaymcs.fr/nouveautes/";

const FILE_PREFERENCES: &str = "update.txt";

/// Update preferences, stored in the Projekt configuration folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preferences {
    /// Check for updates at startup (enabled by default).
    pub verify: bool,
    /// Version the user chose to ignore.
    pub ignored: Option<String>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self { verify: true, ignored: None }
    }
}

impl Preferences {
    pub fn from_text(text: &str) -> Self {
        let mut p = Self::default();
        for line in text.lines() {
            match line.split_once('=').map(|(c, v)| (c.trim(), v.trim())) {
                Some(("check", v)) => p.verify = v != "0",
                Some(("ignored", v)) if !v.is_empty() => p.ignored = Some(v.to_string()),
                _ => {}
            }
        }
        p
    }

    pub fn to_text(&self) -> String {
        format!("check={}\nignored={}\n", u8::from(self.verify), self.ignored.as_deref().unwrap_or(""))
    }

    pub fn load(folder_config: &Path) -> Self {
        std::fs::read_to_string(folder_config.join(FILE_PREFERENCES)).map(|t| Self::from_text(&t)).unwrap_or_default()
    }

    pub fn save(&self, folder_config: &Path) -> Result<(), String> {
        let file = folder_config.join(FILE_PREFERENCES);
        std::fs::create_dir_all(folder_config).map_err(|e| t!("io.create", path = folder_config.display(), error = e))?;
        std::fs::write(&file, self.to_text()).map_err(|e| t!("io.write", path = file.display(), error = e))
    }
}

/// Manifest address: the environment variable if set, otherwise the CI one.
pub fn url_manifest(variable: Option<&str>) -> String {
    variable.map(str::trim).filter(|v| !v.is_empty()).unwrap_or(URL_MANIFEST).to_string()
}

/// What happened since the last frame, to report to the user.
#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    /// A newer version is published (number).
    Available(String),
    /// User-requested check: nothing newer.
    UpToDate,
    /// User-requested check: failure (automatic failures stay silent).
    Error(String),
    InstallSucceeded,
    InstallFailed(String),
}

struct Install {
    progress: Arc<Progress>,
    result: Receiver<Result<(), String>>,
}

pub struct Controller {
    pub prefs: Preferences,
    folder_config: PathBuf,
    url: String,
    key_public: Vec<u8>,
    version_current: String,
    folder_app: Option<PathBuf>,
    check: Option<(Receiver<Result<Manifest, String>>, bool)>,
    /// Newer version found (and not ignored).
    pub available: Option<Manifest>,
    /// Banner visible ("Later" hides it until the next startup).
    pub banner: bool,
    pub notes_open: bool,
    /// In-place installation possible for the available version (computed once).
    can_install: bool,
    install: Option<Install>,
}

impl Controller {
    /// `folder_app`: folder of the executable (`None` if not found: no installation).
    pub fn new(folder_config: PathBuf, url: String, folder_app: Option<PathBuf>) -> Self {
        Self {
            prefs: Preferences::load(&folder_config),
            folder_config,
            url,
            key_public: manifest::decode_key(manifest::PUBLIC_KEY).unwrap_or_default(),
            version_current: crate::version().to_string(),
            folder_app,
            check: None,
            available: None,
            banner: false,
            notes_open: false,
            can_install: false,
            install: None,
        }
    }

    /// Application controller: folder of the running executable, address from the environment.
    /// Also deletes the `.old` files of a previous update.
    pub fn standard(folder_config: PathBuf) -> Self {
        let folder_app = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf));
        if let Some(d) = &folder_app {
            install::clean_old(d);
        }
        Self::new(folder_config, url_manifest(std::env::var(VARIABLE_URL).ok().as_deref()), folder_app)
    }

    /// Starts the startup check, unless the preference is off or `disabled` is set
    /// (`--no-update`, `PROJEKT_UPDATE=0`). No network access in those cases.
    pub fn at_startup(&mut self, disabled: bool) {
        if self.prefs.verify && !disabled {
            self.verify(false);
        }
    }

    /// Checks in a background thread. `manual`: the user expects an answer, even "up to date"
    /// or an error.
    pub fn verify(&mut self, manual: bool) {
        if self.check.is_some() || self.install.is_some() {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        let url = self.url.clone();
        std::thread::spawn(move || {
            let r = network::download_text(&url, manifest::SIZE_MAX_MANIFEST).and_then(|t| manifest::parse(&t));
            let _ = sender.send(r);
        });
        self.check = Some((receiver, manual));
    }

    pub fn check_in_progress(&self) -> bool {
        self.check.is_some()
    }

    /// To call every frame: collects the results of the threads.
    pub fn probe(&mut self) -> Vec<Event> {
        let mut events = vec![];
        if let Some((receiver, manual)) = &self.check {
            let manual = *manual;
            match receiver.try_recv() {
                Ok(r) => {
                    self.check = None;
                    events.extend(self.process_manifest(r, manual));
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => self.check = None,
            }
        }
        if let Some(i) = &self.install {
            match i.result.try_recv() {
                Ok(Ok(())) => {
                    self.install = None;
                    events.push(Event::InstallSucceeded);
                }
                Ok(Err(e)) => {
                    self.install = None;
                    eprintln!("update: {e}");
                    events.push(Event::InstallFailed(e));
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.install = None;
                    events.push(Event::InstallFailed(t!("update.error.interrupted")));
                }
            }
        }
        events
    }

    fn process_manifest(&mut self, r: Result<Manifest, String>, manual: bool) -> Option<Event> {
        let manifest = match r {
            Ok(m) => m,
            Err(e) => {
                // Silent at startup: a missing network is not a problem.
                eprintln!("update: {e}");
                return manual.then_some(Event::Error(e));
            }
        };
        match manifest::is_newer(&manifest.version, &self.version_current) {
            Ok(true) => {
                if !manual && self.prefs.ignored.as_deref() == Some(manifest.version.as_str()) {
                    return None;
                }
                let version = manifest.version.clone();
                self.can_install = manifest.archive().is_some() && self.folder_app.as_deref().is_some_and(install::can_install);
                self.available = Some(manifest);
                self.banner = true;
                Some(Event::Available(version))
            }
            Ok(false) => manual.then_some(Event::UpToDate),
            Err(e) => {
                eprintln!("update: {e}");
                manual.then_some(Event::Error(e))
            }
        }
    }

    /// "Later": hides the banner until the next startup.
    pub fn later(&mut self) {
        self.banner = false;
        self.notes_open = false;
    }

    /// "Ignore this version": remembered, the banner does not come back for it.
    pub fn ignore(&mut self) -> Result<(), String> {
        if let Some(m) = self.available.take() {
            self.prefs.ignored = Some(m.version);
        }
        self.banner = false;
        self.notes_open = false;
        self.prefs.save(&self.folder_config)
    }

    /// Changes the "Check for updates at startup" preference and stores it.
    pub fn set_check(&mut self, verify: bool) -> Result<(), String> {
        self.prefs.verify = verify;
        self.prefs.save(&self.folder_config)
    }

    /// Is in-place installation possible? (archive published for this platform, application
    /// folder writable)
    pub fn install_possible(&self) -> bool {
        self.available.is_some() && self.can_install
    }

    pub fn installing(&self) -> bool {
        self.install.is_some()
    }

    pub fn progress(&self) -> Option<&Progress> {
        self.install.as_ref().map(|i| i.progress.as_ref())
    }

    /// Application folder (the one of the executable).
    pub fn folder_app(&self) -> Option<&Path> {
        self.folder_app.as_deref()
    }

    /// Page to open when in-place installation is not possible, in the current language.
    pub fn page(&self) -> String {
        self.available
            .as_ref()
            .map(|m| m.page_in(projekt_i18n::language()).to_string())
            .filter(|p| !p.is_empty())
            .unwrap_or_else(|| DEFAULT_PAGE.to_string())
    }

    /// Downloads, verifies then installs the available version, in a background thread.
    pub fn install(&mut self) -> Result<(), String> {
        if self.install.is_some() {
            return Ok(());
        }
        let archive = self.available.as_ref().and_then(|m| m.archive()).cloned().ok_or_else(|| t!("update.error.no_archive"))?;
        let folder = self.folder_app.clone().ok_or_else(|| t!("update.error.folder_not_found"))?;
        let key = self.key_public.clone();
        let progress = Arc::new(Progress::default());
        let (sender, result) = mpsc::channel();
        let p = progress.clone();
        std::thread::spawn(move || {
            let _ = sender.send(install::install(&archive, &key, &folder, &p));
        });
        self.install = Some(Install { progress, result });
        Ok(())
    }
}

/// Opens a web page in the default browser.
pub fn open_page(url: &str) -> Result<(), String> {
    network::url_allowed(url)?;
    let mut command = if cfg!(windows) {
        let mut c = std::process::Command::new("rundll32");
        c.args(["url.dll,FileProtocolHandler", url]);
        c
    } else {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(url);
        c
    };
    command.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    command.spawn().map(|_| ()).map_err(|e| t!("update.error.open_url", url = url, error = e))
}

/// Requested restart: program and arguments.
static RESTART: Mutex<Option<(PathBuf, Vec<OsString>)>> = Mutex::new(None);

/// Program to restart after the installation: the `projekt.sh` launcher if it exists (Linux,
/// it points to the shipped libraries), otherwise the executable. The executable path is taken
/// before the installation: afterwards, Linux shows the old file as deleted.
pub fn restart_program(folder_app: &Path, exe: &Path) -> PathBuf {
    let launcher = folder_app.join("projekt.sh");
    if cfg!(unix) && launcher.is_file() { launcher } else { exe.to_path_buf() }
}

/// Schedules the restart of the application with `project` once the window is closed.
pub fn request_restart(program: PathBuf, project: Option<PathBuf>) {
    let args = project.into_iter().map(PathBuf::into_os_string).collect();
    *RESTART.lock().unwrap_or_else(|e| e.into_inner()) = Some((program, args));
}

pub fn restart_requested() -> bool {
    RESTART.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// Launches the new version if a restart is requested. To call once the interface is closed
/// and destroyed: the ports (MCP, Projekt Link) are then free for the new process.
pub fn restart_if_request() -> Result<(), String> {
    let Some((program, args)) = RESTART.lock().unwrap_or_else(|e| e.into_inner()).take() else { return Ok(()) };
    std::process::Command::new(&program)
        .args(&args)
        .spawn()
        .map(|_| ())
        .map_err(|e| t!("update.error.relaunch", path = program.display(), error = e))
}

#[cfg(test)]
mod tests {
    use super::manifest::fixtures::{signed_archive, keys};
    use super::*;
    use std::collections::HashMap;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    /// Small local HTTP server on an ephemeral port (never 47810 nor 47811): serves fixed paths
    /// and counts the received connections.
    struct Server {
        base: String,
        connections: Arc<AtomicUsize>,
        routes: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    }

    impl Server {
        fn publish(&self, path: &str, body: Vec<u8>) {
            self.routes.lock().unwrap().insert(path.to_string(), body);
        }
    }

    fn server(routes: HashMap<String, Vec<u8>>) -> Server {
        let routes = Arc::new(Mutex::new(routes));
        let routes_thread = routes.clone();
        let listen = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listen.local_addr().unwrap().port();
        assert!(port != 47810 && port != 47811);
        let connections = Arc::new(AtomicUsize::new(0));
        let counter = connections.clone();
        std::thread::spawn(move || {
            for stream in listen.incoming() {
                let Ok(mut stream) = stream else { continue };
                counter.fetch_add(1, Ordering::SeqCst);
                let mut request = vec![0u8; 4096];
                let n = stream.read(&mut request).unwrap_or(0);
                let text = String::from_utf8_lossy(&request[..n]).into_owned();
                let path = text.split_whitespace().nth(1).unwrap_or("/").to_string();
                let found = routes_thread.lock().unwrap().get(&path).cloned();
                let (status, body) = match found {
                    Some(c) => ("200 OK", c),
                    None => ("404 Not Found", b"missing".to_vec()),
                };
                let header = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = stream.write_all(header.as_bytes());
                let _ = stream.write_all(&body);
            }
        });
        Server { base: format!("http://127.0.0.1:{port}"), connections, routes }
    }

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("projekt-update-ctrl-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn controller(name: &str, url: String, app: Option<PathBuf>) -> Controller {
        let mut c = Controller::new(folder(name).join("config"), url, app);
        c.key_public = keys().0;
        c
    }

    fn wait(c: &mut Controller) -> Vec<Event> {
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(15) {
            let e = c.probe();
            if !e.is_empty() {
                return e;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("no event");
    }

    fn manifest_json(version: &str, url_archive: &str, archive: &manifest::Archive) -> String {
        format!(
            r##"{{"version":"{version}","date":"2026-12-01","notes":"# News\n- better","page":"https://projekt.jibaymcs.fr/nouveautes/",
            "assets":{{"{}":{{"url":"{url_archive}","sha256":"{}","taille":{},"signature":"{}"}}}}}}"##,
            manifest::platform().unwrap_or("windows-x64"),
            archive.sha256,
            archive.size,
            archive.signature
        )
    }

    fn test_archive() -> Vec<u8> {
        use std::io::Cursor;
        let mut output = Cursor::new(vec![]);
        let mut z = zip::ZipWriter::new(&mut output);
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        z.start_file(install::name_executable(), options).unwrap();
        z.write_all(b"exe version 9.9.9").unwrap();
        z.finish().unwrap();
        output.into_inner()
    }

    #[test]
    fn preferences_are_read_back() {
        let p = Preferences { verify: false, ignored: Some("0.4.0".into()) };
        assert_eq!(Preferences::from_text(&p.to_text()), p);
        assert_eq!(Preferences::from_text(""), Preferences::default());
        assert!(Preferences::default().verify);
        let d = folder("prefs");
        p.save(&d).unwrap();
        assert_eq!(Preferences::load(&d), p);
    }

    #[test]
    fn the_url_is_overridden_by_the_variable() {
        assert_eq!(url_manifest(None), URL_MANIFEST);
        assert_eq!(url_manifest(Some("  ")), URL_MANIFEST);
        assert_eq!(url_manifest(Some("http://127.0.0.1:1/x.json")), "http://127.0.0.1:1/x.json");
    }

    #[test]
    fn no_network_access_if_the_preference_is_off_or_the_option_is_given() {
        let s = server(HashMap::new());
        let url = format!("{}/latest.json", s.base);

        let mut c = controller("disabled", url.clone(), None);
        c.prefs.verify = false;
        c.at_startup(false);
        assert!(!c.check_in_progress());

        let mut c = controller("option", url.clone(), None);
        c.at_startup(true);
        assert!(!c.check_in_progress());

        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(s.connections.load(Ordering::SeqCst), 0);

        // Preference on: a single request, in the background.
        let mut c = controller("enabled", url, None);
        c.at_startup(false);
        assert!(c.check_in_progress());
        let _ = wait_or_nothing(&mut c);
        assert_eq!(s.connections.load(Ordering::SeqCst), 1);
    }

    /// Waits for the end of an automatic check (which may report nothing).
    fn wait_or_nothing(c: &mut Controller) -> Vec<Event> {
        let started = Instant::now();
        let mut all = vec![];
        while c.check_in_progress() && started.elapsed() < Duration::from_secs(15) {
            all.extend(c.probe());
            std::thread::sleep(Duration::from_millis(10));
        }
        all
    }

    #[test]
    fn a_newer_version_is_reported_then_installed_from_a_local_server() {
        if manifest::platform().is_none() {
            return;
        }
        let bytes = test_archive();
        let archive = signed_archive(&bytes, "");
        let s = server(HashMap::new());
        s.publish("/Projekt-9.9.9.zip", bytes);
        s.publish("/latest.json", manifest_json("9.9.9", &format!("{}/Projekt-9.9.9.zip", s.base), &archive).into_bytes());
        let m = &s;

        let app = folder("installation").join("Projekt");
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(app.join(install::name_executable()), "exe old").unwrap();
        let mut c = controller("server", format!("{}/latest.json", m.base), Some(app.clone()));

        c.verify(true);
        assert_eq!(wait(&mut c), [Event::Available("9.9.9".into())]);
        assert!(c.banner);
        assert!(c.available.as_ref().unwrap().notes.contains("better"));
        assert!(c.install_possible());

        c.install().unwrap();
        assert_eq!(wait(&mut c), [Event::InstallSucceeded]);
        assert_eq!(std::fs::read_to_string(app.join(install::name_executable())).unwrap(), "exe version 9.9.9");
        assert!(!c.installing());
    }

    #[test]
    fn a_badly_signed_archive_served_over_the_network_is_rejected_without_writing_anything() {
        if manifest::platform().is_none() {
            return;
        }
        let bytes = test_archive();
        let mut archive = signed_archive(&bytes, "");
        archive.signature = signed_archive(b"other", "").signature;
        let s = server(HashMap::new());
        s.publish("/a.zip", bytes);
        s.publish("/latest.json", manifest_json("9.9.9", &format!("{}/a.zip", s.base), &archive).into_bytes());
        let m = &s;

        let app = folder("network-refusal").join("Projekt");
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(app.join(install::name_executable()), "exe old").unwrap();
        let mut c = controller("refusal", format!("{}/latest.json", m.base), Some(app.clone()));
        c.verify(true);
        wait(&mut c);
        c.install().unwrap();
        let e = wait(&mut c);
        assert!(matches!(&e[..], [Event::InstallFailed(m)] if m.contains("signature")), "{e:?}");
        assert_eq!(std::fs::read_to_string(app.join(install::name_executable())).unwrap(), "exe old");
        assert_eq!(std::fs::read_dir(&app).unwrap().count(), 1);
    }

    #[test]
    fn up_to_date_error_and_ignored_version() {
        let mut routes = HashMap::new();
        routes.insert("/equal.json".to_string(), format!(r#"{{"version":"{}"}}"#, crate::version()).into_bytes());
        routes.insert("/newer.json".to_string(), br#"{"version":"99.0.0"}"#.to_vec());
        routes.insert("/broken.json".to_string(), b"not json".to_vec());
        let s = server(routes);

        let mut c = controller("equal", format!("{}/equal.json", s.base), None);
        c.verify(true);
        assert_eq!(wait(&mut c), [Event::UpToDate]);
        assert!(c.available.is_none());

        let mut c = controller("broken", format!("{}/broken.json", s.base), None);
        c.verify(true);
        assert!(matches!(&wait(&mut c)[..], [Event::Error(_)]));
        // An automatic error stays silent.
        c.verify(false);
        assert!(wait_or_nothing(&mut c).is_empty());
        let mut c = controller("not-found", format!("{}/missing.json", s.base), None);
        c.verify(false);
        assert!(wait_or_nothing(&mut c).is_empty());

        // Ignored version: no more banner at startup, but a manual check shows it.
        let mut c = controller("ignored", format!("{}/newer.json", s.base), None);
        c.verify(false);
        assert_eq!(wait(&mut c), [Event::Available("99.0.0".into())]);
        c.ignore().unwrap();
        assert!(!c.banner && c.available.is_none());
        assert_eq!(Preferences::load(&c.folder_config).ignored.as_deref(), Some("99.0.0"));
        c.verify(false);
        assert!(wait_or_nothing(&mut c).is_empty());
        assert!(c.available.is_none());
        c.verify(true);
        assert_eq!(wait(&mut c), [Event::Available("99.0.0".into())]);
        c.later();
        assert!(!c.banner);
    }

    #[test]
    fn the_restart_picks_the_launcher_if_it_exists() {
        let app = folder("restart");
        let exe = app.join("projekt");
        assert_eq!(restart_program(&app, &exe), exe);
        std::fs::write(app.join("projekt.sh"), "#!/bin/sh\n").unwrap();
        if cfg!(unix) {
            assert_eq!(restart_program(&app, &exe), app.join("projekt.sh"));
        }
    }
}
