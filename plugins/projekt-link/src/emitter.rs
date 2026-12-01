//! Audio-thread side logic: contract rates and thresholds, no allocation, no lock, no network.
//! Everything goes through `Producer::push` (fixed-capacity queue).

use crate::queue::Producer;
use crate::{AudioBlock, Control, Event, AUDIO_BLOCK_FRAMES};
use projekt_dsp::Analyzer;
use std::sync::atomic::{AtomicI32, AtomicU64, AtomicU8, Ordering};
use std::sync::Arc;

pub const RATE_HZ: f32 = 60.0;
pub const MACRO_THRESHOLD: f32 = 0.001;
pub const MACRO_REFRESH_SECONDS: f32 = 0.5;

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

/// Master-specific parameters read on every block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MasterState {
    /// 0 = change nothing, 1 to 16 = load the scene
    pub scene: i32,
    /// 0 to 1
    pub black: f32,
    pub capture: bool,
}

impl Default for MasterState {
    fn default() -> Self {
        Self { scene: 0, black: 0.0, capture: false }
    }
}

/// State of an audio block.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub samples: usize,
    pub sample_rate: f32,
    pub slot: u8,
    pub macros: [f32; 8],
    pub transport: TransportSnapshot,
    pub master: MasterState,
    /// Send `/projekt/analysis` (fx with analysis enabled, see `Emitter::enable_analysis`).
    pub analysis: bool,
}

/// Audio part of the Master: preallocated work block and queue to the sending thread.
struct AudioPush {
    producer: Producer<AudioBlock>,
    lost: Arc<AtomicU64>,
    stage: Box<AudioBlock>,
    /// position (in samples) expected for the next frame, if a block is in progress
    next_pos: i64,
}

impl AudioPush {
    fn flush(&mut self) {
        if self.stage.frames > 0 {
            if !self.producer.push(*self.stage) {
                self.lost.fetch_add(1, Ordering::Relaxed);
            }
            self.stage.frames = 0;
        }
    }
}

#[inline]
fn to_i16(v: f32) -> i16 {
    // `as` saturates and maps NaN to 0: no extra check needed
    (v * 32767.0).round() as i16
}

pub struct Emitter {
    producer: Producer<Event>,
    shared_slot: Arc<AtomicU8>,
    fx: bool,
    last_macro: [f32; 8],
    macro_timer: f32, // seconds since the last refresh
    refresh_done_once: bool,
    transport_timer: f32,
    last_playing: Option<bool>,
    level_timer: f32,
    /// Shared band analysis of the track sound (fx), built outside the audio thread.
    analyzer: Option<Box<Analyzer>>,
    analysis_rate: u32,
    analysis_timer: f32,
    sum_sq: f64,
    count: u64,
    peak: f32,
    master: bool,
    last_scene: i32,
    last_black: f32,
    black_timer: f32,
    last_capture: Option<bool>,
    audio: Option<AudioPush>,
    /// capture announced by Projekt in its last status (>= 1: armed or in progress)
    remote_capture: Option<Arc<AtomicI32>>,
}

impl Emitter {
    pub fn new(producer: Producer<Event>, shared_slot: Arc<AtomicU8>, fx: bool) -> Self {
        Self {
            producer,
            shared_slot,
            fx,
            last_macro: [f32::NAN; 8],
            macro_timer: 0.0,
            refresh_done_once: false,
            transport_timer: 0.0,
            last_playing: None,
            level_timer: 0.0,
            analyzer: None,
            analysis_rate: 0,
            analysis_timer: 0.0,
            sum_sq: 0.0,
            count: 0,
            peak: 0.0,
            master: false,
            last_scene: 0,
            last_black: f32::NAN,
            black_timer: 0.0,
            last_capture: None,
            audio: None,
            remote_capture: None,
        }
    }

    /// Enables Master mode: scene, black and capture commands and the audio stream.
    /// `lost` counts the audio blocks dropped when the queue is full.
    pub fn with_master(mut self, audio: Producer<AudioBlock>, lost: Arc<AtomicU64>) -> Self {
        self.master = true;
        self.audio = Some(AudioPush { producer: audio, lost, stage: Box::new(AudioBlock::empty()), next_pos: 0 });
        self
    }

    /// Prepares the band analysis for a stream at `sample_rate` Hz. Allocates: call it from
    /// `initialize`, never from the audio thread. Nothing is rebuilt if the rate did not change.
    pub fn enable_analysis(&mut self, sample_rate: f32) {
        let rate = sample_rate.max(1.0).round() as u32;
        if self.analyzer.is_none() || self.analysis_rate != rate {
            self.analyzer = Some(Box::new(Analyzer::new(rate)));
            self.analysis_rate = rate;
        }
    }

    /// Feeds the band analysis with a stereo block (after processing), averaged to mono like the
    /// local analysis of Projekt. No allocation; nothing happens before `enable_analysis`.
    pub fn analyze(&mut self, left: &[f32], right: &[f32]) {
        let Some(a) = self.analyzer.as_mut() else { return };
        for (l, r) in left.iter().zip(right) {
            a.push_sample((l + r) * 0.5);
        }
    }

    /// Capture state announced by Projekt: audio is also sent when it is 1 or more.
    pub fn with_remote_capture(mut self, flag: Arc<AtomicI32>) -> Self {
        self.remote_capture = Some(flag);
        self
    }

    /// Captures a master block: call after `process`, with the signal let through.
    /// Only copies during an armed capture and a playing transport; no allocation or lock.
    /// `sample_pos`: position of the first frame since time 0; `beats`: its position in beats.
    pub fn capture_audio(
        &mut self,
        left: &[f32],
        right: &[f32],
        sample_pos: i64,
        beats: f64,
        bpm: f64,
        sample_rate: f32,
        armed: bool,
        playing: bool,
    ) {
        let armed = armed || self.remote_capture.as_ref().map_or(false, |f| f.load(Ordering::Relaxed) >= 1);
        let Some(a) = self.audio.as_mut() else { return };
        if !(armed && playing) {
            a.flush();
            return;
        }
        let n = left.len().min(right.len());
        let rate = sample_rate.max(1.0);
        let beats_per_frame = bpm / 60.0 / rate as f64;
        let mut i = 0;
        while i < n {
            let pos = sample_pos + i as i64;
            // Discontinuity (playback jump): finish the block in progress.
            if a.stage.frames > 0 && pos != a.next_pos {
                a.flush();
            }
            if a.stage.frames == 0 {
                a.stage.sample_pos = pos;
                a.stage.beats = beats + i as f64 * beats_per_frame;
                a.stage.sample_rate = rate as i32;
            }
            let f = a.stage.frames as usize;
            let take = (AUDIO_BLOCK_FRAMES - f).min(n - i);
            for k in 0..take {
                a.stage.pcm[(f + k) * 2] = to_i16(left[i + k]);
                a.stage.pcm[(f + k) * 2 + 1] = to_i16(right[i + k]);
            }
            a.stage.frames = (f + take) as u16;
            i += take;
            a.next_pos = sample_pos + i as i64;
            if a.stage.frames as usize >= AUDIO_BLOCK_FRAMES {
                a.flush();
            }
        }
    }

    fn process_master(&mut self, m: &MasterState, dt: f32) {
        // Scene: on every change, except 0 (change nothing).
        let scene = m.scene.clamp(0, 16);
        if scene != self.last_scene {
            self.last_scene = scene;
            if scene != 0 {
                let _ = self.producer.push(Event::Control(Control::Scene(scene)));
            }
        }
        // Black: on every change (threshold 0.001) and every 500 ms.
        self.black_timer += dt;
        let v = m.black.clamp(0.0, 1.0);
        let refresh = self.black_timer >= MACRO_REFRESH_SECONDS;
        if self.last_black.is_nan() || refresh || (v - self.last_black).abs() >= MACRO_THRESHOLD {
            self.last_black = v;
            self.black_timer = 0.0;
            let _ = self.producer.push(Event::Control(Control::Black(v)));
        }
        // Capture: on every real change of the parameter. The first block only stores
        // the value: the console's armed state is not known to the plugin, it must not disarm a capture.
        match self.last_capture {
            None => self.last_capture = Some(m.capture),
            Some(prev) if prev != m.capture => {
                self.last_capture = Some(m.capture);
                let _ = self.producer.push(Event::Control(Control::Capture(m.capture)));
            }
            Some(_) => {}
        }
    }

    /// Note on (velocity > 0) or off (velocity 0).
    pub fn note(&mut self, slot: u8, note: u8, velocity: f32, channel: u8) {
        let _ = self.producer.push(Event::Note { slot, note, velocity, channel });
    }

    /// Accumulates a stereo sample (after processing) for the RMS/peak computation.
    #[inline]
    pub fn accumulate(&mut self, l: f32, r: f32) {
        self.sum_sq += (l as f64) * (l as f64) + (r as f64) * (r as f64);
        self.count += 2;
        let m = l.abs().max(r.abs());
        if m > self.peak {
            self.peak = m;
        }
    }

    /// Call once per block, after the notes and the level accumulation.
    pub fn process(&mut self, f: &Frame) {
        let dt = f.samples as f32 / f.sample_rate.max(1.0);
        let slot = f.slot;
        self.shared_slot.store(slot, Ordering::Relaxed);

        // Macros: on every change (threshold), and refresh every 500 ms.
        self.macro_timer += dt;
        let refresh = !self.refresh_done_once || self.macro_timer >= MACRO_REFRESH_SECONDS;
        if refresh {
            self.macro_timer = 0.0;
            self.refresh_done_once = true;
        }
        for i in 0..8 {
            let v = f.macros[i].clamp(0.0, 1.0);
            let changed = self.last_macro[i].is_nan() || (v - self.last_macro[i]).abs() >= MACRO_THRESHOLD;
            if changed || refresh {
                self.last_macro[i] = v;
                let _ = self.producer.push(Event::Macro { slot, index: i as u8 + 1, value: v });
            }
        }

        // Transport: ~60 Hz and on every start/stop.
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

        if self.master {
            self.process_master(&f.master, dt);
        }

        // Level (fx only): ~60 Hz.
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
            // Analysis: ~60 Hz, the last measure as it is (the smoothing is done by Projekt).
            match self.analyzer.as_ref() {
                Some(a) if f.analysis => {
                    self.analysis_timer += dt;
                    if self.analysis_timer >= 1.0 / RATE_HZ {
                        self.analysis_timer = (self.analysis_timer - 1.0 / RATE_HZ).min(1.0 / RATE_HZ);
                        let _ = self.producer.push(Event::Analysis { slot, values: a.measure().values() });
                    }
                }
                _ => self.analysis_timer = 0.0,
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
            master: MasterState::default(),
            analysis: true,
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
    fn macros_threshold_and_refresh() {
        let (mut e, mut c) = setup(false);
        let mut m = [0.0; 8];
        e.process(&frame(480, m, false));
        assert_eq!(macros_of(&drain(&mut c)).len(), 8); // first send
        e.process(&frame(480, m, false));
        assert!(macros_of(&drain(&mut c)).is_empty()); // nothing changed
        m[2] = 0.0005; // below the threshold
        e.process(&frame(480, m, false));
        assert!(macros_of(&drain(&mut c)).is_empty());
        m[2] = 0.25; // above it
        e.process(&frame(480, m, false));
        assert_eq!(macros_of(&drain(&mut c)), vec![(3, 0.25)]);
        // refresh after 500 ms (50 blocks of 10 ms)
        let mut total = 0;
        for _ in 0..60 {
            e.process(&frame(480, m, false));
            total += macros_of(&drain(&mut c)).len();
        }
        assert_eq!(total, 8);
    }

    #[test]
    fn transport_60hz_and_edge() {
        let (mut e, mut c) = setup(false);
        let m = [0.0; 8];
        // 1 s in blocks of 512 samples: ~60 messages
        let mut n = 0;
        for _ in 0..94 {
            e.process(&frame(512, m, true));
            n += drain(&mut c).iter().filter(|x| matches!(x, Event::Transport { .. })).count();
        }
        assert!((55..=62).contains(&n), "n = {n}");
        // playback change: sent immediately
        e.process(&frame(16, m, false));
        let evs = drain(&mut c);
        assert!(evs.iter().any(|x| matches!(x, Event::Transport { playing: false, .. })));
    }

    #[test]
    fn level_rms_peak_fx_only() {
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

    fn analyses(evs: &[Event]) -> Vec<[f32; 7]> {
        evs.iter().filter_map(|e| if let Event::Analysis { values, .. } = e { Some(*values) } else { None }).collect()
    }

    /// Stereo test signal: a kick every 0.5 s on the left, a chord on the right.
    fn stereo(n: usize, offset: usize) -> (Vec<f32>, Vec<f32>) {
        let sr = 48000.0;
        let at = |i: usize| (offset + i) as f32 / sr;
        let left = (0..n)
            .map(|i| 0.6 * (-(at(i) % 0.5) * 20.0).exp() * (2.0 * std::f32::consts::PI * 55.0 * at(i)).sin())
            .collect();
        let right = (0..n).map(|i| 0.2 * (2.0 * std::f32::consts::PI * 660.0 * at(i)).sin()).collect();
        (left, right)
    }

    /// The plugin analysis is the local analysis of Projekt (projekt_dsp::Analyzer on the mono
    /// average), sent as it is about 60 times per second.
    #[test]
    fn analysis_60hz_with_the_values_of_the_local_analysis() {
        let (mut e, mut c) = setup(true);
        e.enable_analysis(48000.0);
        let mut local = projekt_dsp::Analyzer::new(48000);
        let m = [0.0; 8];
        let mut sent = 0;
        let mut loud = false;
        for k in 0..94 {
            let (l, r) = stereo(512, k * 512);
            e.analyze(&l, &r);
            let mono: Vec<f32> = l.iter().zip(&r).map(|(a, b)| (a + b) * 0.5).collect();
            local.push(&mono);
            e.process(&frame(512, m, true));
            for values in analyses(&drain(&mut c)) {
                sent += 1;
                assert_eq!(values, local.measure().values(), "block {k}");
                loud |= values[0] > 0.5;
            }
        }
        assert!((55..=62).contains(&sent), "sent = {sent}");
        assert!(loud, "the bass of the kick must be seen");
    }

    #[test]
    fn analysis_off_or_not_enabled_sends_nothing() {
        let m = [0.0; 8];
        let (l, r) = stereo(800, 0);
        // Parameter off.
        let (mut e, mut c) = setup(true);
        e.enable_analysis(48000.0);
        let mut f = frame(800, m, false);
        f.analysis = false;
        for _ in 0..10 {
            e.analyze(&l, &r);
            e.process(&f);
        }
        assert!(analyses(&drain(&mut c)).is_empty());
        // Never enabled (Notes and Master), even with the flag.
        for fx in [true, false] {
            let (mut e, mut c) = setup(fx);
            for _ in 0..10 {
                e.analyze(&l, &r);
                e.process(&frame(800, m, false));
            }
            assert!(analyses(&drain(&mut c)).is_empty());
        }
    }

    #[test]
    fn analysis_rebuilt_only_on_a_new_rate() {
        let (mut e, _c) = setup(true);
        e.enable_analysis(48000.0);
        let first = e.analyzer.as_deref().map(|a| a as *const _);
        e.enable_analysis(48000.0);
        assert_eq!(e.analyzer.as_deref().map(|a| a as *const _), first);
        e.enable_analysis(44100.0);
        assert_eq!(e.analysis_rate, 44100);
    }

    #[test]
    fn note_pushed() {
        let (mut e, mut c) = setup(false);
        e.note(1, 60, 0.8, 1);
        assert_eq!(c.pop(), Some(Event::Note { slot: 1, note: 60, velocity: 0.8, channel: 1 }));
    }

    fn setup_master() -> (Emitter, Consumer<Event>, Consumer<AudioBlock>, Arc<AtomicU64>) {
        let (p, c) = channel(1024);
        let (ap, ac) = channel::<AudioBlock>(4);
        let lost = Arc::new(AtomicU64::new(0));
        (Emitter::new(p, Arc::new(AtomicU8::new(16)), false).with_master(ap, lost.clone()), c, ac, lost)
    }
    fn controls(evs: &[Event]) -> Vec<Control> {
        evs.iter().filter_map(|e| if let Event::Control(c) = e { Some(*c) } else { None }).collect()
    }
    fn mframe(scene: i32, black: f32, capture: bool) -> Frame {
        let mut f = frame(480, [0.0; 8], false);
        f.master = MasterState { scene, black, capture };
        f
    }

    #[test]
    fn audio_sent_if_status_capture_armed_even_if_parameter_false() {
        let (e, _c, mut a, _l) = setup_master();
        let st = crate::status::StatusShared::new();
        let mut e = e.with_remote_capture(st.capture_flag());
        let l = vec![0.1f32; 512];
        // no status: parameter false, nothing is sent
        e.capture_audio(&l, &l, 0, 0.0, 120.0, 48000.0, false, true);
        assert!(a.pop().is_none());
        st.update(crate::osc::Status { connected: true, scene: String::new(), capture: 1, export_progress: -1.0, message: String::new() });
        e.capture_audio(&l, &l, 512, 0.0, 120.0, 48000.0, false, true);
        assert!(a.pop().is_some(), "un bloc audio doit partir si status capture >= 1");
        st.update(crate::osc::Status { connected: true, scene: String::new(), capture: 0, export_progress: -1.0, message: String::new() });
        e.capture_audio(&l, &l, 1024, 0.0, 120.0, 48000.0, false, true);
        assert!(a.pop().is_none());
    }

    #[test]
    fn master_scene_black_capture() {
        let (mut e, mut c, _a, _l) = setup_master();
        e.process(&mframe(0, 0.0, false));
        // first block: black to synchronize, no scene or capture (initial state not synchronized)
        assert_eq!(controls(&drain(&mut c)), vec![Control::Black(0.0)]);
        e.process(&mframe(0, 0.0005, false)); // below the threshold
        assert!(controls(&drain(&mut c)).is_empty());
        e.process(&mframe(3, 0.0, false));
        assert_eq!(controls(&drain(&mut c)), vec![Control::Scene(3)]);
        e.process(&mframe(3, 0.0, false)); // no resend
        assert!(controls(&drain(&mut c)).is_empty());
        e.process(&mframe(0, 0.0, false)); // back to 0: nothing
        assert!(controls(&drain(&mut c)).is_empty());
        e.process(&mframe(3, 0.5, true));
        assert_eq!(
            controls(&drain(&mut c)),
            vec![Control::Scene(3), Control::Black(0.5), Control::Capture(true)]
        );
        // black refresh every 500 ms
        let mut n = 0;
        for _ in 0..60 {
            e.process(&mframe(3, 0.5, true));
            n += controls(&drain(&mut c)).len();
        }
        assert_eq!(n, 1);
    }

    #[test]
    fn master_first_block_does_not_disarm_the_console() {
        let (mut e, mut c, _a, _l) = setup_master();
        // capture armed on the console side before the first block: nothing is sent
        e.process(&mframe(0, 0.0, true));
        assert_eq!(controls(&drain(&mut c)), vec![Control::Black(0.0)]);
        // a real parameter change is sent
        e.process(&mframe(0, 0.0, false));
        assert_eq!(controls(&drain(&mut c)), vec![Control::Capture(false)]);
    }

    #[test]
    fn master_no_command_on_notes() {
        let (mut e, mut c) = setup(false);
        let mut f = frame(480, [0.0; 8], false);
        f.master = MasterState { scene: 4, black: 1.0, capture: true };
        e.process(&f);
        assert!(controls(&drain(&mut c)).is_empty());
    }

    #[test]
    fn audio_blocks_of_512_and_positions() {
        let (mut e, _c, mut a, lost) = setup_master();
        let l = vec![0.5f32; 300];
        let r = vec![-0.5f32; 300];
        // 300 frames: no complete block yet
        e.capture_audio(&l, &r, 1000, 2.0, 120.0, 48000.0, true, true);
        assert!(a.pop().is_none());
        // 300 more: 212 complete the 512 block, 88 remain
        e.capture_audio(&l, &r, 1300, 2.0 + 300.0 * 120.0 / 60.0 / 48000.0, 120.0, 48000.0, true, true);
        let b = a.pop().expect("bloc");
        assert_eq!((b.sample_pos, b.frames, b.sample_rate), (1000, 512, 48000));
        assert_eq!(b.beats, 2.0);
        assert_eq!(&b.pcm[..2], &[16384, -16384]); // 0.5 * 32767 rounded
        assert!(a.pop().is_none());
        // transport stopped: the rest is sent
        e.capture_audio(&l[..0], &r[..0], 1600, 0.0, 120.0, 48000.0, true, false);
        let t = a.pop().expect("reste");
        assert_eq!((t.sample_pos, t.frames), (1512, 88));
        assert_eq!(lost.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn audio_nothing_if_not_armed_and_playback_jump() {
        let (mut e, _c, mut a, _l) = setup_master();
        let l = vec![0.1f32; 600];
        e.capture_audio(&l, &l, 0, 0.0, 120.0, 44100.0, false, true);
        assert!(a.pop().is_none());
        // 100 frames then a jump: the partial block is sent with its position
        e.capture_audio(&l[..100], &l[..100], 0, 0.0, 120.0, 44100.0, true, true);
        e.capture_audio(&l[..100], &l[..100], 90000, 4.0, 120.0, 44100.0, true, true);
        let b = a.pop().expect("bloc partiel");
        assert_eq!((b.sample_pos, b.frames), (0, 100));
        assert!(a.pop().is_none());
        // large host buffer: 1200 frames -> blocks of 512
        e.capture_audio(&vec![0.0; 1200], &vec![0.0; 1200], 90100, 4.0, 120.0, 44100.0, true, true);
        let sizes: Vec<_> = std::iter::from_fn(|| a.pop()).map(|b| (b.sample_pos, b.frames)).collect();
        assert_eq!(sizes, vec![(90000, 512), (90100 + 412, 512)]);
    }

    #[test]
    fn audio_overflow_counted_without_blocking() {
        let (mut e, _c, mut a, lost) = setup_master(); // queue of 4 blocks
        let l = vec![0.0f32; 512];
        for k in 0..10 {
            e.capture_audio(&l, &l, k * 512, 0.0, 120.0, 48000.0, true, true);
        }
        assert_eq!(lost.load(Ordering::Relaxed), 6);
        assert_eq!(std::iter::from_fn(|| a.pop()).count(), 4);
    }

    #[test]
    fn i16_conversion_saturates() {
        assert_eq!(to_i16(2.0), i16::MAX);
        assert_eq!(to_i16(-2.0), i16::MIN);
        assert_eq!(to_i16(f32::NAN), 0);
        assert_eq!(to_i16(0.0), 0);
    }
}
