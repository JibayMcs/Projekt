//! Temporary Wi-Fi network created by this machine, for a phone without any other link.
//!
//! On Linux, through NetworkManager (`nmcli`):
//! 1. [`Manager::check`] only reads, and tells what creating the network would cut;
//! 2. [`Manager::start`] needs a [`UserConsent`], given by a click after that warning;
//! 3. [`Hotspot::close`] (or its drop) removes the network and brings the previous one back;
//! 4. [`Manager::recover`], called when Projekt starts, does it after a crash.
//!
//! What must be undone is written in a journal *before* the network is touched. The profile is
//! ours alone (random name), is never saved by NetworkManager (`save no`: a reboot forgets it)
//! and never connects on its own. No other profile is modified.
//!
//! On Windows the creation is not automatic: see `docs/dev/td/calibrage-telephone.md`.
//!
//! These calls take up to a minute: never from the thread of the interface.

use std::fs;
use std::io::{self, Write};
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::process::Command;

use projekt_i18n::t;
use serde::{Deserialize, Serialize};

use crate::instance_lock::{Held, Lock, acquire};

const JOURNAL: &str = "phone-hotspot.json";
const LOCK: &str = "phone-hotspot.lock";
/// Seconds given to NetworkManager to connect.
const CONNECT_WAIT: &str = "30";
/// Exit code of `nmcli` for a profile that does not exist.
const NOT_FOUND: i32 = 10;

/// Proof that the user asked for the network, having read [`Offer::warning`].
#[derive(Debug)]
pub struct UserConsent(());

impl UserConsent {
    /// To be called only where the click on the button is handled.
    pub fn from_click() -> Self {
        Self(())
    }
}

/// Whether this machine can create a network.
#[derive(Debug, PartialEq, Eq)]
pub enum Availability {
    Ready(Offer),
    /// Windows: the user does it in the settings (see [`open_system_settings`]).
    SystemSettings,
    NoManager,
    WifiOff,
    NoCard,
}

impl Availability {
    /// What to show to the user before anything else.
    pub fn message(&self) -> String {
        match self {
            Self::Ready(offer) => offer.warning(),
            Self::SystemSettings => t!("phone_link.hotspot.system_settings"),
            Self::NoManager => t!("phone_link.hotspot.no_manager"),
            Self::WifiOff => t!("phone_link.hotspot.wifi_off"),
            Self::NoCard => t!("phone_link.hotspot.no_card"),
        }
    }
}

/// A network that can be created, and what it would cut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    device: String,
    /// Connection in progress on this card.
    current: Option<Connection>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Connection {
    name: String,
    uuid: String,
}

impl Offer {
    /// Must be read by the user before the click.
    pub fn warning(&self) -> String {
        match &self.current {
            Some(current) => t!("phone_link.hotspot.warning_active", name = current.name),
            None => t!("phone_link.hotspot.warning_idle"),
        }
    }
}

/// What must be undone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Journal {
    /// Name of our profile.
    profile: String,
    device: String,
    /// Connection that was active on the card.
    previous: Option<String>,
}

/// Result of a restoration that removed our network.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Restored {
    /// The previous connection is back, or there was none.
    Complete,
    /// The previous connection did not come back: to be told to the user.
    NotReconnected,
}

impl Restored {
    pub fn warning(self) -> Option<String> {
        (self == Self::NotReconnected).then(|| t!("phone_link.hotspot.not_reconnected"))
    }
}

struct Failed {
    code: Option<i32>,
    text: String,
}

/// Access to NetworkManager, and the folder of the journal.
#[derive(Debug, Clone)]
pub struct Manager {
    program: PathBuf,
    folder: PathBuf,
}

impl Manager {
    /// `folder`: the configuration folder of Projekt.
    pub fn new(folder: &Path) -> Self {
        Self { program: "nmcli".into(), folder: folder.to_path_buf() }
    }

    fn run(&self, args: &[&str]) -> Result<String, Failed> {
        // Fixed language: the output is parsed.
        let output = Command::new(&self.program)
            .args(args)
            .env("LC_ALL", "C.UTF-8")
            .stdin(std::process::Stdio::null())
            .output()
            .map_err(|e| Failed { code: None, text: e.to_string() })?;
        if output.status.success() {
            return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
        }
        let text = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Err(Failed { code: output.status.code(), text })
    }

    /// Looks for a card able to create a network. Only reads.
    pub fn check(&self) -> Availability {
        if cfg!(windows) {
            return Availability::SystemSettings;
        }
        let Ok(radio) = self.run(&["-t", "-f", "WIFI", "radio"]) else { return Availability::NoManager };
        let Ok(devices) = self.run(&["-t", "-f", "DEVICE,TYPE,STATE", "device", "status"]) else { return Availability::NoManager };
        let cards: Vec<String> = devices
            .lines()
            .map(fields)
            .filter(|f| f.len() == 3 && f[1] == "wifi" && f[2] != "unmanaged")
            .map(|mut f| f.swap_remove(0))
            .collect();
        if !cards.is_empty() && radio.trim() != "enabled" {
            return Availability::WifiOff;
        }
        let mut offers: Vec<Offer> = cards.into_iter().filter_map(|device| self.offer(device)).collect();
        // A free card first: nothing is cut.
        offers.sort_by_key(|o| o.current.is_some());
        offers.into_iter().next().map_or(Availability::NoCard, Availability::Ready)
    }

    fn offer(&self, device: String) -> Option<Offer> {
        let text = self.run(&["-t", "-f", "GENERAL.CONNECTION,GENERAL.CON-UUID,WIFI-PROPERTIES.AP", "device", "show", &device]).ok()?;
        if value(&text, "WIFI-PROPERTIES.AP")? != "yes" {
            return None;
        }
        let current = value(&text, "GENERAL.CON-UUID").map(|uuid| Connection {
            name: value(&text, "GENERAL.CONNECTION").unwrap_or_else(|| uuid.clone()),
            uuid,
        });
        Some(Offer { device, current })
    }

    /// Creates the network. Everything is put back if it fails.
    pub fn start(&self, offer: Offer, _consent: UserConsent) -> Result<Hotspot, String> {
        let held = match self.lock(true) {
            Lock::Acquired(held) => held,
            Lock::Busy => return Err(t!("phone_link.hotspot.busy")),
            Lock::Missing => return Err(t!("phone_link.hotspot.journal", e = io::ErrorKind::NotFound)),
            Lock::Unknown(e) => return Err(t!("phone_link.hotspot.journal", e = e)),
        };
        // Left by a crash: undone first, otherwise its journal would be lost.
        self.undo()?;
        let secret = |length: usize| -> Result<String, String> {
            // Without the characters that are easily confused, for whoever types the password.
            const LETTERS: &[u8; 32] = b"abcdefghijkmnpqrstuvwxyz23456789";
            Ok(super::random_bytes::<16>()?.iter().take(length).map(|b| char::from(LETTERS[usize::from(b % 32)])).collect())
        };
        let ssid = format!("Projekt-{}", secret(4)?);
        let password = secret(16)?;
        let journal = Journal {
            profile: format!("Projekt calibration {}", secret(8)?),
            device: offer.device,
            previous: offer.current.map(|c| c.uuid),
        };
        self.write_journal(&journal).map_err(|e| t!("phone_link.hotspot.journal", e = e))?;
        // From here on, any way out restores.
        let mut hotspot = Hotspot { manager: self.clone(), device: journal.device.clone(), ssid, password, address: None, open: true, _held: held };
        match self.create(&journal, &hotspot.ssid, &hotspot.password) {
            Ok(address) => {
                hotspot.address = address;
                Ok(hotspot)
            }
            Err(failed) => {
                let mut message = t!("phone_link.hotspot.start_failed", e = failed.text);
                match hotspot.close() {
                    Ok(restored) => message.extend(restored.warning().map(|w| format!("\n{w}"))),
                    Err(e) => message = format!("{message}\n{e}"),
                }
                Err(message)
            }
        }
    }

    fn create(&self, journal: &Journal, ssid: &str, password: &str) -> Result<Option<Ipv4Addr>, Failed> {
        let (device, profile) = (journal.device.as_str(), journal.profile.as_str());
        #[rustfmt::skip]
        self.run(&[
            "connection", "add", "save", "no", "type", "wifi", "ifname", device, "con-name", profile,
            "autoconnect", "no", "ssid", ssid, "mode", "ap", "--",
            // 2.4 GHz: every phone has it, and creating a network at 5 GHz is often forbidden.
            "wifi.band", "bg",
            "wifi-sec.key-mgmt", "wpa-psk", "wifi-sec.proto", "rsn", "wifi-sec.pairwise", "ccmp",
            "wifi-sec.group", "ccmp", "wifi-sec.pmf", "disable", "wifi-sec.psk", password,
            "ipv4.method", "shared", "ipv6.method", "disabled",
        ])?;
        self.run(&["--wait", CONNECT_WAIT, "connection", "up", "id", profile, "ifname", device])?;
        let address = self.run(&["-t", "-f", "IP4.ADDRESS", "device", "show", device])?;
        Ok(value(&address, "IP4.ADDRESS[1]").and_then(|a| a.split('/').next()?.parse().ok()))
    }

    /// Undoes what a crash left behind. `None`: nothing to do, the usual case, for which no
    /// command is run. A network still in use by another window of Projekt is left alone.
    pub fn recover(&self) -> Result<Option<Restored>, String> {
        if !self.folder.join(JOURNAL).exists() {
            return Ok(None);
        }
        match self.lock(true) {
            Lock::Acquired(_held) => self.undo(),
            Lock::Busy | Lock::Missing => Ok(None),
            Lock::Unknown(e) => Err(t!("phone_link.hotspot.restore_failed", e = e)),
        }
    }

    fn lock(&self, create: bool) -> Lock {
        if let Err(e) = fs::create_dir_all(&self.folder) {
            return Lock::Unknown(e);
        }
        acquire(&self.folder.join(LOCK), create)
    }

    /// Follows the journal, with the lock held. The journal stays if our network could not be
    /// removed, so that the next start tries again.
    fn undo(&self) -> Result<Option<Restored>, String> {
        let path = self.folder.join(JOURNAL);
        let failed = |e: &dyn std::fmt::Display| t!("phone_link.hotspot.restore_failed", e = e);
        let text = match fs::read(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(failed(&e)),
        };
        let restored = match serde_json::from_slice::<Journal>(&text) {
            Ok(journal) => self.restore(&journal).map_err(|e| failed(&e.text))?,
            Err(e) => {
                // Written atomically: not one of ours. There is nothing to follow in it.
                log::warn!("phone link: unreadable hotspot journal: {e}");
                Restored::Complete
            }
        };
        fs::remove_file(&path).map_err(|e| failed(&e))?;
        Ok(Some(restored))
    }

    fn restore(&self, journal: &Journal) -> Result<Restored, Failed> {
        match self.run(&["connection", "delete", "id", &journal.profile]) {
            Ok(_) => {}
            // Never created, or forgotten by a reboot: the network is no longer our doing.
            Err(e) if e.code == Some(NOT_FOUND) => return Ok(Restored::Complete),
            Err(e) => return Err(e),
        }
        let Some(previous) = &journal.previous else { return Ok(Restored::Complete) };
        // NetworkManager may already be reconnecting, or the user may have chosen another network.
        let active = self.run(&["-t", "-f", "GENERAL.CON-UUID", "device", "show", &journal.device]);
        if active.is_ok_and(|text| value(&text, "GENERAL.CON-UUID").is_some()) {
            return Ok(Restored::Complete);
        }
        match self.run(&["--wait", CONNECT_WAIT, "connection", "up", "uuid", previous, "ifname", &journal.device]) {
            Ok(_) => Ok(Restored::Complete),
            Err(e) => {
                log::warn!("phone link: previous connection not restored: {}", e.text);
                Ok(Restored::NotReconnected)
            }
        }
    }

    fn write_journal(&self, journal: &Journal) -> io::Result<()> {
        let path = self.folder.join(JOURNAL);
        let draft = path.with_extension("json.tmp");
        let mut file = fs::File::create(&draft)?;
        file.write_all(&serde_json::to_vec(journal)?)?;
        file.sync_all()?;
        drop(file);
        fs::rename(draft, path)
    }
}

/// The network of this machine, up until this is closed or dropped.
#[derive(Debug)]
pub struct Hotspot {
    manager: Manager,
    device: String,
    ssid: String,
    password: String,
    address: Option<Ipv4Addr>,
    open: bool,
    /// Tells the other windows of Projekt that the journal is not the one of a crash.
    _held: Held,
}

impl Hotspot {
    pub fn ssid(&self) -> &str {
        &self.ssid
    }

    pub fn password(&self) -> &str {
        &self.password
    }

    pub fn device(&self) -> &str {
        &self.device
    }

    /// Address of this machine on its network: the one of the page.
    pub fn address(&self) -> Option<Ipv4Addr> {
        self.address
    }

    /// Text of the QR code that makes the phone join the network.
    pub fn qr_text(&self) -> String {
        super::qr::wifi_text(&self.ssid, &self.password)
    }

    /// Removes the network and brings the previous connection back.
    pub fn close(mut self) -> Result<Restored, String> {
        self.open = false;
        self.manager.undo().map(|r| r.unwrap_or(Restored::Complete))
    }
}

impl Drop for Hotspot {
    fn drop(&mut self) {
        if self.open
            && let Err(e) = self.manager.undo()
        {
            log::warn!("{e}");
        }
    }
}

/// Opens the settings page where Windows creates its own network.
pub fn open_system_settings() -> Result<(), String> {
    Command::new("explorer.exe")
        .arg("ms-settings:network-mobilehotspot")
        .spawn()
        .map(drop)
        .map_err(|e| t!("phone_link.hotspot.settings_failed", e = e))
}

/// Fields of a line of `nmcli -t`: separated by `:`, escaped by `\`.
fn fields(line: &str) -> Vec<String> {
    let mut all = vec![String::new()];
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            ':' => all.push(String::new()),
            '\\' => all.last_mut().unwrap().extend(chars.next()),
            c => all.last_mut().unwrap().push(c),
        }
    }
    all
}

/// Value of a `NAME:value` line of `nmcli -t`; `None` if it is missing, empty or `--`.
fn value(text: &str, name: &str) -> Option<String> {
    let line = text.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix(':'))?;
    // Not a list of fields: a colon of the value is not always escaped.
    let mut value = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        value.extend(if c == '\\' { chars.next() } else { Some(c) });
    }
    (!value.is_empty() && value != "--").then_some(value)
}

#[cfg(all(test, unix))]
mod tests;
