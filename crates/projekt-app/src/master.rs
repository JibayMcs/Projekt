//! Projekt Link Master commands and the interface's Ableton state, without a window.
//!
//! [`Remote::process`] turns a received command into a setting (fade to black) or an
//! [`Effect`] that the application runs (fullscreen, loading a scene). The logic can thus
//! be tested on a fake state, without GPU or window.

use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

use projekt_graph::{Ableton, Graph};
use projekt_link::{Control, LinkSnapshot, SLOTS, StatusInfo};

/// Message returned to the Master for `capture`, `export` and `export_cancel` (step 6 of the plan).
pub const MESSAGE_CAPTURE: &str = "capture et export : étape 6, pas encore disponibles";

/// Effect requested from the application by a command.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Opens (`true`) the outputs fullscreen, or closes them (`false`).
    Fullscreen(bool),
    /// Loads scene `number` (1 to 16) from file `path`, in the background.
    Scene { number: u8, path: PathBuf },
}

/// Session settings and the Master's last readable state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Remote {
    /// Fade to black of the output windows: 0 normal image, 1 full black. Session setting,
    /// not saved in the project.
    pub black: f32,
    /// Number of the loaded scene (1 to 16), `None` if none.
    pub scene: Option<u8>,
    /// Name of the loaded scene (its file name without extension), empty if none.
    pub scene_name: String,
    /// Last message, returned in the Master's status and shown in the status bar.
    pub message: String,
}

impl Remote {
    /// Handles a Master command.
    ///
    /// `table`: the project's Ableton settings (scene table). `folder`: the project folder,
    /// `None` if it is not saved. `modified`: the project has unsaved changes
    /// (a scene change would replace them, so it is refused).
    pub fn process(&mut self, c: Control, table: &Ableton, folder: Option<&Path>, modified: bool) -> Option<Effect> {
        match c {
            Control::Black(v) => {
                if v.is_finite() {
                    self.black = v.clamp(0.0, 1.0);
                }
                None
            }
            Control::Fullscreen(on) => Some(Effect::Fullscreen(on)),
            Control::Scene(n) => self.scene_requested(n, table, folder, modified),
            Control::Capture(_) | Control::Export { .. } | Control::ExportCancel => {
                self.message = MESSAGE_CAPTURE.into();
                None
            }
        }
    }

    fn scene_requested(&mut self, n: i32, table: &Ableton, folder: Option<&Path>, modified: bool) -> Option<Effect> {
        // 0: change nothing.
        if n == 0 {
            return None;
        }
        let number = match u8::try_from(n) {
            Ok(k) if (1..=Ableton::SCENES_MAX as u8).contains(&k) => k,
            _ => {
                self.message = format!("scène {n} hors de 1 à {}", Ableton::SCENES_MAX);
                return None;
            }
        };
        let Some(relative) = table.scene(number) else {
            self.message = format!("scène {number} : aucun fichier dans la table des scènes");
            return None;
        };
        if !path_relative_valid(relative) {
            self.message = format!(
                "scène {number} refusée : « {relative} » doit être relatif au dossier du projet (sans « .. », ni chemin absolu)"
            );
            return None;
        }
        let Some(folder) = folder else {
            self.message = format!("scène {number} : enregistrer le projet avant de charger une scène");
            return None;
        };
        if modified {
            self.message = format!("scène {number} refusée : projet modifié, enregistrer d'abord");
            return None;
        }
        self.message = format!("chargement de la scène {number}...");
        Some(Effect::Scene { number, path: folder.join(relative) })
    }

    /// Records the loaded scene (after a successful read).
    pub fn load(&mut self, number: u8, name: &str) {
        self.scene = Some(number);
        self.scene_name = name.to_string();
        self.message = format!("scène {number} : {name}");
    }

    /// Error or status message to display and to return to the Master.
    pub fn report(&mut self, text: impl Into<String>) {
        self.message = text.into();
    }

    /// State returned to Projekt Link Master in `/projekt/status`. Capture stays disarmed and
    /// export without progress until step 6 is done.
    pub fn status(&self) -> StatusInfo {
        StatusInfo { scene: self.scene_name.clone(), capture: 0, export_progress: -1.0, message: self.message.clone() }
    }
}

/// True if `relative` stays within the project folder: no absolute path, no root, no drive
/// letter, no « .. » component. Only names and « . » are allowed.
pub fn path_relative_valid(relative: &str) -> bool {
    let path = Path::new(relative);
    !path.is_absolute()
        && !path.has_root()
        && path.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

/// Reads and decodes a scene in the background: rendering does not wait for the disk.
pub fn read_scene(path: PathBuf) -> Receiver<Result<Graph, String>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let result = std::fs::read_to_string(&path)
            .map_err(|e| format!("lecture de {} : {e}", path.display()))
            .and_then(|text| Graph::from_json(&text).map_err(|e| format!("{} : {e}", path.display())));
        let _ = tx.send(result);
    });
    rx
}

/// Status bar message when Projekt Link reception fails to start (port in use...).
pub fn message_error_binding(port: u16, error: &io::Error) -> String {
    if error.kind() == io::ErrorKind::AddrInUse {
        return format!(
            "une autre instance de Projekt utilise déjà le port Projekt Link {port} (port occupé) ; réception Ableton désactivée. Fermez l'autre instance ou changez PROJEKT_LINK_PORT."
        );
    }
    format!("Projekt Link : impossible d'écouter sur le port {port} ({error}) ; réception Ableton désactivée. Libérez le port ou changez PROJEKT_LINK_PORT.")
}

/// Present slot, as seen by the status indicator.
#[derive(Clone, Debug, PartialEq)]
pub struct ActiveSlot {
    pub slot: u8,
    /// Name given in the project, or « slot n ».
    pub name: String,
    /// Kind announced by the plugin (`notes`, `fx`).
    pub kind: String,
    /// Notes currently held on this slot.
    pub held_notes: usize,
}

/// What the Ableton status indicator shows, derived from a snapshot.
#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    /// A slot responds or the transport has been received.
    pub connected: bool,
    /// Tempo, if received.
    pub bpm: Option<f32>,
    /// Transport position in quarter notes, extrapolated.
    pub position: Option<f64>,
    pub playback: bool,
    pub slots: Vec<ActiveSlot>,
}

/// Summarizes an Ableton snapshot for the interface, with the project's slot names.
pub fn summarize(snap: &LinkSnapshot, table: &Ableton) -> Summary {
    let slots: Vec<ActiveSlot> = (1..=SLOTS as u8)
        .filter(|&s| snap.present(s))
        .map(|s| {
            let kind = snap.slot(s).map(|x| x.kind.clone()).unwrap_or_default();
            ActiveSlot {
                slot: s,
                name: table.slot_name(s).map_or_else(|| format!("slot {s}"), str::to_string),
                kind,
                held_notes: snap.slot(s).map_or(0, |x| x.held().len()),
            }
        })
        .collect();
    let t = snap.transport();
    let received = t.received_at.is_some();
    Summary {
        connected: received || !slots.is_empty(),
        bpm: received.then_some(t.bpm),
        position: received.then(|| snap.position()),
        playback: t.playing,
        slots,
    }
}

/// Status bar text for a summary.
pub fn summary_text(r: &Summary) -> String {
    if !r.connected {
        return "Ableton : en attente de Projekt Link".into();
    }
    let mut s = String::from("Ableton");
    if let Some(bpm) = r.bpm {
        let state = if r.playback { "lecture" } else { "arrêt" };
        s += &format!(" : {bpm:.1} bpm, {state}");
        if let Some(pos) = r.position {
            s += &format!(", position {pos:.2}");
        }
    }
    for a in &r.slots {
        s += &format!(" | {} {} ({}, {} tenues)", a.slot, a.name, a.kind, a.held_notes);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use projekt_link::LinkHandle;
    use projekt_link_core::osc::{encode_event, encode_hello};
    use projekt_link_core::Event;
    use std::collections::BTreeMap;
    use std::net::UdpSocket;
    use std::time::Duration;

    fn table() -> Ableton {
        Ableton {
            scenes: vec!["scenes/intro.projekt".into(), String::new(), "scenes/drop.projekt".into()],
            slot_names: BTreeMap::from([(1, "Kick".to_string())]),
        }
    }

    fn folder() -> PathBuf {
        PathBuf::from("/project")
    }

    #[test]
    fn fade_to_black_is_clamped_and_leaves_the_project_alone() {
        let mut p = Remote::default();
        assert_eq!(p.process(Control::Black(0.5), &table(), None, false), None);
        assert_eq!(p.black, 0.5);
        p.process(Control::Black(3.0), &table(), None, false);
        assert_eq!(p.black, 1.0);
        p.process(Control::Black(-1.0), &table(), None, false);
        assert_eq!(p.black, 0.0);
        p.process(Control::Black(f32::NAN), &table(), None, false);
        assert_eq!(p.black, 0.0, "non-finite value ignored");
    }

    #[test]
    fn fullscreen_is_an_effect_for_the_application() {
        let mut p = Remote::default();
        assert_eq!(p.process(Control::Fullscreen(true), &table(), None, false), Some(Effect::Fullscreen(true)));
        assert_eq!(p.process(Control::Fullscreen(false), &table(), None, false), Some(Effect::Fullscreen(false)));
    }

    #[test]
    fn scene_comes_from_the_project_relative_table() {
        let mut p = Remote::default();
        let e = p.process(Control::Scene(3), &table(), Some(&folder()), false);
        assert_eq!(e, Some(Effect::Scene { number: 3, path: folder().join("scenes/drop.projekt") }));
    }

    #[test]
    fn impossible_scenes_are_reported_without_effect() {
        let mut p = Remote::default();
        assert_eq!(p.process(Control::Scene(0), &table(), Some(&folder()), false), None);
        assert!(p.message.is_empty(), "0 changes nothing");
        assert_eq!(p.process(Control::Scene(2), &table(), Some(&folder()), false), None);
        assert!(p.message.contains("aucun fichier"));
        assert_eq!(p.process(Control::Scene(17), &table(), Some(&folder()), false), None);
        assert!(p.message.contains("hors de 1 à 16"));
        assert_eq!(p.process(Control::Scene(3), &table(), None, false), None);
        assert!(p.message.contains("enregistrer le projet"));
        assert_eq!(p.process(Control::Scene(3), &table(), Some(&folder()), true), None);
        assert!(p.message.contains("refusée"));
    }

    #[test]
    fn scene_outside_the_project_folder_is_refused() {
        let mut p = Remote::default();
        for bad in ["/etc/scene.projekt", "../other/scene.projekt", "scenes/../../scene.projekt"] {
            let table = Ableton { scenes: vec![bad.into()], slot_names: Default::default() };
            assert_eq!(p.process(Control::Scene(1), &table, Some(&folder()), false), None, "{bad}");
            assert!(p.message.contains("refusée") && p.message.contains("relatif"), "{}", p.message);
        }
        let ok = Ableton { scenes: vec!["./scenes/intro.projekt".into()], slot_names: Default::default() };
        assert!(p.process(Control::Scene(1), &ok, Some(&folder()), false).is_some());
    }

    #[test]
    fn capture_and_export_answer_step_6() {
        let mut p = Remote::default();
        for c in [Control::Capture(true), Control::Export { width: 1920, height: 1080, fps: 30 }, Control::ExportCancel] {
            assert_eq!(p.process(c, &table(), None, false), None);
            assert_eq!(p.message, MESSAGE_CAPTURE);
        }
    }

    #[test]
    fn status_returns_scene_capture_export_and_message() {
        let mut p = Remote::default();
        assert_eq!(p.status(), StatusInfo { scene: String::new(), capture: 0, export_progress: -1.0, message: String::new() });
        p.load(2, "intro");
        p.process(Control::ExportCancel, &table(), None, false);
        assert_eq!(
            p.status(),
            StatusInfo { scene: "intro".into(), capture: 0, export_progress: -1.0, message: MESSAGE_CAPTURE.into() }
        );
        assert_eq!(p.scene, Some(2));
    }

    #[test]
    fn scene_reads_without_blocking_and_an_error_arrives_in_the_channel() {
        let d = std::env::temp_dir().join(format!("projekt-master-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let ok = d.join("intro.projekt");
        std::fs::write(&ok, Graph::new().to_json()).unwrap();
        let g = read_scene(ok).recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
        assert_eq!(g, Graph::new());
        let bad = d.join("missing.projekt");
        let e = read_scene(bad).recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(e.unwrap_err().contains("lecture de"));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn busy_port_gives_a_clear_message() {
        let occupied = UdpSocket::bind("127.0.0.1:0").unwrap();
        let addr = occupied.local_addr().unwrap();
        let error = LinkHandle::start_on(addr).err().expect("busy port");
        let m = message_error_binding(addr.port(), &error);
        assert!(m.contains(&addr.port().to_string()));
        assert!(m.contains("réception Ableton désactivée"));
    }

    #[test]
    fn indicator_shows_tempo_slots_and_notes() {
        let h = LinkHandle::start_on("127.0.0.1:0".parse().unwrap()).unwrap();
        let dest = h.local_addr().unwrap();
        let tx = UdpSocket::bind("127.0.0.1:0").unwrap();
        let mut b = Vec::new();
        encode_hello(&mut b, 1, "notes", "0.1");
        tx.send_to(&b, dest).unwrap();
        encode_event(&mut b, &Event::Transport { playing: true, bpm: 120.0, beats: 4.0, num: 4, den: 4 });
        tx.send_to(&b, dest).unwrap();
        encode_event(&mut b, &Event::Note { slot: 1, note: 36, velocity: 0.8, channel: 1 });
        tx.send_to(&b, dest).unwrap();
        let expected = |h: &LinkHandle| {
            let r = summarize(&h.snapshot(), &table());
            r.bpm == Some(120.0) && r.slots.first().is_some_and(|s| s.held_notes == 1)
        };
        let mut r = None;
        for _ in 0..200 {
            if expected(&h) {
                r = Some(summarize(&h.snapshot(), &table()));
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let r = r.expect("the Ableton state arrives over UDP");
        assert!(r.connected && r.playback);
        assert_eq!(r.slots[0].name, "Kick");
        assert_eq!(r.slots[0].kind, "notes");
        let text = summary_text(&r);
        assert!(text.contains("120.0 bpm, lecture"), "{text}");
        assert!(text.contains("1 Kick (notes, 1 tenues)"), "{text}");

        // A released note: the node is no longer held, the indicator follows.
        encode_event(&mut b, &Event::Note { slot: 1, note: 36, velocity: 0.0, channel: 1 });
        tx.send_to(&b, dest).unwrap();
        let mut empty = false;
        for _ in 0..200 {
            if summarize(&h.snapshot(), &table()).slots[0].held_notes == 0 {
                empty = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(empty);
    }

    #[test]
    fn without_slot_or_transport_the_indicator_waits() {
        let h = LinkHandle::start_on("127.0.0.1:0".parse().unwrap()).unwrap();
        let r = summarize(&h.snapshot(), &table());
        assert!(!r.connected);
        assert_eq!(summary_text(&r), "Ableton : en attente de Projekt Link");
    }
}
