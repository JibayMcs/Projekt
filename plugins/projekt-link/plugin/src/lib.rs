//! Projekt Link : deux plugins VST3 dans un seul binaire.
//! - "Projekt Link Notes" (instrument, entree MIDI, sortie silencieuse)
//! - "Projekt Link FX" (effet audio stereo, signal inchange, envoie RMS et crete)
//!
//! Dans `process()` : aucune allocation, aucun verrou, aucun reseau. Tout passe par
//! `projekt_link_core::Emitter` (file SPSC a capacite fixe) vers un thread d'envoi UDP.

use nih_plug::prelude::*;
use projekt_link_core::{Emitter, Frame, Kind, SenderHandle, TransportSnapshot};
use std::num::NonZeroU32;
use std::sync::Arc;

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
    FloatParam::new(format!("Macro {n}"), 0.0, FloatRange::Linear { min: 0.0, max: 1.0 })
}

impl Default for LinkParams {
    fn default() -> Self {
        Self {
            slot: IntParam::new("Slot", 1, IntRange::Linear { min: 1, max: 16 }),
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

/// Etat commun aux deux plugins.
struct Link {
    params: Arc<LinkParams>,
    emitter: Option<Emitter>,
    _sender: Option<SenderHandle>,
    sample_rate: f32,
}

impl Link {
    fn new() -> Self {
        Self { params: Arc::new(LinkParams::default()), emitter: None, _sender: None, sample_rate: 44100.0 }
    }

    /// Demarre le thread d'envoi (port lu dans PROJEKT_LINK_PORT a ce moment).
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
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let slot = self.link.params.slot.value() as u8;
        while let Some(event) = context.next_event() {
            if let Some(e) = self.link.emitter.as_mut() {
                match event {
                    NoteEvent::NoteOn { channel, note, velocity, .. } => {
                        // velocite 0 = note off dans le contrat : un note on a vitesse nulle reste un off
                        e.note(slot, note, velocity, channel + 1)
                    }
                    NoteEvent::NoteOff { channel, note, .. } => e.note(slot, note, 0.0, channel + 1),
                    _ => {}
                }
            }
        }
        // Sort du silence.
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
    link: Link,
}

impl Default for ProjektLinkFx {
    fn default() -> Self {
        Self { link: Link::new() }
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
        self.link.params.clone()
    }

    fn initialize(
        &mut self,
        _layout: &AudioIOLayout,
        config: &BufferConfig,
        _context: &mut impl InitContext<Self>,
    ) -> bool {
        self.link.start(Kind::Fx, config.sample_rate);
        true
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let samples = buffer.samples();
        let frame = self.link.frame(samples, context.transport());
        if let Some(e) = self.link.emitter.as_mut() {
            // Le signal passe inchange : on ne fait que le lire.
            let ch = buffer.as_slice();
            if ch.len() >= 2 {
                for i in 0..samples {
                    e.accumulate(ch[0][i], ch[1][i]);
                }
            } else if ch.len() == 1 {
                for i in 0..samples {
                    e.accumulate(ch[0][i], ch[0][i]);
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

nih_export_vst3!(ProjektLinkNotes, ProjektLinkFx);
