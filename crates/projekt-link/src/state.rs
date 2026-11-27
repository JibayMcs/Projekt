//! État Ableton : mis à jour par les messages OSC, lu par instantané.

use projekt_link_core::{Event, osc::Incoming};
use std::time::{Duration, Instant};

pub const SLOTS: usize = 16;
pub const MACROS: usize = 8;
/// Un slot est présent si son dernier `hello` a moins de 5 s.
pub const PRESENCE_TIMEOUT: Duration = Duration::from_secs(5);
/// Nombre maximal de notes suivies par slot (les plus anciennes inactives sont oubliées).
const MAX_TRACKS: usize = 32;

/// Note tenue.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeldNote {
    pub note: u8,
    pub velocity: f32,
    pub channel: u8,
}

/// Dernière attaque d'une note.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Attack {
    pub note: u8,
    pub velocity: f32,
    pub channel: u8,
    pub at: Instant,
}

#[derive(Clone, Copy, Debug)]
struct Track {
    note: u8,
    velocity: f32,
    channel: u8,
    on_at: Instant,
    off_at: Option<Instant>,
}

/// État d'un slot.
#[derive(Clone, Debug)]
pub struct SlotSnapshot {
    tracks: Vec<Track>,
    pub macros: [f32; MACROS],
    pub rms: f32,
    pub peak: f32,
    pub last_hello: Option<Instant>,
    pub kind: String,
}

impl SlotSnapshot {
    fn new() -> Self {
        Self { tracks: Vec::new(), macros: [0.0; MACROS], rms: 0.0, peak: 0.0, last_hello: None, kind: String::new() }
    }

    /// Notes actuellement tenues.
    pub fn held(&self) -> Vec<HeldNote> {
        self.tracks
            .iter()
            .filter(|t| t.off_at.is_none())
            .map(|t| HeldNote { note: t.note, velocity: t.velocity, channel: t.channel })
            .collect()
    }

    /// Dernières attaques horodatées (une par note, la plus récente en dernier).
    pub fn attacks(&self) -> Vec<Attack> {
        let mut v: Vec<Attack> = self
            .tracks
            .iter()
            .map(|t| Attack { note: t.note, velocity: t.velocity, channel: t.channel, at: t.on_at })
            .collect();
        v.sort_by_key(|a| a.at);
        v
    }

    pub fn present(&self, now: Instant) -> bool {
        self.last_hello.is_some_and(|h| now.saturating_duration_since(h) < PRESENCE_TIMEOUT)
    }

    fn matching(&self, note: i32) -> impl Iterator<Item = &Track> {
        self.tracks.iter().filter(move |t| note < 0 || t.note as i32 == note)
    }

    fn note_on(&mut self, note: u8, velocity: f32, channel: u8, now: Instant) {
        let t = Track { note, velocity, channel, on_at: now, off_at: None };
        if let Some(i) = self.tracks.iter().position(|x| x.note == note) {
            self.tracks[i] = t;
        } else {
            if self.tracks.len() >= MAX_TRACKS {
                // oublie d'abord une note relâchée, la plus ancienne
                let victim = self
                    .tracks
                    .iter()
                    .enumerate()
                    .filter(|(_, x)| x.off_at.is_some())
                    .min_by_key(|(_, x)| x.off_at)
                    .map(|(i, _)| i)
                    .unwrap_or(0);
                self.tracks.remove(victim);
            }
            self.tracks.push(t);
        }
    }

    fn note_off(&mut self, note: u8, now: Instant) {
        if let Some(t) = self.tracks.iter_mut().find(|x| x.note == note && x.off_at.is_none()) {
            t.off_at = Some(now);
        }
    }
}

/// Transport tel que reçu, avec l'instant de réception.
#[derive(Clone, Copy, Debug)]
pub struct TransportSnapshot {
    pub playing: bool,
    pub bpm: f32,
    pub beats: f64,
    pub num: i32,
    pub den: i32,
    pub received_at: Option<Instant>,
}

impl Default for TransportSnapshot {
    fn default() -> Self {
        Self { playing: false, bpm: 120.0, beats: 0.0, num: 4, den: 4, received_at: None }
    }
}

impl TransportSnapshot {
    /// Position en noires, extrapolée : position + temps écoulé × bpm / 60 (si lecture).
    pub fn beats_at(&self, now: Instant) -> f64 {
        match (self.playing, self.received_at) {
            (true, Some(r)) => self.beats + now.saturating_duration_since(r).as_secs_f64() * self.bpm as f64 / 60.0,
            _ => self.beats,
        }
    }

    /// Longueur d'une mesure en noires.
    pub fn bar_len(&self) -> f64 {
        if self.num > 0 && self.den > 0 { self.num as f64 * 4.0 / self.den as f64 } else { 4.0 }
    }
}

/// État complet. Les méthodes `*_at` prennent l'instant courant (tests déterministes).
#[derive(Clone, Debug)]
pub struct LinkState {
    pub slots: Vec<SlotSnapshot>,
    pub transport: TransportSnapshot,
}

impl Default for LinkState {
    fn default() -> Self {
        Self { slots: (0..SLOTS).map(|_| SlotSnapshot::new()).collect(), transport: TransportSnapshot::default() }
    }
}

impl LinkState {
    fn slot_mut(&mut self, slot: u8) -> &mut SlotSnapshot {
        &mut self.slots[(slot as usize - 1).min(SLOTS - 1)]
    }

    /// Applique un message décodé. Les commandes de contrôle ne touchent pas l'état (file à part).
    pub fn apply(&mut self, msg: &Incoming, now: Instant) {
        match msg {
            Incoming::Hello { slot, kind, .. } => {
                let s = self.slot_mut(*slot);
                s.last_hello = Some(now);
                s.kind = kind.clone();
            }
            Incoming::Event(Event::Note { slot, note, velocity, channel }) => {
                let s = self.slot_mut(*slot);
                if *velocity <= 0.0 {
                    s.note_off(*note, now);
                } else {
                    s.note_on(*note, *velocity, *channel, now);
                }
            }
            Incoming::Event(Event::Macro { slot, index, value }) => {
                self.slot_mut(*slot).macros[(*index as usize - 1).min(MACROS - 1)] = *value;
            }
            Incoming::Event(Event::Level { slot, rms, peak }) => {
                let s = self.slot_mut(*slot);
                s.rms = *rms;
                s.peak = *peak;
            }
            Incoming::Event(Event::Transport { playing, bpm, beats, num, den }) => {
                self.transport = TransportSnapshot {
                    playing: *playing,
                    bpm: *bpm,
                    beats: *beats as f64,
                    num: *num,
                    den: *den,
                    received_at: Some(now),
                };
            }
            Incoming::Event(Event::Control(_)) | Incoming::Ignored => {}
        }
    }
}

/// Instantané lisible sans verrou : copie de l'état à l'instant `at`, avec les fonctions d'enveloppe.
#[derive(Clone, Debug)]
pub struct LinkSnapshot {
    pub state: LinkState,
    pub at: Instant,
}

fn frac(x: f64) -> f64 {
    x - x.floor()
}

impl LinkSnapshot {
    pub fn slot(&self, slot: u8) -> Option<&SlotSnapshot> {
        (1..=SLOTS as u8).contains(&slot).then(|| &self.state.slots[slot as usize - 1])
    }

    pub fn present(&self, slot: u8) -> bool {
        self.slot(slot).is_some_and(|s| s.present(self.at))
    }

    /// Macro `index` (1-8) du slot, 0 si hors bornes.
    pub fn macro_value(&self, slot: u8, index: u8) -> f32 {
        let i = index as usize;
        self.slot(slot).filter(|_| (1..=MACROS).contains(&i)).map_or(0.0, |s| s.macros[i - 1])
    }

    pub fn level_rms(&self, slot: u8) -> f32 {
        self.slot(slot).map_or(0.0, |s| s.rms)
    }

    pub fn level_peak(&self, slot: u8) -> f32 {
        self.slot(slot).map_or(0.0, |s| s.peak)
    }

    pub fn transport(&self) -> &TransportSnapshot {
        &self.state.transport
    }

    /// Position du transport en noires, extrapolée.
    pub fn position(&self) -> f64 {
        self.state.transport.beats_at(self.at)
    }

    /// Phase dans la noire, 0 à 1.
    pub fn beat(&self) -> f32 {
        frac(self.position()) as f32
    }

    /// Phase dans la mesure, 0 à 1.
    pub fn bar(&self) -> f32 {
        frac(self.position() / self.state.transport.bar_len()) as f32
    }

    /// 1 à chaque temps puis décroissance linéaire en `release` secondes.
    pub fn pulse(&self, release: f32) -> f32 {
        let bpm = self.state.transport.bpm.max(1.0) as f64;
        let since = frac(self.position()) * 60.0 / bpm;
        decay(since, release)
    }

    /// Enveloppe de note (`note` -1 = toutes) : monte en `attack` s, tient, redescend en `release` s,
    /// multipliée par la vélocité. Maximum sur les notes concernées.
    pub fn note(&self, slot: u8, note: i32, attack: f32, release: f32) -> f32 {
        let Some(s) = self.slot(slot) else { return 0.0 };
        let ramp = |dt: f64| if attack <= 0.0 { 1.0 } else { (dt / attack as f64).clamp(0.0, 1.0) as f32 };
        s.matching(note)
            .map(|t| {
                let v = t.velocity;
                match t.off_at {
                    None => ramp(secs(self.at, t.on_at)) * v,
                    Some(off) => {
                        let peak = ramp(secs(off, t.on_at)) * v;
                        peak * decay(secs(self.at, off), release)
                    }
                }
            })
            .fold(0.0, f32::max)
    }

    /// 1 (× vélocité) à chaque note on, puis décroissance en `release` s, même si la note est tenue.
    pub fn hit(&self, slot: u8, note: i32, release: f32) -> f32 {
        let Some(s) = self.slot(slot) else { return 0.0 };
        s.matching(note).map(|t| t.velocity * decay(secs(self.at, t.on_at), release)).fold(0.0, f32::max)
    }
}

fn secs(later: Instant, earlier: Instant) -> f64 {
    later.saturating_duration_since(earlier).as_secs_f64()
}

fn decay(since: f64, release: f32) -> f32 {
    if release <= 0.0 { 0.0 } else { (1.0 - since / release as f64).clamp(0.0, 1.0) as f32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(state: LinkState, at: Instant) -> LinkSnapshot {
        LinkSnapshot { state, at }
    }
    fn note(slot: u8, n: u8, v: f32) -> Incoming {
        Incoming::Event(Event::Note { slot, note: n, velocity: v, channel: 1 })
    }
    fn transport(playing: bool, bpm: f32, beats: f32, num: i32, den: i32) -> Incoming {
        Incoming::Event(Event::Transport { playing, bpm, beats, num, den })
    }
    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn extrapolation_du_transport() {
        let t0 = Instant::now();
        let mut st = LinkState::default();
        st.apply(&transport(true, 120.0, 10.0, 4, 4), t0);
        let s = snap(st.clone(), t0 + Duration::from_millis(500));
        assert!((s.position() - 11.0).abs() < 1e-9);
        // à l'arrêt : pas d'extrapolation
        st.apply(&transport(false, 120.0, 10.0, 4, 4), t0);
        assert_eq!(snap(st, t0 + Duration::from_secs(3)).position(), 10.0);
    }

    #[test]
    fn beat_bar_pulse() {
        let t0 = Instant::now();
        let mut st = LinkState::default();
        st.apply(&transport(true, 120.0, 5.5, 3, 4), t0);
        let s = snap(st.clone(), t0);
        assert!(near(s.beat(), 0.5));
        assert!(near(s.bar(), 5.5 / 3.0 - 1.0)); // mesure de 3 noires
        // 120 bpm : une noire = 0,5 s ; à mi-noire, 0,25 s écoulée, release 0,5 => 0,5
        assert!(near(s.pulse(0.5), 0.5));
        st.apply(&transport(true, 120.0, 6.0, 6, 8), t0);
        assert!(near(snap(st.clone(), t0).bar(), 0.0)); // 6/8 = 3 noires, 6.0 = 2 mesures
        assert!(near(snap(st, t0).pulse(0.5), 1.0));
    }

    #[test]
    fn enveloppe_note() {
        let t0 = Instant::now();
        let mut st = LinkState::default();
        st.apply(&note(2, 60, 0.5), t0);
        let at = |ms| snap(st.clone(), t0 + Duration::from_millis(ms));
        assert!(near(at(0).note(2, 60, 1.0, 1.0), 0.0));
        assert!(near(at(500).note(2, 60, 1.0, 1.0), 0.25));
        assert!(near(at(2000).note(2, 60, 1.0, 1.0), 0.5));
        assert!(near(at(2000).note(2, -1, 1.0, 1.0), 0.5));
        assert!(near(at(2000).note(2, 61, 1.0, 1.0), 0.0));
        assert!(near(at(2000).note(3, 60, 1.0, 1.0), 0.0));
        // relâchement après 2 s : redescend en 1 s
        st.apply(&note(2, 60, 0.0), t0 + Duration::from_secs(2));
        let at = |ms| snap(st.clone(), t0 + Duration::from_millis(ms));
        assert!(near(at(2500).note(2, 60, 1.0, 1.0), 0.25));
        assert!(near(at(3500).note(2, 60, 1.0, 1.0), 0.0));
        assert!(at(2500).slot(2).unwrap().held().is_empty());
    }

    #[test]
    fn enveloppe_hit() {
        let t0 = Instant::now();
        let mut st = LinkState::default();
        st.apply(&note(1, 36, 1.0), t0);
        let at = |ms| snap(st.clone(), t0 + Duration::from_millis(ms));
        assert!(near(at(0).hit(1, 36, 0.4), 1.0));
        assert!(near(at(200).hit(1, -1, 0.4), 0.5));
        assert!(near(at(400).hit(1, 36, 0.4), 0.0)); // même tenue
        assert_eq!(at(0).slot(1).unwrap().held().len(), 1);
        assert_eq!(at(0).slot(1).unwrap().attacks()[0].note, 36);
    }

    #[test]
    fn macros_niveau_presence() {
        let t0 = Instant::now();
        let mut st = LinkState::default();
        st.apply(&Incoming::Event(Event::Macro { slot: 3, index: 8, value: 0.75 }), t0);
        st.apply(&Incoming::Event(Event::Level { slot: 3, rms: 0.2, peak: 0.9 }), t0);
        st.apply(&Incoming::Hello { slot: 3, kind: "fx".into(), version: "0.1".into() }, t0);
        let s = snap(st, t0 + Duration::from_secs(4));
        assert_eq!(s.macro_value(3, 8), 0.75);
        assert_eq!(s.macro_value(3, 9), 0.0);
        assert_eq!((s.level_rms(3), s.level_peak(3)), (0.2, 0.9));
        assert!(s.present(3));
        assert_eq!(s.slot(3).unwrap().kind, "fx");
        assert!(!s.present(4));
        let s = LinkSnapshot { at: t0 + Duration::from_secs(6), ..s };
        assert!(!s.present(3));
    }
}
