//! Capture service: a thread owns the cpal stream and analyzes it outside the render; the render
//! reads the shared snapshot (atomics, lock-free).
//!
//! The cpal callback only converts to mono and pushes the block into a bounded channel, without
//! waiting: if the analysis lags behind, the extra blocks are dropped rather than blocking the
//! audio stream.

use projekt_dsp::{Analyzer, Measure};
use crate::diagnostic::{self, LevelWatch, TARGET, XrunLog};
#[cfg(target_os = "linux")]
use crate::pulse;
use cpal::Sample as _;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex, Weak};
use std::thread;
use std::time::{Duration, Instant};

/// Number of mono blocks waiting between the callback and the analysis thread.
const BLOCKS_PENDING: usize = 64;

/// Device name designating the sound played by the machine: the monitor of the default output
/// (PulseAudio / PipeWire on Linux), or the WASAPI loopback of the default output (Windows).
pub const SYSTEM_OUTPUT: &str = "system output";

/// Legacy technical name of the system output on Linux (PulseAudio monitor of the default sink),
/// saved by earlier projects: it designates the same output as [`SYSTEM_OUTPUT`].
const DEFAULT_MONITOR: &str = "@DEFAULT_MONITOR@";

/// Source designated by a device name (empty: default input of the system).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Source {
    DefaultInput,
    /// cpal input, named as in [`devices`].
    Input(String),
    SystemOutput,
    /// PulseAudio monitor source designated by its legacy technical name ("xxx.monitor"), still
    /// recognized for already saved projects.
    Monitor(String),
    /// Specific output captured in loopback, named "output: <name>" in [`devices`].
    LoopbackOutput(String),
}

/// Prefix of the specific outputs in [`devices`].
pub const OUTPUT_PREFIX: &str = "output: ";

/// Category of an offered device, for the interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceKind {
    /// Input (microphone, line, mixer...).
    Input,
    /// Specific output captured in loopback ("output: <name>").
    LoopbackOutput,
    /// The default output of the machine ([`SYSTEM_OUTPUT`]).
    SystemOutput,
}

/// Category of the device `name` (a legacy "xxx.monitor" name counts as an output).
pub fn kind_of(name: &str) -> DeviceKind {
    match source_of(name) {
        Source::SystemOutput => DeviceKind::SystemOutput,
        Source::LoopbackOutput(_) | Source::Monitor(_) => DeviceKind::LoopbackOutput,
        Source::DefaultInput | Source::Input(_) => DeviceKind::Input,
    }
}

/// Name offered for the output `name`.
fn output_display_name(name: &str) -> String {
    format!("{OUTPUT_PREFIX}{name}")
}

/// True for the name of a PulseAudio monitor source (system output or monitor of a given sink).
/// Testable on any platform; the capture only exists on Linux.
fn is_monitor(name: &str) -> bool {
    name == DEFAULT_MONITOR || name.ends_with(".monitor")
}

fn source_of(name: &str) -> Source {
    if name.is_empty() {
        Source::DefaultInput
    } else if name == SYSTEM_OUTPUT {
        Source::SystemOutput
    } else if let Some(output) = name.strip_prefix(OUTPUT_PREFIX) {
        Source::LoopbackOutput(output.to_string())
    } else if is_monitor(name) {
        Source::Monitor(name.to_string())
    } else {
        Source::Input(name.to_string())
    }
}

/// Offered list: the system output first, then the specific outputs ("output: <name>"), then
/// the cpal inputs. `output_names`: already distinct display names (see [`name_outputs`]). A
/// repeated entry only appears once.
fn compose_list(output_names: Vec<String>, inputs: Vec<String>) -> Vec<String> {
    let mut list = vec![SYSTEM_OUTPUT.to_string()];
    let outputs = output_names.iter().map(|n| output_display_name(n));
    for name in outputs.chain(inputs) {
        if !list.contains(&name) {
            list.push(name);
        }
    }
    list
}

/// Display name of each output, from its description, in the same order. Two outputs with the
/// same description stay distinct: the first keeps the name, the next becomes "<name> (2)", then
/// "(3)". The rank follows the given order; on Linux, it is the order of the source names, stable
/// from one enumeration to the next, so that an output keeps its name.
fn name_outputs(descriptions: &[String]) -> Vec<String> {
    let mut used = HashSet::new();
    descriptions
        .iter()
        .map(|description| {
            let mut name = description.clone();
            let mut rank = 1;
            while !used.insert(name.clone()) {
                rank += 1;
                name = format!("{description} ({rank})");
            }
            name
        })
        .collect()
}

/// Descriptions of the outputs `(source, description)`, in the same order.
fn descriptions(outputs: &[(String, String)]) -> Vec<String> {
    outputs.iter().map(|(_, description)| description.clone()).collect()
}

/// Rank, in `outputs` (`(source, description)`), of the output whose display name (without
/// prefix) is `name`.
fn output_index(name: &str, outputs: &[(String, String)]) -> Option<usize> {
    name_outputs(&descriptions(outputs)).iter().position(|n| n == name)
}

/// Name in the list ("output: <name>") designating the source `source` saved by a project:
/// legacy monitor name ("xxx.monitor"), or [`DEFAULT_MONITOR`] for the system output.
/// `None` if this output is not offered.
fn display_name_in(source: &str, outputs: &[(String, String)]) -> Option<String> {
    if source == DEFAULT_MONITOR {
        return Some(SYSTEM_OUTPUT.to_string());
    }
    let rank = outputs.iter().position(|(moniteur, _)| moniteur == source)?;
    Some(output_display_name(&name_outputs(&descriptions(outputs))[rank]))
}

/// Published values, in this order: bass, mids, treble, level, then the three attacks.
const VALUE_COUNT: usize = 7;

/// Last snapshot published by the analysis. Each field is read without a lock.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Snapshot {
    /// Normalized level of the bands (0 to 1).
    pub bass: f32,
    pub mids: f32,
    pub treble: f32,
    /// RMS level (0 to 1).
    pub level: f32,
    /// Strength of the attacks per band (0 to 1), decaying.
    pub bass_attack: f32,
    pub mids_attack: f32,
    pub treble_attack: f32,
}

impl Snapshot {
    /// The values in the order of [`crate::CHANNEL_NAMES`].
    pub fn values(&self) -> [f32; VALUE_COUNT] {
        [
            self.bass,
            self.mids,
            self.treble,
            self.level,
            self.bass_attack,
            self.mids_attack,
            self.treble_attack,
        ]
    }

    pub(crate) fn from_measure(m: &Measure) -> Self {
        Self {
            bass: m.bands[0],
            mids: m.bands[1],
            treble: m.bands[2],
            level: m.level,
            bass_attack: m.attacks[0],
            mids_attack: m.attacks[1],
            treble_attack: m.attacks[2],
        }
    }
}

/// Space shared between the analysis thread and the readers.
struct Shared {
    values: [AtomicU32; VALUE_COUNT],
    open: AtomicBool,
    error: Mutex<Option<String>>,
    /// Buffer underruns / overruns reported by the stream since it opened (not fatal).
    xruns: AtomicU64,
    xrun_log: Mutex<XrunLog>,
}

impl Shared {
    fn new() -> Self {
        Self {
            values: std::array::from_fn(|_| AtomicU32::new(0)),
            open: AtomicBool::new(false),
            error: Mutex::new(None),
            xruns: AtomicU64::new(0),
            xrun_log: Mutex::new(XrunLog::new()),
        }
    }

    fn publish(&self, i: &Snapshot) {
        for (slot, v) in self.values.iter().zip(i.values()) {
            slot.store(v.to_bits(), Ordering::Relaxed);
        }
    }

    fn read(&self) -> Snapshot {
        let v: [f32; VALUE_COUNT] =
            std::array::from_fn(|k| f32::from_bits(self.values[k].load(Ordering::Relaxed)));
        Snapshot {
            bass: v[0],
            mids: v[1],
            treble: v[2],
            level: v[3],
            bass_attack: v[4],
            mids_attack: v[5],
            treble_attack: v[6],
        }
    }

    /// Handles an error reported by a cpal stream. A transient incident (see [`is_transient`]),
    /// above all an xrun, is counted and journaled but leaves the stream open; any other error
    /// closes the stream, with `message` as the reason.
    fn stream_error(&self, e: &cpal::Error, message: impl FnOnce() -> String) {
        let kind = e.kind();
        if !is_transient(kind) {
            log::error!(target: TARGET, "stream error, closing the stream: kind={kind:?} {e}");
            self.signal_error(message());
            return;
        }
        if kind == cpal::ErrorKind::Xrun {
            let total = self.xruns.fetch_add(1, Ordering::Relaxed) + 1;
            let line = self.xrun_log.lock().unwrap_or_else(|p| p.into_inner()).line(Instant::now(), total);
            if let Some(line) = line {
                log::warn!(target: TARGET, "{line}");
            }
        } else {
            log::info!(target: TARGET, "transient stream event, the stream stays open: kind={kind:?} {e}");
        }
    }

    fn signal_error(&self, message: String) {
        self.open.store(false, Ordering::Release);
        *self.error.lock().unwrap_or_else(|e| e.into_inner()) = Some(message);
    }
}

/// True for an incident that does not interrupt the stream: a buffer underrun or overrun (frequent
/// in WASAPI loopback when the sound starts or stops), a rerouting that cpal follows by itself, or
/// a refused real-time promotion. Every other kind, including the ones added by future versions
/// of cpal, is treated as fatal.
pub(crate) fn is_transient(kind: cpal::ErrorKind) -> bool {
    matches!(kind, cpal::ErrorKind::Xrun | cpal::ErrorKind::DeviceChanged | cpal::ErrorKind::RealtimeDenied)
}

/// A captured and analyzed audio input. The thread stops when the last handle is dropped.
pub struct AudioInput {
    device: String,
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
}

impl AudioInput {
    fn start(device: String) -> Self {
        let shared = Arc::new(Shared::new());
        let stop = Arc::new(AtomicBool::new(false));
        let (p, a, name) = (shared.clone(), stop.clone(), device.clone());
        let spawned = thread::Builder::new()
            .name("projekt-audio".into())
            .spawn(move || run_capture(&name, p, a));
        if let Err(e) = spawned {
            shared.signal_error(format!("thread audio impossible : {e}"));
        }
        Self {
            device,
            shared,
            stop,
        }
    }

    /// Name of the requested device (empty: default input).
    pub fn device(&self) -> &str {
        &self.device
    }

    /// Last snapshot. Zeros as long as nothing has been analyzed.
    pub fn snapshot(&self) -> Snapshot {
        self.shared.read()
    }

    /// True while the stream is capturing.
    pub fn is_open(&self) -> bool {
        self.shared.open.load(Ordering::Acquire)
    }

    /// Number of xruns (buffer underruns / overruns, not fatal) since the stream opened.
    pub fn xruns(&self) -> u64 {
        self.shared.xruns.load(Ordering::Relaxed)
    }

    /// Reason for the open failure (device not found, stream interrupted...), if any.
    pub fn error(&self) -> Option<String> {
        self.shared
            .error
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

impl Drop for AudioInput {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

/// Registry of the open inputs, by device name. Inputs are shared between the nodes that ask for
/// the same device; a `Weak` lets them stop when nobody uses them anymore.
static REGISTRY: Mutex<Vec<(String, Weak<AudioInput>)>> = Mutex::new(Vec::new());

/// Audio input for `device` (name as listed by [`devices`], empty: default input of the
/// system). Starts the stream on the first call, then shares it as long as it is used.
pub fn shared(device: &str) -> Arc<AudioInput> {
    let mut registry = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    registry.retain(|(_, w)| w.strong_count() > 0);
    // A failed input (neither open nor opening) is not shared: the caller gets a new attempt
    // to open it.
    if let Some(input) = registry
        .iter()
        .filter(|(n, _)| n == device)
        .find_map(|(_, w)| w.upgrade())
        .filter(|e| e.is_open() || e.error().is_none())
    {
        return input;
    }
    registry.retain(|(n, _)| n != device);
    let input = Arc::new(AudioInput::start(device.to_string()));
    registry.push((device.to_string(), Arc::downgrade(&input)));
    input
}

/// Minimum delay between two enumerations of the devices.
const DEVICE_REFRESH_DELAY: Duration = Duration::from_secs(5);

/// Last enumeration of the devices. `list` stays `None` until one has succeeded.
struct DeviceCache {
    list: Option<Vec<String>>,
    /// Outputs of the last enumeration, `(source, description)` (see [`raw_outputs`]).
    outputs: Vec<(String, String)>,
    updated_at: Option<Instant>,
    refreshing: bool,
}

static DEVICE_CACHE: Mutex<DeviceCache> = Mutex::new(DeviceCache {
    list: None,
    outputs: Vec::new(),
    updated_at: None,
    refreshing: false,
});

/// Devices offered on this machine: [`SYSTEM_OUTPUT`] first, then the specific outputs in the
/// form "output: <name>" (Windows: WASAPI outputs; Linux: monitors of the PulseAudio / PipeWire
/// sinks; two outputs with the same description get a "(2)" suffix), then the cpal inputs. An
/// empty list is never returned: the system output is always in it.
///
/// Never waits for the enumeration: returns the last known list (the system output alone before
/// the first one), and, if it is older than [`DEVICE_REFRESH_DELAY`], restarts the enumeration in
/// a background thread, only one at a time. An audio server that does not answer therefore does
/// not block the interface thread.
pub fn devices() -> Vec<String> {
    let mut cache = DEVICE_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if !cache.refreshing && cache.updated_at.is_none_or(|t| t.elapsed() >= DEVICE_REFRESH_DELAY) {
        cache.refreshing = true;
        thread::spawn(refresh_devices);
    }
    cache.list.clone().unwrap_or_else(|| compose_list(Vec::new(), Vec::new()))
}

/// Like [`devices`], with the category of each device.
pub fn devices_by_kind() -> Vec<(String, DeviceKind)> {
    devices()
        .into_iter()
        .map(|name| {
            let kind = kind_of(&name);
            (name, kind)
        })
        .collect()
}

/// Body of the background thread of [`devices`]: enumerates then publishes the list in the cache.
fn refresh_devices() {
    let outputs = raw_outputs().unwrap_or_default();
    let inputs = match cpal::default_host().input_devices() {
        Ok(it) => it.map(|d| backend_device_name(&d)).collect(),
        Err(_) => Vec::new(),
    };
    let list = compose_list(name_outputs(&descriptions(&outputs)), inputs);
    publish_devices(list, outputs);
}

/// Like [`devices`], but waits up to `timeout` for a first enumeration when none is known yet (an
/// agent asking for the sources needs the real list, not the system output alone). Past the
/// delay, answers with what is known.
pub fn devices_wait(timeout: Duration) -> Vec<String> {
    let known = DEVICE_CACHE.lock().unwrap_or_else(|e| e.into_inner()).list.is_some();
    let first = devices();
    if known {
        return first;
    }
    poll_until(timeout, || DEVICE_CACHE.lock().unwrap_or_else(|e| e.into_inner()).list.clone()).unwrap_or(first)
}

/// Calls `probe` until it gives a value or `timeout` has elapsed. `probe` is called at least once.
fn poll_until<T>(timeout: Duration, mut probe: impl FnMut() -> Option<T>) -> Option<T> {
    const STEP: Duration = Duration::from_millis(20);
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(value) = probe() {
            return Some(value);
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return None;
        }
        thread::sleep(left.min(STEP));
    }
}

fn publish_devices(list: Vec<String>, outputs: Vec<(String, String)>) {
    let mut cache = DEVICE_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    cache.list = Some(list);
    cache.outputs = outputs;
    cache.updated_at = Some(Instant::now());
    cache.refreshing = false;
}

/// Display name ("output: <name>") of the source `name` saved in a project, for a legacy
/// monitor name ("xxx.monitor", "@DEFAULT_MONITOR@") of an output that [`devices`] offers.
/// `None` if this name designates no known output. A name that is already offered is not
/// translated here: it is up to the caller to recognize it.
pub fn display_name(name: &str) -> Option<String> {
    let cache = DEVICE_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    display_name_in(name, &cache.outputs)
}

/// Outputs of the machine, as `(capture source, description)`, in the order of their list.
/// Linux: the monitors of the PulseAudio / PipeWire sinks, sorted by source to stay stable.
/// Elsewhere: the cpal output devices, captured in loopback (source and description: their name).
#[cfg(target_os = "linux")]
fn raw_outputs() -> Result<Vec<(String, String)>, String> {
    let mut outputs = pulse::monitors()?;
    outputs.sort();
    Ok(outputs)
}

#[cfg(not(target_os = "linux"))]
fn raw_outputs() -> Result<Vec<(String, String)>, String> {
    let outputs = cpal::default_host()
        .output_devices()
        .map_err(|e| projekt_i18n::t!("audio.output.list_failed", e = e))?;
    Ok(outputs
        .map(|d| {
            let name = backend_device_name(&d);
            (name.clone(), name)
        })
        .collect())
}

fn backend_device_name(d: &cpal::Device) -> String {
    d.description()
        .map(|desc| desc.name().to_string())
        .unwrap_or_default()
}

/// Thread body: opens the stream, then analyzes the blocks until stopped.
/// Raw capture of a device (same names as [`shared`]): mono blocks of samples, as they arrive,
/// for a recording (`output.file`). The capture stops when the value is dropped.
pub struct RawCapture {
    _stream: Option<cpal::Stream>,
    blocks: mpsc::Receiver<Vec<f32>>,
    sample_rate: u32,
}

impl RawCapture {
    /// Opens `device` (empty: default input, [`SYSTEM_OUTPUT`]: the sound played by the machine).
    pub fn open(device: &str) -> Result<Self, String> {
        let shared = Arc::new(Shared::new());
        log::info!(target: TARGET, "raw audio capture requested: device={device:?}");
        let (stream, blocks, sample_rate) = open_source(device, &shared).inspect_err(|e| {
            log::error!(target: TARGET, "cannot open the raw capture of {device:?}: {e}");
        })?;
        if let Some(s) = stream.as_ref() {
            s.play().map_err(|e| projekt_i18n::t!("audio.stream.start_failed", e = e))?;
        }
        Ok(Self { _stream: stream, blocks, sample_rate })
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Mono samples received since the last call (never waits).
    pub fn take(&self) -> Vec<f32> {
        let mut out = Vec::new();
        while let Ok(b) = self.blocks.try_recv() {
            out.extend_from_slice(&b);
        }
        out
    }
}

fn run_capture(device: &str, shared: Arc<Shared>, stop: Arc<AtomicBool>) {
    let source = source_of(device);
    log::info!(target: TARGET, "audio source selected: device={device:?} kind={}", source_kind(&source));
    diagnostic::log_inventory();
    let (stream, rx, sample_rate) = match open_source(device, &shared) {
        Ok(open) => open,
        Err(e) => {
            log::error!(target: TARGET, "cannot open the audio source {device:?}: {e}");
            shared.signal_error(e);
            return;
        }
    };
    if let Some(stream) = stream.as_ref()
        && let Err(e) = stream.play()
    {
        log::error!(target: TARGET, "cannot start the audio stream of {device:?}: {e}");
        shared.signal_error(projekt_i18n::t!("audio.stream.start_failed", e = e));
        return;
    }
    shared.open.store(true, Ordering::Release);
    log::info!(target: TARGET, "audio stream open: device={device:?} sample_rate={sample_rate} Hz");
    let loopback = !matches!(source, Source::DefaultInput | Source::Input(_));
    let mut watch = LevelWatch::new(loopback, Instant::now());
    let mut analyzer = Analyzer::new(sample_rate);
    while !stop.load(Ordering::Acquire) {
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(block) => {
                watch.push(&block, Instant::now());
                if let Some(measure) = analyzer.push(&block) {
                    shared.publish(&Snapshot::from_measure(&measure));
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        for (level, text) in watch.tick(Instant::now(), shared.xruns.load(Ordering::Relaxed)) {
            log::log!(target: TARGET, level, "device={device:?} {text}");
        }
    }
    shared.open.store(false, Ordering::Release);
    log::info!(
        target: TARGET,
        "audio stream closed: device={device:?} xruns={}",
        shared.xruns.load(Ordering::Relaxed)
    );
    // `stream` is dropped here: the capture stops.
}

/// Kind of source, for the journal.
fn source_kind(source: &Source) -> &'static str {
    match source {
        Source::DefaultInput => "default input",
        Source::Input(_) => "input",
        Source::SystemOutput => "system output (loopback)",
        Source::Monitor(_) => "monitor (loopback)",
        Source::LoopbackOutput(_) => "output (loopback)",
    }
}

/// cpal stream (absent for a PulseAudio capture, which has its own thread), receiver of the
/// mono blocks, sample rate.
type Opening = (Option<cpal::Stream>, mpsc::Receiver<Vec<f32>>, u32);

fn open_source(device: &str, shared: &Arc<Shared>) -> Result<Opening, String> {
    match source_of(device) {
        Source::SystemOutput => open_system_output(shared),
        Source::Monitor(name) => open_pulse(&name, shared),
        Source::LoopbackOutput(name) => open_output(&name, shared),
        Source::DefaultInput => {
            let audio_device = cpal::default_host()
                .default_input_device()
                .ok_or_else(|| projekt_i18n::t!("audio.input.no_default"))?;
            let config = audio_device
                .default_input_config()
                .map_err(|e| projekt_i18n::t!("audio.input.config_failed", e = e))?;
            backend_stream(&audio_device, config, shared)
        }
        Source::Input(name) => {
            let audio_device = cpal::default_host()
                .input_devices()
                .map_err(|e| projekt_i18n::t!("audio.input.list_failed", e = e))?
                .find(|d| backend_device_name(d) == name)
                .ok_or_else(|| projekt_i18n::t!("audio.input.not_found", name = name))?;
            let config = audio_device
                .default_input_config()
                .map_err(|e| projekt_i18n::t!("audio.input.config_failed", e = e))?;
            backend_stream(&audio_device, config, shared)
        }
    }
}

/// Sound played by the machine. On Linux: the monitor of the default sink (PulseAudio / PipeWire).
#[cfg(target_os = "linux")]
fn open_system_output(shared: &Arc<Shared>) -> Result<Opening, String> {
    open_pulse(pulse::SYSTEM_MONITOR, shared)
}

/// Sound played by the machine. On Windows: WASAPI loopback of the default output, obtained by
/// opening an input stream on the output device (done by cpal).
#[cfg(not(target_os = "linux"))]
fn open_system_output(shared: &Arc<Shared>) -> Result<Opening, String> {
    let audio_device = cpal::default_host()
        .default_output_device()
        .ok_or_else(|| projekt_i18n::t!("audio.output.no_default"))?;
    let config = audio_device
        .default_output_config()
        .map_err(|e| projekt_i18n::t!("audio.output.config_failed", e = e))?;
    backend_stream(&audio_device, config, shared)
}

/// Specific output in loopback, designated by its display name (see [`name_outputs`]). On Linux:
/// the monitor of the matching sink.
#[cfg(target_os = "linux")]
fn open_output(name: &str, shared: &Arc<Shared>) -> Result<Opening, String> {
    let outputs = raw_outputs().map_err(|e| projekt_i18n::t!("audio.output.named_failed", name = name, e = e))?;
    let rank = output_index(name, &outputs)
        .ok_or_else(|| projekt_i18n::t!("audio.output.device_not_found", name = name))?;
    open_pulse(&outputs[rank].0, shared)
}

/// Specific output in loopback, designated by its display name (see [`name_outputs`]). On
/// Windows: cpal input stream built on the matching output device (WASAPI loopback).
#[cfg(not(target_os = "linux"))]
fn open_output(name: &str, shared: &Arc<Shared>) -> Result<Opening, String> {
    let audio_devices: Vec<cpal::Device> = cpal::default_host()
        .output_devices()
        .map_err(|e| projekt_i18n::t!("audio.output.list_failed", e = e))?
        .collect();
    let outputs: Vec<(String, String)> = audio_devices
        .iter()
        .map(|d| {
            let name = backend_device_name(d);
            (name.clone(), name)
        })
        .collect();
    let rank = output_index(name, &outputs)
        .ok_or_else(|| projekt_i18n::t!("audio.output.device_not_found", name = name))?;
    let audio_device = &audio_devices[rank];
    let config = audio_device
        .default_output_config()
        .map_err(|e| projekt_i18n::t!("audio.output.named_config_failed", name = name, e = e))?;
    backend_stream(audio_device, config, shared)
}

/// PulseAudio capture of a source (on Linux). A thread reads the stream and feeds the channel.
#[cfg(target_os = "linux")]
fn open_pulse(source: &str, shared: &Arc<Shared>) -> Result<Opening, String> {
    let stream = pulse::open(source)?;
    log::info!(
        target: TARGET,
        "opening PulseAudio source \"{source}\": {}",
        diagnostic::format_text(pulse::SAMPLE_RATE, 1, "F32")
    );
    let (tx, rx) = mpsc::sync_channel::<Vec<f32>>(BLOCKS_PENDING);
    let p = shared.clone();
    thread::Builder::new()
        .name("projekt-audio-pulse".into())
        .spawn(move || {
            if let Err(e) = pulse::read_stream(stream, tx) {
                p.signal_error(e);
            }
        })
        .map_err(|e| projekt_i18n::t!("audio.capture.thread_failed", e = e))?;
    Ok((None, rx, pulse::SAMPLE_RATE))
}

#[cfg(not(target_os = "linux"))]
fn open_pulse(source: &str, _partage: &Arc<Shared>) -> Result<Opening, String> {
    Err(projekt_i18n::t!("audio.pulse.linux_only", source = source))
}

/// cpal stream on `audio_device` (input, or output for the loopback), with the given configuration.
fn backend_stream(
    audio_device: &cpal::Device,
    config: cpal::SupportedStreamConfig,
    shared: &Arc<Shared>,
) -> Result<Opening, String> {
    let sample_rate = config.sample_rate();
    let channels = usize::from(config.channels()).max(1);
    let format = config.sample_format();
    log::info!(
        target: TARGET,
        "opening device \"{}\": {}",
        backend_device_name(audio_device),
        diagnostic::format_text(sample_rate, config.channels(), &format!("{format:?}"))
    );
    let config: cpal::StreamConfig = config.into();
    let (tx, rx) = mpsc::sync_channel::<Vec<f32>>(BLOCKS_PENDING);
    let stream = match format {
        SampleFormat::F32 => build_stream::<f32>(audio_device, &config, channels, tx, shared.clone()),
        SampleFormat::I16 => build_stream::<i16>(audio_device, &config, channels, tx, shared.clone()),
        SampleFormat::U16 => build_stream::<u16>(audio_device, &config, channels, tx, shared.clone()),
        SampleFormat::I32 => build_stream::<i32>(audio_device, &config, channels, tx, shared.clone()),
        other => Err(projekt_i18n::t!("audio.sample_format_unsupported", other = format!("{other:?}"))),
    }?;
    Ok((Some(stream), rx, sample_rate))
}

fn build_stream<T>(
    audio_device: &cpal::Device,
    config: &cpal::StreamConfig,
    channels: usize,
    tx: SyncSender<Vec<f32>>,
    shared: Arc<Shared>,
) -> Result<cpal::Stream, String>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    // These two closures are called by cpal; they never wait.
    let data = move |block: &[T], _: &cpal::InputCallbackInfo| {
        let mono: Vec<f32> = block
            .chunks(channels)
            .map(|c| c.iter().map(|&s| f32::from_sample(s)).sum::<f32>() / c.len() as f32)
            .collect();
        // Channel full: the block is dropped rather than waiting for the analysis.
        let _ = tx.try_send(mono);
    };
    let error = move |e: cpal::Error| shared.stream_error(&e, || projekt_i18n::t!("audio.stream.interrupted", e = e));
    audio_device
        .build_input_stream(config.clone(), data, error, None)
        .map_err(|e| projekt_i18n::t!("audio.stream.open_failed", e = e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wait_for_a_first_enumeration_is_bounded() {
        let start = Instant::now();
        assert_eq!(poll_until(Duration::from_secs(60), || Some(1)), Some(1), "a known value is not waited for");
        assert!(start.elapsed() < Duration::from_secs(30));
        let mut calls = 0;
        let late = poll_until(Duration::from_secs(60), || {
            calls += 1;
            (calls == 3).then_some(calls)
        });
        assert_eq!(late, Some(3));
        let start = Instant::now();
        assert_eq!(poll_until(Duration::from_millis(50), || None::<()>), None);
        assert!(start.elapsed() >= Duration::from_millis(50));
        assert_eq!(poll_until(Duration::ZERO, || None::<()>), None);
    }

    #[test]
    fn shared_publishes_and_reads_without_lock() {
        let p = Shared::new();
        let i = Snapshot {
            bass: 0.5,
            level: 0.25,
            treble_attack: 1.0,
            ..Default::default()
        };
        p.publish(&i);
        assert_eq!(p.read(), i);
    }

    #[test]
    fn devices_answers_immediately_even_if_enumeration_is_slow() {
        // The enumeration runs in a background thread: the first call does not wait for it and
        // offers the system output, even if PulseAudio does not answer.
        let started = Instant::now();
        let list = devices();
        assert!(started.elapsed() < Duration::from_secs(2), "appel bloquant");
        assert_eq!(list.first().map(String::as_str), Some(SYSTEM_OUTPUT));
        // Second immediate call: the cached list is served, without a new enumeration.
        let started = Instant::now();
        assert!(!devices().is_empty());
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn device_name_designates_its_source() {
        assert_eq!(source_of(""), Source::DefaultInput);
        assert_eq!(source_of(SYSTEM_OUTPUT), Source::SystemOutput);
        assert_eq!(
            source_of("alsa_output.pci-0000_00_1f.3.hdmi-stereo.monitor"),
            Source::Monitor("alsa_output.pci-0000_00_1f.3.hdmi-stereo.monitor".into())
        );
        assert_eq!(
            source_of("output: Speakers (BEHRINGER UMC 404HD 192k)"),
            Source::LoopbackOutput("Speakers (BEHRINGER UMC 404HD 192k)".into())
        );
        assert_eq!(
            source_of("Microphone (USB)"),
            Source::Input("Microphone (USB)".into())
        );
    }

    #[test]
    fn list_starts_with_the_system_output_without_duplicates() {
        let list = compose_list(
            vec!["HDMI".into(), "Speakers".into()],
            vec!["Micro".into(), "Carte".into(), "Micro".into()],
        );
        assert_eq!(
            list,
            [SYSTEM_OUTPUT, "output: HDMI", "output: Speakers", "Micro", "Carte"]
        );
        assert_eq!(compose_list(vec![], vec![]), [SYSTEM_OUTPUT]);
    }

    #[test]
    fn outputs_with_the_same_description_stay_distinct() {
        // Two identical cards: the second keeps its rank, with a stable suffix.
        let names = name_outputs(&["HDMI".into(), "Speakers".into(), "HDMI".into(), "HDMI".into()]);
        assert_eq!(names, ["HDMI", "Speakers", "HDMI (2)", "HDMI (3)"]);
        let list = compose_list(names, vec![]);
        assert_eq!(
            list,
            [
                SYSTEM_OUTPUT,
                "output: HDMI",
                "output: Speakers",
                "output: HDMI (2)",
                "output: HDMI (3)"
            ]
        );
        // A suffix already taken by a real description is not reused.
        assert_eq!(name_outputs(&["X (2)".into(), "X".into(), "X".into()]), ["X (2)", "X", "X (3)"]);
    }

    #[test]
    fn each_output_with_the_same_description_resolves_its_own_sink() {
        let outputs = vec![
            ("alsa_output.hdmi-a.monitor".to_string(), "HDMI".to_string()),
            ("alsa_output.usb.monitor".to_string(), "Carte USB".to_string()),
            ("alsa_output.hdmi-b.monitor".to_string(), "HDMI".to_string()),
        ];
        assert_eq!(output_index("HDMI", &outputs), Some(0));
        assert_eq!(output_index("HDMI (2)", &outputs), Some(2));
        assert_eq!(output_index("Carte USB", &outputs), Some(1));
        assert_eq!(output_index("HDMI (3)", &outputs), None);
        // The display name of a legacy monitor points to the right rank.
        assert_eq!(
            display_name_in("alsa_output.hdmi-b.monitor", &outputs).as_deref(),
            Some("output: HDMI (2)")
        );
    }

    #[test]
    fn unknown_device_signals_an_error_and_returns_zeros() {
        let input = shared("projekt-test-introuvable-42");
        // The thread fails fast; wait briefly for its verdict.
        for _ in 0..100 {
            if input.error().is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(!input.is_open());
        assert_eq!(input.snapshot(), Snapshot::default());
    }

    #[test]
    fn device_kinds() {
        assert_eq!(kind_of(SYSTEM_OUTPUT), DeviceKind::SystemOutput);
        assert_eq!(kind_of("output: HDMI"), DeviceKind::LoopbackOutput);
        assert_eq!(kind_of("x.monitor"), DeviceKind::LoopbackOutput);
        assert_eq!(kind_of("@DEFAULT_MONITOR@"), DeviceKind::LoopbackOutput);
        assert_eq!(kind_of("Micro"), DeviceKind::Input);
        assert_eq!(kind_of(""), DeviceKind::Input);
    }

    #[test]
    fn legacy_monitor_name_stays_recognized_and_shows_its_output() {
        let outputs = vec![
            ("alsa_output.hdmi.monitor".to_string(), "HDMI".to_string()),
            ("alsa_output.usb.monitor".to_string(), "Carte USB".to_string()),
        ];
        // A legacy name is still captured by its source, and displays like the list entry.
        assert_eq!(
            source_of("alsa_output.usb.monitor"),
            Source::Monitor("alsa_output.usb.monitor".into())
        );
        assert_eq!(
            display_name_in("alsa_output.usb.monitor", &outputs).as_deref(),
            Some("output: Carte USB")
        );
        assert_eq!(
            display_name_in("alsa_output.hdmi.monitor", &outputs).as_deref(),
            Some("output: HDMI")
        );
        // The legacy system output is the same as the system output.
        assert_eq!(display_name_in("@DEFAULT_MONITOR@", &outputs).as_deref(), Some(SYSTEM_OUTPUT));
        // An unplugged output is not resolved: it stays "unavailable" on the interface side.
        assert_eq!(display_name_in("alsa_output.absent.monitor", &outputs), None);
        assert_eq!(display_name_in("Débranchée", &outputs), None);
    }

    #[test]
    fn missing_output_gives_a_readable_error() {
        let input = shared("output: projekt-test-absente-42");
        for _ in 0..300 {
            if input.error().is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(!input.is_open());
        assert!(input.error().is_some());
    }

    #[test]
    fn an_xrun_is_counted_and_does_not_close_the_stream() {
        let shared = Shared::new();
        shared.open.store(true, Ordering::Release);
        for _ in 0..3 {
            shared.stream_error(&cpal::Error::new(cpal::ErrorKind::Xrun), || panic!("an xrun is not fatal"));
        }
        assert!(shared.open.load(Ordering::Acquire));
        assert!(shared.error.lock().unwrap().is_none());
        assert_eq!(shared.xruns.load(Ordering::Relaxed), 3);
    }

    #[test]
    fn a_device_not_available_error_closes_the_stream() {
        let shared = Shared::new();
        shared.open.store(true, Ordering::Release);
        shared.stream_error(&cpal::Error::new(cpal::ErrorKind::DeviceNotAvailable), || "device lost".into());
        assert!(!shared.open.load(Ordering::Acquire));
        assert_eq!(shared.error.lock().unwrap().as_deref(), Some("device lost"));
        assert_eq!(shared.xruns.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn only_transient_kinds_keep_the_stream_open() {
        use cpal::ErrorKind::*;
        for kind in [Xrun, DeviceChanged, RealtimeDenied] {
            assert!(is_transient(kind), "{kind:?}");
        }
        for kind in [DeviceNotAvailable, HostUnavailable, StreamInvalidated, PermissionDenied, BackendError, Other] {
            assert!(!is_transient(kind), "{kind:?}");
        }
    }
}
