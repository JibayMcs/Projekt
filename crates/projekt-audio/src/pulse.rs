//! PulseAudio / PipeWire capture (pulse protocol) on Linux: the "monitor" sources (what each
//! output plays) are listed and captured directly, without `pactl`.
//!
//! The capture opens the source as a recording stream (`libpulse-simple`) in 32-bit float,
//! stereo at 48 kHz; the mono mix is computed by the calling layer (same shape as cpal).

use libpulse_binding::callbacks::ListResult;
use libpulse_binding::context::{Context, FlagSet as ContextFlags, State as ContextState};
use libpulse_binding::mainloop::standard::{IterateResult, Mainloop};
use libpulse_binding::sample::{Format, Spec};
use libpulse_binding::stream::Direction;
use libpulse_simple_binding::Simple;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::mpsc::{SyncSender, TrySendError};

/// PulseAudio source designating the monitor of the default sink (the system output).
pub const SYSTEM_MONITOR: &str = "@DEFAULT_MONITOR@";

/// Sample rate and channels requested from PulseAudio (it resamples if needed).
pub const SAMPLE_RATE: u32 = 48_000;
const CHANNELS: u8 = 2;
/// Frames per block read (10 ms at 48 kHz).
const FRAMES_PER_BLOCK: usize = 480;

/// Outputs of the PulseAudio / PipeWire server: (monitor source of the sink, readable description of the sink).
pub fn monitors() -> Result<Vec<(String, String)>, String> {
    let ml = Rc::new(RefCell::new(
        Mainloop::new().ok_or_else(|| projekt_i18n::t!("audio.pulse.loop_failed"))?,
    ));
    let mut ctx = Context::new(&*ml.borrow(), "Projekt").ok_or_else(|| projekt_i18n::t!("audio.pulse.context_failed"))?;
    ctx.connect(None, ContextFlags::NOFLAGS, None)
        .map_err(|e| projekt_i18n::t!("audio.pulse.connect_failed", e = e))?;
    loop {
        iterate_loop(&ml)?;
        match ctx.get_state() {
            ContextState::Ready => break,
            ContextState::Failed | ContextState::Terminated => {
                return Err(projekt_i18n::t!("audio.pulse.connect_refused"));
            }
            _ => {}
        }
    }
    let found = Rc::new(RefCell::new(Vec::new()));
    let done = Rc::new(Cell::new(false));
    let (t, f) = (found.clone(), done.clone());
    let _operation = ctx.introspect().get_sink_info_list(move |result| match result {
        ListResult::Item(info) => {
            if let Some(monitor) = info.monitor_source_name.as_deref() {
                let description = info
                    .description
                    .as_deref()
                    .or(info.name.as_deref())
                    .unwrap_or(monitor);
                t.borrow_mut()
                    .push((monitor.to_string(), description.to_string()));
            }
        }
        ListResult::End | ListResult::Error => f.set(true),
    });
    while !done.get() {
        iterate_loop(&ml)?;
    }
    ctx.disconnect();
    Ok(found.take())
}

/// One turn of the PulseAudio event loop, blocking.
fn iterate_loop(ml: &Rc<RefCell<Mainloop>>) -> Result<(), String> {
    match ml.borrow_mut().iterate(true) {
        IterateResult::Success(_) => Ok(()),
        IterateResult::Quit(_) | IterateResult::Err(_) => {
            Err(projekt_i18n::t!("audio.pulse.loop_interrupted"))
        }
    }
}

/// Opens a recording stream on `source` (source name, or [`SYSTEM_MONITOR`]).
pub fn open(source: &str) -> Result<Simple, String> {
    let spec = Spec {
        format: Format::FLOAT32NE,
        channels: CHANNELS,
        rate: SAMPLE_RATE,
    };
    Simple::new(
        None,
        "Projekt",
        Direction::Record,
        Some(source),
        &projekt_i18n::t!("audio.pulse.stream_description"),
        &spec,
        None,
        None,
    )
    .map_err(|e| projekt_i18n::t!("audio.pulse.capture_failed", source = source, e = e))
}

/// Reads the stream and sends mono blocks until the receiver is dropped (returns `Ok`) or a
/// read fails. A block is dropped when the channel is full, as with cpal.
pub fn read_stream(stream: Simple, tx: SyncSender<Vec<f32>>) -> Result<(), String> {
    let channels = usize::from(CHANNELS);
    let mut bytes = vec![0u8; FRAMES_PER_BLOCK * channels * 4];
    loop {
        stream.read(&mut bytes)
            .map_err(|e| projekt_i18n::t!("audio.pulse.read_failed", e = e))?;
        let mono: Vec<f32> = bytes
            .chunks_exact(channels * 4)
            .map(|frame| {
                let sum: f32 = frame
                    .as_chunks::<4>().0.iter()
                    .map(|s| f32::from_ne_bytes([s[0], s[1], s[2], s[3]]))
                    .sum();
                sum / channels as f32
            })
            .collect();
        match tx.try_send(mono) {
            Ok(()) | Err(TrySendError::Full(_)) => {}
            Err(TrySendError::Disconnected(_)) => return Ok(()),
        }
    }
}
