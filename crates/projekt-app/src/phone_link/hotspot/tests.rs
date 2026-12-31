//! With a fake `nmcli` only: a script that writes down its arguments and plays a small
//! NetworkManager kept in files. The network of the machine is never touched.

use super::super::storage::test_folder;
use super::*;

const FAKE: &str = r#"#!/bin/sh
d="$(dirname "$0")"
printf '%s\n' "$*" >> "$d/calls"
[ -e "$d/stopped" ] && { echo "Error: NetworkManager is not running." >&2; exit 8; }
case "$*" in
  "-t -f WIFI radio") cat "$d/radio" ;;
  "-t -f DEVICE,TYPE,STATE device status") cat "$d/devices" ;;
  "-t -f GENERAL.CONNECTION,GENERAL.CON-UUID,WIFI-PROPERTIES.AP device show wlan0")
    echo "GENERAL.CONNECTION:$(cat "$d/name")"; echo "GENERAL.CON-UUID:$(cat "$d/active")"; echo "WIFI-PROPERTIES.AP:$(cat "$d/ap")" ;;
  "-t -f GENERAL.CONNECTION,GENERAL.CON-UUID,WIFI-PROPERTIES.AP device show wlan1")
    printf 'GENERAL.CONNECTION:\nGENERAL.CON-UUID:\nWIFI-PROPERTIES.AP:yes\n' ;;
  "-t -f GENERAL.CON-UUID device show"*) echo "GENERAL.CON-UUID:$(cat "$d/active")" ;;
  "-t -f IP4.ADDRESS device show"*) echo "IP4.ADDRESS[1]:10.42.0.1/24" ;;
  "connection add"*)
    [ -e "$d/journal-seen" ] || cp "$d/config/phone-hotspot.json" "$d/journal-seen"
    : > "$d/profile" ;;
  *"connection up id"*)
    [ -e "$d/refuse-up" ] && { echo "Error: no access point" >&2; exit 4; }
    echo ours > "$d/active" ;;
  "connection delete id"*)
    [ -e "$d/refuse-delete" ] && { echo "Error: not allowed" >&2; exit 7; }
    [ -e "$d/profile" ] || { echo "Error: unknown connection" >&2; exit 10; }
    rm "$d/profile"
    if [ -e "$d/auto" ]; then cat "$d/auto" > "$d/active"; else : > "$d/active"; fi ;;
  *"connection up uuid"*)
    [ -e "$d/lost" ] && { echo "Error: not found" >&2; exit 4; }
    echo home-uuid > "$d/active" ;;
  *) echo "unexpected: $*" >&2; exit 2 ;;
esac
"#;

struct Fake {
    folder: PathBuf,
    manager: Manager,
}

impl Fake {
    /// One card, connected to "Home: 5G".
    fn new(name: &str) -> Self {
        use std::os::unix::fs::PermissionsExt;
        let folder = test_folder(name);
        let program = folder.join("nmcli");
        fs::write(&program, FAKE).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        let fake = Self { manager: Manager { program, folder: folder.join("config") }, folder };
        fake.set("radio", "enabled\n");
        fake.set("devices", "wlan0:wifi:connected\nlo:loopback:unmanaged\n74\\:60\\:FA:bt:disconnected\n");
        fake.set("name", "Home\\: 5G");
        fake.set("active", "home-uuid");
        fake.set("ap", "yes");
        // A program just written may still be open for writing in a child of another test.
        while fake.manager.run(&["-t", "-f", "WIFI", "radio"]).is_err_and(|e| e.code.is_none()) {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        fake.set("calls", "");
        fake
    }

    fn set(&self, file: &str, text: &str) {
        fs::write(self.folder.join(file), text).unwrap();
    }

    fn get(&self, file: &str) -> String {
        fs::read_to_string(self.folder.join(file)).unwrap_or_default()
    }

    fn offer(&self) -> Offer {
        match self.manager.check() {
            Availability::Ready(offer) => offer,
            other => panic!("{other:?}"),
        }
    }

    fn start(&self) -> Result<Hotspot, String> {
        self.manager.start(self.offer(), UserConsent::from_click())
    }

    fn journal(&self) -> bool {
        self.folder.join("config").join(JOURNAL).exists()
    }

    /// No command that changes something was run.
    fn untouched(&self) -> bool {
        !self.get("calls").lines().any(|l| l.contains("connection "))
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

#[test]
fn checking_changes_nothing_and_warns_about_the_current_network() {
    let fake = Fake::new("hotspot-check");
    let offer = fake.offer();
    assert_eq!(offer.device, "wlan0");
    assert!(offer.warning().contains("Home: 5G"));
    assert!(fake.untouched() && !fake.journal());
    // A free card is preferred: nothing is cut.
    fake.set("devices", "wlan0:wifi:connected\nwlan1:wifi:disconnected\n");
    let offer = fake.offer();
    assert_eq!((offer.device.as_str(), &offer.current), ("wlan1", &None));
}

#[test]
fn a_machine_that_cannot_create_a_network_says_why() {
    let fake = Fake::new("hotspot-unable");
    fake.set("ap", "no");
    assert_eq!(fake.manager.check(), Availability::NoCard);
    fake.set("radio", "disabled\n");
    assert_eq!(fake.manager.check(), Availability::WifiOff);
    fake.set("devices", "enp1s0:ethernet:connected\n");
    assert_eq!(fake.manager.check(), Availability::NoCard);
    fake.set("stopped", "");
    assert_eq!(fake.manager.check(), Availability::NoManager);
    let missing = Manager { program: fake.folder.join("absent"), folder: fake.folder.clone() };
    assert_eq!(missing.check(), Availability::NoManager);
    assert!(fake.untouched());
}

#[test]
fn the_network_is_created_then_everything_is_restored() {
    let fake = Fake::new("hotspot-cycle");
    let hotspot = fake.start().unwrap();
    assert_eq!(hotspot.address(), Some(Ipv4Addr::new(10, 42, 0, 1)));
    assert_eq!(hotspot.password().len(), 16);
    assert_eq!(hotspot.qr_text(), format!("WIFI:T:WPA;S:{};P:{};;", hotspot.ssid(), hotspot.password()));
    // The journal was complete before the first change, without the password.
    let journal: Journal = serde_json::from_str(&fake.get("journal-seen")).unwrap();
    assert_eq!((journal.device.as_str(), journal.previous.as_deref()), ("wlan0", Some("home-uuid")));
    assert!(!fake.get("journal-seen").contains(hotspot.password()));
    let calls = fake.get("calls");
    assert!(calls.contains("connection add save no type wifi ifname wlan0") && calls.contains("autoconnect no"));

    // Another window neither takes it over nor undoes it.
    assert_eq!(fake.manager.recover(), Ok(None));
    assert!(fake.start().is_err());
    assert_eq!(fake.get("active").trim(), "ours");

    assert_eq!(hotspot.close(), Ok(Restored::Complete));
    assert_eq!(fake.get("active").trim(), "home-uuid");
    assert!(!fake.journal() && !fake.folder.join("profile").exists());
    let calls = fake.get("calls");
    let deleted: Vec<_> = calls.lines().filter(|l| l.contains("delete")).collect();
    assert_eq!(deleted, [format!("connection delete id {}", journal.profile)]);
}

#[test]
fn two_networks_never_share_their_password() {
    let fake = Fake::new("hotspot-random");
    let first = fake.start().unwrap();
    let password = first.password().to_string();
    drop(first);
    // Dropped without being closed: restored all the same.
    assert_eq!(fake.get("active").trim(), "home-uuid");
    assert!(!fake.journal());
    assert_ne!(fake.start().unwrap().password(), password);
}

#[test]
fn a_failed_creation_puts_everything_back() {
    let fake = Fake::new("hotspot-failed");
    fake.set("refuse-up", "");
    // The card lost its network when ours was tried.
    let error = fake.start().unwrap_err();
    assert!(error.contains("no access point"), "{error}");
    assert_eq!(fake.get("active").trim(), "home-uuid");
    assert!(!fake.journal() && !fake.folder.join("profile").exists());
}

/// What a crash leaves: the network, the journal, and no lock.
fn crash(fake: &Fake) {
    let hotspot = fake.start().unwrap();
    let journal = fs::read(fake.folder.join("config").join(JOURNAL)).unwrap();
    fake.set("lost", "");
    drop(hotspot);
    fs::remove_file(fake.folder.join("lost")).unwrap();
    fs::write(fake.folder.join("config").join(JOURNAL), journal).unwrap();
    fake.set("profile", "");
    fake.set("active", "ours");
    fake.set("calls", "");
}

#[test]
fn the_next_start_repairs_a_crash() {
    let fake = Fake::new("hotspot-crash");
    assert_eq!(fake.manager.recover(), Ok(None));
    assert_eq!(fake.get("calls"), "", "nothing is run when there is nothing to repair");
    crash(&fake);
    assert_eq!(fake.manager.recover(), Ok(Some(Restored::Complete)));
    assert_eq!(fake.get("active").trim(), "home-uuid");
    assert!(!fake.journal() && !fake.folder.join("profile").exists());
    assert_eq!(fake.manager.recover(), Ok(None));
}

#[test]
fn a_repair_that_fails_is_tried_again() {
    let fake = Fake::new("hotspot-retry");
    crash(&fake);
    for obstacle in ["refuse-delete", "stopped"] {
        fake.set(obstacle, "");
        assert!(fake.manager.recover().is_err());
        assert!(fake.journal());
        fs::remove_file(fake.folder.join(obstacle)).unwrap();
    }
    // The previous network is out of reach: ours is removed, and the user is told.
    fake.set("lost", "");
    let restored = fake.manager.recover().unwrap().unwrap();
    assert!(restored.warning().is_some());
    assert!(!fake.journal());
}

#[test]
fn a_network_chosen_since_is_kept() {
    // After a reboot, our profile no longer exists.
    let fake = Fake::new("hotspot-reboot");
    crash(&fake);
    fs::remove_file(fake.folder.join("profile")).unwrap();
    fake.set("active", "other-uuid");
    assert_eq!(fake.manager.recover(), Ok(Some(Restored::Complete)));
    assert!(!fake.get("calls").contains("connection up") && !fake.journal());
    // NetworkManager reconnects on its own as soon as ours is removed.
    crash(&fake);
    fake.set("auto", "other-uuid");
    assert_eq!(fake.manager.recover(), Ok(Some(Restored::Complete)));
    assert!(!fake.get("calls").contains("connection up"));
}

#[test]
fn an_unreadable_journal_is_dropped() {
    let fake = Fake::new("hotspot-journal");
    fs::create_dir_all(fake.folder.join("config")).unwrap();
    fs::write(fake.folder.join("config").join(JOURNAL), "{").unwrap();
    assert_eq!(fake.manager.recover(), Ok(Some(Restored::Complete)));
    assert!(fake.untouched() && !fake.journal());
}

#[test]
fn nothing_is_changed_if_the_journal_cannot_be_written() {
    let fake = Fake::new("hotspot-no-journal");
    let offer = fake.offer();
    fake.set("config", "a file where the folder should be");
    assert!(fake.manager.start(offer, UserConsent::from_click()).is_err());
    assert!(fake.untouched());
}

#[test]
fn the_output_of_nmcli_is_unescaped() {
    assert_eq!(fields(r"a\:b:c\\d:"), ["a:b", r"c\d", ""]);
    assert_eq!(value("A.B:x\\:y\nA.C:--\nA.D:", "A.B").as_deref(), Some("x:y"));
    assert_eq!(value("A.C:--\nA.D:", "A.C"), None);
    assert_eq!(value("A.D:", "A.D"), None);
}
