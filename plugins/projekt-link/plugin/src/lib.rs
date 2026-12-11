//! Projekt Link: three VST3 plugins in a single binary.
//! - "Projekt Link Notes" (instrument, MIDI input, silent output)
//! - "Projekt Link FX" (stereo audio effect, signal unchanged, sends RMS and peak, and the band
//!   analysis of the track sound when its "analysis" parameter is on)
//! - "Projekt Link Master" (stereo audio effect for the Master track: scene, black, capture, audio stream)
//! - "Projekt Link Control" (instrument with MIDI output: plays the CCs and notes Projekt sends back)
//!
//! In `process()`: no allocation, no lock, no network. Everything goes through
//! `projekt_link_core::Emitter` (fixed-capacity SPSC queue) to a UDP sending thread.

// `nih_export_vst3!` expands `vst3_com::vtable`, whose trailing semicolon the compiler now flags.
// The macro is third-party code: nothing to fix here.
#![allow(semicolon_in_expressions_from_non_local_macros)]

use nih_plug::prelude::*;
use projekt_link_core::{
    ControlMessage, ControlPlayer, ControlThread, Emitter, Frame, Kind, MasterApi, MasterState, SenderHandle, TransportSnapshot,
};
use std::num::NonZeroU32;
use nih_plug_egui::EguiState;
use std::sync::{Arc, Mutex, RwLock};

mod master_ui;

#[derive(Params)]
pub struct LinkParams {
    #[id = "slot"]
    pub slot: IntParam,
    #[id = "macro1"]
    pub macro1: FloatParam,
    #[id = "macro2"]
    pub macro2: FloatParam,
    #[id = "macro3"]
    pub macro3: FloatParam,
    #[id = "macro4"]
    pub macro4: FloatParam,
    #[id = "macro5"]
    pub macro5: FloatParam,
    #[id = "macro6"]
    pub macro6: FloatParam,
    #[id = "macro7"]
    pub macro7: FloatParam,
    #[id = "macro8"]
    pub macro8: FloatParam,
}

fn macro_param(n: usize) -> FloatParam {
    FloatParam::new(projekt_i18n::t!("plugin.param.macro", n = n), 0.0, FloatRange::Linear { min: 0.0, max: 1.0 })
}

impl Default for LinkParams {
    fn default() -> Self {
        // The parameter names are translated: language first.
        projekt_link_core::apply_system_language();
        Self {
            slot: IntParam::new(projekt_i18n::t!("plugin.param.slot"), 1, IntRange::Linear { min: 1, max: 16 }),
            macro1: macro_param(1),
            macro2: macro_param(2),
            macro3: macro_param(3),
            macro4: macro_param(4),
            macro5: macro_param(5),
            macro6: macro_param(6),
            macro7: macro_param(7),
            macro8: macro_param(8),
        }
    }
}

/// Parameters of the FX: those of Notes (same ids, so saved Sets are restored as before) and the
/// switch of the band analysis.
#[derive(Params)]
pub struct FxParams {
    #[nested]
    pub link: Arc<LinkParams>,
    /// Sends `/projekt/analysis` (on by default).
    #[id = "analysis"]
    pub analysis: BoolParam,
}

impl Default for FxParams {
    fn default() -> Self {
        // The parameter names are translated: language first.
        projekt_link_core::apply_system_language();
        Self {
            link: Arc::new(LinkParams::default()),
            analysis: BoolParam::new(projekt_i18n::t!("plugin.param.analysis"), true),
        }
    }
}

impl LinkParams {
    fn macros(&self) -> [f32; 8] {
        [
            self.macro1.value(),
            self.macro2.value(),
            self.macro3.value(),
            self.macro4.value(),
            self.macro5.value(),
            self.macro6.value(),
            self.macro7.value(),
            self.macro8.value(),
        ]
    }
}

/// State shared by both plugins.
struct Link {
    params: Arc<LinkParams>,
    emitter: Option<Emitter>,
    _sender: Option<SenderHandle>,
    sample_rate: f32,
}

impl Link {
    fn new() -> Self {
        Self::with_params(Arc::new(LinkParams::default()))
    }

    fn with_params(params: Arc<LinkParams>) -> Self {
        Self { params, emitter: None, _sender: None, sample_rate: 44100.0 }
    }

    /// Starts the sending thread (port read from PROJEKT_LINK_PORT at this moment).
    fn start(&mut self, kind: Kind, sample_rate: f32) {
        self.sample_rate = sample_rate;
        if self.emitter.is_none() {
            if let Ok((e, h)) = projekt_link_core::start(kind, self.params.slot.value() as u8) {
                self.emitter = Some(e);
                self._sender = Some(h);
            }
        }
    }

    fn frame(&self, samples: usize, t: &Transport) -> Frame {
        Frame {
            samples,
            sample_rate: self.sample_rate,
            slot: self.params.slot.value() as u8,
            macros: self.params.macros(),
            transport: TransportSnapshot {
                playing: t.playing,
                bpm: t.tempo.unwrap_or(120.0) as f32,
                beats: t.pos_beats().unwrap_or(0.0) as f32,
                num: t.time_sig_numerator.unwrap_or(4),
                den: t.time_sig_denominator.unwrap_or(4),
            },
            master: MasterState::default(),
            analysis: false,
        }
    }
}

// ---------------------------------------------------------------- Notes

pub struct ProjektLinkNotes {
    link: Link,
}

impl Default for ProjektLinkNotes {
    fn default() -> Self {
        Self { link: Link::new() }
    }
}

impl Plugin for ProjektLinkNotes {
    const NAME: &'static str = "Projekt Link Notes";
    const VENDOR: &'static str = "Projekt";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: None,
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];
    const MIDI_INPUT: MidiConfig = MidiConfig::Basic;
    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.link.params.clone()
    }

    fn initialize(
        &mut self,
        _layout: &AudioIOLayout,
        config: &BufferConfig,
        _context: &mut impl InitContext<Self>,
    ) -> bool {
        self.link.start(Kind::Notes, config.sample_rate);
        true
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _auxiliary: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let slot = self.link.params.slot.value() as u8;
        while let Some(event) = context.next_event() {
            if let Some(e) = self.link.emitter.as_mut() {
                match event {
                    NoteEvent::NoteOn { channel, note, velocity, .. } => {
                        // velocity 0 = note off in the contract: a note on with zero velocity stays an off
                        e.note(slot, note, velocity, channel + 1)
                    }
                    NoteEvent::NoteOff { channel, note, .. } => e.note(slot, note, 0.0, channel + 1),
                    _ => {}
                }
            }
        }
        // Comes out of silence.
        for channel in buffer.as_slice() {
            channel.fill(0.0);
        }
        let frame = self.link.frame(buffer.samples(), context.transport());
        if let Some(e) = self.link.emitter.as_mut() {
            e.process(&frame);
        }
        ProcessStatus::KeepAlive
    }
}

impl Vst3Plugin for ProjektLinkNotes {
    const VST3_CLASS_ID: [u8; 16] = *b"ProjektLinkNotes";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Instrument, Vst3SubCategory::Tools];
}

// ---------------------------------------------------------------- FX

pub struct ProjektLinkFx {
    params: Arc<FxParams>,
    link: Link,
}

impl Default for ProjektLinkFx {
    fn default() -> Self {
        let params = Arc::new(FxParams::default());
        Self { link: Link::with_params(params.link.clone()), params }
    }
}

impl Plugin for ProjektLinkFx {
    const NAME: &'static str = "Projekt Link FX";
    const VENDOR: &'static str = "Projekt";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: NonZeroU32::new(2),
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];
    const MIDI_INPUT: MidiConfig = MidiConfig::None;
    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn initialize(
        &mut self,
        _layout: &AudioIOLayout,
        config: &BufferConfig,
        _context: &mut impl InitContext<Self>,
    ) -> bool {
        self.link.start(Kind::Fx, config.sample_rate);
        // The analyzer allocates its buffers here, outside the audio thread.
        if let Some(e) = self.link.emitter.as_mut() {
            e.enable_analysis(config.sample_rate);
        }
        true
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _auxiliary: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let samples = buffer.samples();
        let mut frame = self.link.frame(samples, context.transport());
        frame.analysis = self.params.analysis.value();
        if let Some(e) = self.link.emitter.as_mut() {
            // The signal passes through unchanged: we only read it.
            let ch = buffer.as_slice();
            if ch.len() >= 2 {
                for i in 0..samples {
                    e.accumulate(ch[0][i], ch[1][i]);
                }
                if frame.analysis {
                    e.analyze(&ch[0][..samples], &ch[1][..samples]);
                }
            } else if ch.len() == 1 {
                for i in 0..samples {
                    e.accumulate(ch[0][i], ch[0][i]);
                }
                if frame.analysis {
                    e.analyze(&ch[0][..samples], &ch[0][..samples]);
                }
            }
            e.process(&frame);
        }
        ProcessStatus::Normal
    }
}

impl Vst3Plugin for ProjektLinkFx {
    const VST3_CLASS_ID: [u8; 16] = *b"ProjektLinkFxFx_";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Tools];
}

// ---------------------------------------------------------------- Master

#[derive(Params)]
pub struct MasterParams {
    #[id = "slot"]
    pub slot: IntParam,
    #[id = "macro1"]
    pub macro1: FloatParam,
    #[id = "macro2"]
    pub macro2: FloatParam,
    #[id = "macro3"]
    pub macro3: FloatParam,
    #[id = "macro4"]
    pub macro4: FloatParam,
    #[id = "macro5"]
    pub macro5: FloatParam,
    #[id = "macro6"]
    pub macro6: FloatParam,
    #[id = "macro7"]
    pub macro7: FloatParam,
    #[id = "macro8"]
    pub macro8: FloatParam,
    /// 0 = change nothing; 1 to 16 = load the matching scene
    #[id = "scene"]
    pub scene: IntParam,
    /// fade to black of the output, 0 to 1
    #[id = "black"]
    pub black: FloatParam,
    /// capture armee
    #[id = "capture"]
    pub capture: BoolParam,
    /// Projekt path, kept with the Set (empty = default path).
    #[persist = "projekt_path"]
    pub projekt_path: RwLock<String>,
    #[persist = "editor_state"]
    pub editor_state: Arc<EguiState>,
}

impl Default for MasterParams {
    fn default() -> Self {
        // The parameter names are translated: language first.
        projekt_link_core::apply_system_language();
        Self {
            slot: IntParam::new(projekt_i18n::t!("plugin.param.slot"), 16, IntRange::Linear { min: 1, max: 16 }),
            macro1: macro_param(1),
            macro2: macro_param(2),
            macro3: macro_param(3),
            macro4: macro_param(4),
            macro5: macro_param(5),
            macro6: macro_param(6),
            macro7: macro_param(7),
            macro8: macro_param(8),
            scene: IntParam::new(projekt_i18n::t!("plugin.param.scene"), 0, IntRange::Linear { min: 0, max: 16 }),
            black: FloatParam::new(projekt_i18n::t!("plugin.param.black"), 0.0, FloatRange::Linear { min: 0.0, max: 1.0 }),
            capture: BoolParam::new(projekt_i18n::t!("plugin.param.capture"), false),
            projekt_path: RwLock::new(String::new()),
            editor_state: EguiState::from_size(master_ui::WIDTH, master_ui::HEIGHT),
        }
    }
}

impl MasterParams {
    fn macros(&self) -> [f32; 8] {
        [
            self.macro1.value(),
            self.macro2.value(),
            self.macro3.value(),
            self.macro4.value(),
            self.macro5.value(),
            self.macro6.value(),
            self.macro7.value(),
            self.macro8.value(),
        ]
    }
}

/// Access to the Master's non-audio API (filled when the host initializes the plugin): this is what
/// the interface calls for full screen, export and launching Projekt.
#[derive(Clone, Default)]
pub struct MasterHandle(Arc<Mutex<Option<MasterApi>>>);

impl MasterHandle {
    pub fn api(&self) -> Option<MasterApi> {
        self.0.lock().ok().and_then(|g| g.clone())
    }
}

pub struct ProjektLinkMaster {
    params: Arc<MasterParams>,
    emitter: Option<Emitter>,
    handle: MasterHandle,
    _sender: Option<SenderHandle>,
    sample_rate: f32,
}

impl Default for ProjektLinkMaster {
    fn default() -> Self {
        Self {
            params: Arc::new(MasterParams::default()),
            emitter: None,
            handle: MasterHandle::default(),
            _sender: None,
            sample_rate: 44100.0,
        }
    }
}

impl ProjektLinkMaster {
    /// Handle for the interface.
    pub fn handle(&self) -> MasterHandle {
        self.handle.clone()
    }

    /// Launches Projekt with the path kept in the plugin state (empty = default path).
    pub fn launch_projekt(&self) -> Result<projekt_link_core::LaunchOutcome, String> {
        let path = self.params.projekt_path.read().map(|p| p.clone()).unwrap_or_default();
        match self.handle.api() {
            Some(api) => api.launch_projekt(&path),
            None => Err(projekt_i18n::t!("plugin.master.not_initialized")),
        }
    }
}

impl Plugin for ProjektLinkMaster {
    const NAME: &'static str = "Projekt Link Master";
    const VENDOR: &'static str = "Projekt";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: NonZeroU32::new(2),
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];
    const MIDI_INPUT: MidiConfig = MidiConfig::None;
    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        master_ui::editor(self.params.editor_state.clone(), self.params.clone(), self.handle.clone())
    }

    fn initialize(
        &mut self,
        _layout: &AudioIOLayout,
        config: &BufferConfig,
        _context: &mut impl InitContext<Self>,
    ) -> bool {
        self.sample_rate = config.sample_rate;
        if self.emitter.is_none() {
            if let Ok((e, api)) = projekt_link_core::start_master(self.params.slot.value() as u8) {
                self.emitter = Some(e);
                if let Ok(mut g) = self.handle.0.lock() {
                    *g = Some(api);
                }
            }
        }
        true
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _auxiliary: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let samples = buffer.samples();
        let t = context.transport();
        let p = &self.params;
        let bpm = t.tempo.unwrap_or(120.0);
        let beats = t.pos_beats().unwrap_or(0.0);
        let sample_pos = t
            .pos_samples()
            .unwrap_or_else(|| (beats * 60.0 / bpm.max(1.0) * self.sample_rate as f64).round() as i64);
        let capture = p.capture.value();
        let frame = Frame {
            samples,
            sample_rate: self.sample_rate,
            slot: p.slot.value() as u8,
            macros: p.macros(),
            transport: TransportSnapshot {
                playing: t.playing,
                bpm: bpm as f32,
                beats: beats as f32,
                num: t.time_sig_numerator.unwrap_or(4),
                den: t.time_sig_denominator.unwrap_or(4),
            },
            master: MasterState { scene: p.scene.value(), black: p.black.value(), capture },
            analysis: false,
        };
        if let Some(e) = self.emitter.as_mut() {
            // The signal passes through unchanged: we only read it.
            let ch = buffer.as_slice();
            if ch.len() >= 2 {
                e.capture_audio(&ch[0][..samples], &ch[1][..samples], sample_pos, beats, bpm, self.sample_rate, capture, t.playing);
            } else if ch.len() == 1 {
                e.capture_audio(&ch[0][..samples], &ch[0][..samples], sample_pos, beats, bpm, self.sample_rate, capture, t.playing);
            }
            e.process(&frame);
        }
        ProcessStatus::Normal
    }
}

impl Vst3Plugin for ProjektLinkMaster {
    const VST3_CLASS_ID: [u8; 16] = *b"ProjektLinkMastr";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Tools];
}

// ---------------------------------------------------------------- Control

/// Parameters of the Control plugin: the slot only (same id as the other plugins).
///
/// The last CC values are not mirrored to display parameters: nih-plug has no output-only
/// parameter, and a plugin can only change its own parameters through the editor's context.
#[derive(Params)]
pub struct ControlParams {
    #[id = "slot"]
    pub slot: IntParam,
}

impl Default for ControlParams {
    fn default() -> Self {
        // The parameter names are translated: language first.
        projekt_link_core::apply_system_language();
        Self { slot: IntParam::new(projekt_i18n::t!("plugin.param.slot"), 1, IntRange::Linear { min: 1, max: 16 }) }
    }
}

/// MIDI event of nih-plug for a control message (`Ack` and `Panic` never reach it).
fn midi_event(timing: u32, m: ControlMessage) -> Option<NoteEvent<()>> {
    Some(match m {
        ControlMessage::Note { channel, note, velocity: 0 } => {
            NoteEvent::NoteOff { timing, voice_id: None, channel, note, velocity: 0.0 }
        }
        ControlMessage::Note { channel, note, velocity } => {
            NoteEvent::NoteOn { timing, voice_id: None, channel, note, velocity: f32::from(velocity) / 127.0 }
        }
        ControlMessage::Cc { channel, controller, value } => {
            NoteEvent::MidiCC { timing, channel, cc: controller, value: f32::from(value) / 127.0 }
        }
        ControlMessage::Bend { channel, value } => {
            NoteEvent::MidiPitchBend { timing, channel, value: f32::from(value) / 16383.0 }
        }
        ControlMessage::Pressure { channel, value } => {
            NoteEvent::MidiChannelPressure { timing, channel, pressure: f32::from(value) / 127.0 }
        }
        ControlMessage::Program { channel, program } => NoteEvent::MidiProgramChange { timing, channel, program },
        ControlMessage::Ack | ControlMessage::Panic => return None,
    })
}

pub struct ProjektLinkControl {
    params: Arc<ControlParams>,
    player: Option<ControlPlayer>,
    _thread: Option<ControlThread>,
}

impl Default for ProjektLinkControl {
    fn default() -> Self {
        Self { params: Arc::new(ControlParams::default()), player: None, _thread: None }
    }
}

impl Plugin for ProjektLinkControl {
    const NAME: &'static str = "Projekt Link Control";
    const VENDOR: &'static str = "Projekt";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: None,
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];
    const MIDI_INPUT: MidiConfig = MidiConfig::None;
    const MIDI_OUTPUT: MidiConfig = MidiConfig::MidiCCs;
    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn initialize(
        &mut self,
        _layout: &AudioIOLayout,
        _config: &BufferConfig,
        _context: &mut impl InitContext<Self>,
    ) -> bool {
        if self.player.is_none() {
            if let Ok((player, thread)) = projekt_link_core::start_control(self.params.slot.value() as u8) {
                self.player = Some(player);
                self._thread = Some(thread);
            }
        }
        true
    }

    fn deactivate(&mut self) {
        if let Some(p) = self.player.as_mut() {
            p.deactivate();
        }
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _auxiliary: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        for channel in buffer.as_slice() {
            channel.fill(0.0);
        }
        let slot = self.params.slot.value() as u8;
        if let Some(p) = self.player.as_mut() {
            p.process(buffer.samples() as u32, slot, |timing, m| {
                if let Some(e) = midi_event(timing, m) {
                    context.send_event(e);
                }
            });
        }
        // Keeps running without input: the messages come from the network.
        ProcessStatus::KeepAlive
    }
}

impl Vst3Plugin for ProjektLinkControl {
    const VST3_CLASS_ID: [u8; 16] = *b"ProjektLinkCtrl_";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Instrument, Vst3SubCategory::Tools];
}

nih_export_vst3!(ProjektLinkNotes, ProjektLinkFx, ProjektLinkMaster, ProjektLinkControl);
