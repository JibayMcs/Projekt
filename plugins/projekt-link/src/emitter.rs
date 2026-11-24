//! Logique cote thread audio : cadences et seuils du contrat, sans allocation, sans verrou, sans reseau.
//! Tout passe par `Producer::push` (file a capacite fixe).

use crate::queue::Producer;
use crate::Event;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

pub const RATE_HZ: f32 = 60.0;
pub const MACRO_THRESHOLD: f32 = 0.001;
pub const MACRO_RESYNC_SECONDS: f32 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TransportSnapshot {
    pub playing: bool,
    pub bpm: f32,
    pub beats: f32,
    pub num: i32,
    pub den: i32,
}

impl Default for TransportSnapshot {
    fn default() -> Self {
        Self { playing: false, bpm: 120.0, beats: 0.0, num: 4, den: 4 }
    }
}

/// Etat d'un bloc audio.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub samples: usize,
    pub sample_rate: f32,
    pub slot: u8,
    pub macros: [f32; 8],
    pub transport: TransportSnapshot,
}

pub struct Emitter {
    producer: Producer<Event>,
    shared_slot: Arc<AtomicU8>,
    fx: bool,
    last_macro: [f32; 8],
    macro_timer: f32, // secondes depuis la derniere resynchro
    resync_done_once: bool,
    transport_timer: f32,
    last_playing: Option<bool>,
    level_timer: f32,
    sum_sq: f64,
    count: u64,
    peak: f32,
}

impl Emitter {
    pub fn new(producer: Producer<Event>, shared_slot: Arc<AtomicU8>, fx: bool) -> Self {
        Self {
            producer,
            shared_slot,
            fx,
            last_macro: [f32::NAN; 8],
            macro_timer: 0.0,
            resync_done_once: false,
            transport_timer: 0.0,
            last_playing: None,
            level_timer: 0.0,
            sum_sq: 0.0,
            count: 0,
            peak: 0.0,
        }
    }

    /// Note on (vitesse > 0) ou off (vitesse 0).
    pub fn note(&mut self, slot: u8, note: u8, velocity: f32, channel: u8) {
        let _ = self.producer.push(Event::Note { slot, note, velocity, channel });
    }

    /// Accumule un echantillon stereo (apres le traitement) pour le calcul RMS/crete.
    #[inline]
    pub fn accumulate(&mut self, l: f32, r: f32) {
        self.sum_sq += (l as f64) * (l as f64) + (r as f64) * (r as f64);
        self.count += 2;
        let m = l.abs().max(r.abs());
        if m > self.peak {
            self.peak = m;
        }
    }

    /// A appeler une fois par bloc, apres les notes et l'accumulation du niveau.
    pub fn process(&mut self, f: &Frame) {
        let dt = f.samples as f32 / f.sample_rate.max(1.0);
        let slot = f.slot;
        self.shared_slot.store(slot, Ordering::Relaxed);

        // Macros : a chaque changement (seuil), et resynchro toutes les 500 ms.
        self.macro_timer += dt;
        let resync = !self.resync_done_once || self.macro_timer >= MACRO_RESYNC_SECONDS;
        if resync {
            self.macro_timer = 0.0;
            self.resync_done_once = true;
        }
        for i in 0..8 {
            let v = f.macros[i].clamp(0.0, 1.0);
            let changed = self.last_macro[i].is_nan() || (v - self.last_macro[i]).abs() >= MACRO_THRESHOLD;
            if changed || resync {
                self.last_macro[i] = v;
                let _ = self.producer.push(Event::Macro { slot, index: i as u8 + 1, value: v });
            }
        }

        // Transport : ~60 Hz et a chaque start/stop.
        self.transport_timer += dt;
        let t = f.transport;
        let edge = self.last_playing != Some(t.playing);
        if edge || self.transport_timer >= 1.0 / RATE_HZ {
            self.transport_timer = if edge { 0.0 } else { (self.transport_timer - 1.0 / RATE_HZ).min(1.0 / RATE_HZ) };
            self.last_playing = Some(t.playing);
            let _ = self.producer.push(Event::Transport {
                playing: t.playing,
                bpm: t.bpm,
                beats: t.beats,
                num: t.num,
                den: t.den,
            });
        }

        // Niveau (fx seulement) : ~60 Hz.
        if self.fx {
            self.level_timer += dt;
            if self.level_timer >= 1.0 / RATE_HZ {
                self.level_timer = (self.level_timer - 1.0 / RATE_HZ).min(1.0 / RATE_HZ);
                let rms = if self.count > 0 { (self.sum_sq / self.count as f64).sqrt() as f32 } else { 0.0 };
                let _ = self.producer.push(Event::Level { slot, rms: rms.min(1.0), peak: self.peak.min(1.0) });
                self.sum_sq = 0.0;
                self.count = 0;
                self.peak = 0.0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::queue::{channel, Consumer};

    fn setup(fx: bool) -> (Emitter, Consumer<Event>) {
        let (p, c) = channel(1024);
        (Emitter::new(p, Arc::new(AtomicU8::new(1)), fx), c)
    }
    fn frame(samples: usize, macros: [f32; 8], playing: bool) -> Frame {
        Frame {
            samples,
            sample_rate: 48000.0,
            slot: 2,
            macros,
            transport: TransportSnapshot { playing, ..Default::default() },
        }
    }
    fn drain(c: &mut Consumer<Event>) -> Vec<Event> {
        std::iter::from_fn(|| c.pop()).collect()
    }
    fn macros_of(evs: &[Event]) -> Vec<(u8, f32)> {
        evs.iter()
            .filter_map(|e| if let Event::Macro { index, value, .. } = e { Some((*index, *value)) } else { None })
            .collect()
    }

    #[test]
    fn macros_seuil_et_resynchro() {
        let (mut e, mut c) = setup(false);
        let mut m = [0.0; 8];
        e.process(&frame(480, m, false));
        assert_eq!(macros_of(&drain(&mut c)).len(), 8); // premier envoi
        e.process(&frame(480, m, false));
        assert!(macros_of(&drain(&mut c)).is_empty()); // rien n'a change
        m[2] = 0.0005; // sous le seuil
        e.process(&frame(480, m, false));
        assert!(macros_of(&drain(&mut c)).is_empty());
        m[2] = 0.25; // au-dessus
        e.process(&frame(480, m, false));
        assert_eq!(macros_of(&drain(&mut c)), vec![(3, 0.25)]);
        // resynchro apres 500 ms (50 blocs de 10 ms)
        let mut total = 0;
        for _ in 0..60 {
            e.process(&frame(480, m, false));
            total += macros_of(&drain(&mut c)).len();
        }
        assert_eq!(total, 8);
    }

    #[test]
    fn transport_60hz_et_front() {
        let (mut e, mut c) = setup(false);
        let m = [0.0; 8];
        // 1 s en blocs de 512 echantillons : ~60 messages
        let mut n = 0;
        for _ in 0..94 {
            e.process(&frame(512, m, true));
            n += drain(&mut c).iter().filter(|x| matches!(x, Event::Transport { .. })).count();
        }
        assert!((55..=62).contains(&n), "n = {n}");
        // changement de lecture : envoi immediat
        e.process(&frame(16, m, false));
        let evs = drain(&mut c);
        assert!(evs.iter().any(|x| matches!(x, Event::Transport { playing: false, .. })));
    }

    #[test]
    fn niveau_rms_crete_fx_seulement() {
        let (mut e, mut c) = setup(true);
        let m = [0.0; 8];
        for _ in 0..800 {
            e.accumulate(0.5, -0.5);
        }
        e.process(&frame(800, m, false)); // 16,7 ms >= 1/60
        let lv: Vec<_> = drain(&mut c).into_iter().filter(|x| matches!(x, Event::Level { .. })).collect();
        assert_eq!(lv.len(), 1);
        if let Event::Level { slot, rms, peak } = lv[0] {
            assert_eq!(slot, 2);
            assert!((rms - 0.5).abs() < 1e-6 && (peak - 0.5).abs() < 1e-6);
        }
        let (mut e2, mut c2) = setup(false);
        e2.process(&frame(800, m, false));
        assert!(!drain(&mut c2).iter().any(|x| matches!(x, Event::Level { .. })));
    }

    #[test]
    fn note_poussee() {
        let (mut e, mut c) = setup(false);
        e.note(1, 60, 0.8, 1);
        assert_eq!(c.pop(), Some(Event::Note { slot: 1, note: 60, velocity: 0.8, channel: 1 }));
    }
}
