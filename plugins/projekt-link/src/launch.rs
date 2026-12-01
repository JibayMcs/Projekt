//! Launching Projekt from the plugin (called by the interface, never by the audio thread).
//!
//! - Windows: `Projekt.exe` launched directly (default `%LOCALAPPDATA%\Programs\Projekt\Projekt.exe`).
//! - Wine: a Unix path (starting with `/`) is launched through `start.exe /unix <path>`
//!   (default `$HOME/.local/bin/projekt`, using the Linux HOME variable, otherwise `/home/<user>/.local/bin/projekt`).

use crate::status::StatusShared;
use std::process::Command;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaunchOutcome {
    /// Projekt already responds: nothing is launched.
    AlreadyRunning,
    Launched,
}

/// Command to run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchSpec {
    pub program: String,
    pub args: Vec<String>,
}

/// True if the process runs under Wine (`wine_get_version` export of ntdll).
pub fn is_wine() -> bool {
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        extern "system" {
            fn GetModuleHandleA(name: *const u8) -> *mut c_void;
            fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
        }
        // SAFETY: NUL-terminated C strings, calls without side effects.
        unsafe {
            let h = GetModuleHandleA(b"ntdll.dll\0".as_ptr());
            !h.is_null() && !GetProcAddress(h, b"wine_get_version\0".as_ptr()).is_null()
        }
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Default path. `env` reads an environment variable.
pub fn default_path_with(wine: bool, env: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    if wine {
        let home = env("HOME").filter(|h| h.starts_with('/'));
        if let Some(h) = home {
            return Some(format!("{}/.local/bin/projekt", h.trim_end_matches('/')));
        }
        let user = env("USER").or_else(|| env("USERNAME")).filter(|u| !u.is_empty())?;
        return Some(format!("/home/{user}/.local/bin/projekt"));
    }
    let base = env("LOCALAPPDATA").filter(|b| !b.is_empty())?;
    Some(format!("{}\\Programs\\Projekt\\Projekt.exe", base.trim_end_matches('\\')))
}

pub fn default_path() -> Option<String> {
    default_path_with(is_wine(), &|k| std::env::var(k).ok())
}

/// Builds the command: under Wine, a Unix path goes through `start.exe /unix`.
pub fn build_spec(path: &str, wine: bool) -> LaunchSpec {
    if wine && path.starts_with('/') {
        LaunchSpec { program: "start.exe".into(), args: vec!["/unix".into(), path.into()] }
    } else {
        LaunchSpec { program: path.into(), args: Vec::new() }
    }
}

/// Launches Projekt with `path` (empty = default path), unless Projekt already responds (status received).
pub fn launch_projekt(path: &str, status: &StatusShared) -> Result<LaunchOutcome, String> {
    if status.is_connected() {
        return Ok(LaunchOutcome::AlreadyRunning);
    }
    let wine = is_wine();
    let path = match path.trim() {
        "" => default_path().ok_or_else(|| "Chemin de Projekt introuvable : renseignez-le dans le plugin.".to_string())?,
        p => p.to_string(),
    };
    let spec = build_spec(&path, wine);
    let mut cmd = Command::new(&spec.program);
    cmd.args(&spec.args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP: Projekt outlives the host and does not inherit its console.
        cmd.creation_flags(0x0000_0008 | 0x0000_0200);
    }
    match cmd.spawn() {
        Ok(_) => Ok(LaunchOutcome::Launched),
        Err(e) => Err(format!("Impossible de lancer {path} : {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |k| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string())
    }

    #[test]
    fn windows_default() {
        let e = env(&[("LOCALAPPDATA", "C:\\Users\\jb\\AppData\\Local")]);
        assert_eq!(
            default_path_with(false, &e).as_deref(),
            Some("C:\\Users\\jb\\AppData\\Local\\Programs\\Projekt\\Projekt.exe")
        );
        assert_eq!(default_path_with(false, &env(&[])), None);
    }

    #[test]
    fn wine_default_home_then_user() {
        let e = env(&[("HOME", "/home/jb"), ("USER", "autre")]);
        assert_eq!(default_path_with(true, &e).as_deref(), Some("/home/jb/.local/bin/projekt"));
        // Windows-style HOME: falls back to /home/<user>
        let e = env(&[("HOME", "C:\\users\\jb"), ("USERNAME", "jb")]);
        assert_eq!(default_path_with(true, &e).as_deref(), Some("/home/jb/.local/bin/projekt"));
        assert_eq!(default_path_with(true, &env(&[])), None);
    }

    #[test]
    fn wine_unix_command_via_start() {
        assert_eq!(
            build_spec("/home/jb/.local/bin/projekt", true),
            LaunchSpec { program: "start.exe".into(), args: vec!["/unix".into(), "/home/jb/.local/bin/projekt".into()] }
        );
        // Windows path under Wine, or Unix path outside Wine: direct launch
        assert_eq!(build_spec("C:\\P\\Projekt.exe", true).program, "C:\\P\\Projekt.exe");
        assert_eq!(build_spec("/usr/bin/projekt", false), LaunchSpec { program: "/usr/bin/projekt".into(), args: vec![] });
    }

    #[test]
    fn readable_failure() {
        let st = StatusShared::new();
        let err = launch_projekt("/chemin/qui/n/existe/pas", &st).unwrap_err();
        assert!(err.contains("Impossible de lancer"));
    }
}
