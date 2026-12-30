//! `channels.leap_motion`: hands tracked by an Ultraleap device through LeapC (Gemini 5.x
//! service), as the shared hand channels and skeleton of [`crate::hands`].
//!
//! LeapC is loaded at run time ([`crate::leapc`]). A background thread owns the connection: it
//! polls it, keeps the status (library missing, service not reachable, no device, streaming)
//! and publishes the latest tracking frame, joints in device millimetres, in a shared slot. The
//! render thread reads that slot with `try_lock` (it never waits) and converts the frame with
//! the parameters of the moment: device orientation and interaction volume (millimetres, in the
//! device frame, stretched to the raw unit cube of [`crate::hands`]). Whatever fails is tried
//! again every [`RETRY`].
//!
//! Orientation: on the desk (sensor up), hanging above the hands (sensor down, Ultraleap
//! "screen top" optimization) or standing in front of the performer (sensor facing them,
//! Ultraleap "head mounted" optimization), set with `LeapSetPolicyFlags` (and
//! `LeapSetTrackingMode` when the service has it). LeapC reports positions in the device frame
//! (x right, y out of the sensor, z toward the cable side facing the user on a desk); the
//! orientation tells how that frame sits in the room.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::hands::{FINGER_JOINTS, Hand, HandFrame, HandSource, HandSourceNode, Handedness, JOINTS, MAX_HANDS, joint};
use crate::leapc::{self, LeapConnection, LeapConnectionMessage, LeapDeviceEvent, LeapHand, LeapTrackingEvent, Library, event, policy, tracking_mode};
use crate::{Context, operator};

/// Delay between two attempts (library, connection to the service).
pub const RETRY: Duration = Duration::from_secs(2);
/// Timeout of one `LeapPollConnection`, milliseconds (also the pace of the stop checks).
const POLL_TIMEOUT_MS: u32 = 200;
/// Without tracking frames for this long, the device no longer counts as streaming.
const STREAM_TIMEOUT: Duration = Duration::from_secs(1);

type V3 = [f32; 3];

/// How the device sits (`orientation` parameter).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Orientation {
    /// On the desk, sensor facing up.
    #[default]
    Desk,
    /// Above the hands, sensor facing down.
    Hanging,
    /// Standing in front of the performer, sensor facing them.
    FacingUser,
}

impl Orientation {
    pub fn from_param(v: i32) -> Self {
        match v {
            1 => Self::Hanging,
            2 => Self::FacingUser,
            _ => Self::Desk,
        }
    }

    /// Policy flags `(set, clear)` for `LeapSetPolicyFlags`.
    pub fn policy_flags(self) -> (u64, u64) {
        let both = policy::OPTIMIZE_HMD | policy::OPTIMIZE_SCREENTOP;
        match self {
            Self::Desk => (0, both),
            Self::Hanging => (policy::OPTIMIZE_SCREENTOP, policy::OPTIMIZE_HMD),
            Self::FacingUser => (policy::OPTIMIZE_HMD, policy::OPTIMIZE_SCREENTOP),
        }
    }

    fn tracking_mode(self) -> u32 {
        match self {
            Self::Desk => tracking_mode::DESKTOP,
            Self::Hanging => tracking_mode::SCREENTOP,
            Self::FacingUser => tracking_mode::HMD,
        }
    }
}

/// Interaction volume in the device frame, millimetres (`leap_volume_min` / `_max`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LeapVolume {
    pub min: V3,
    pub max: V3,
}

impl Default for LeapVolume {
    /// Comfortable volume above a desk device: 40 cm wide, 8 to 45 cm high, 30 cm deep.
    fn default() -> Self {
        Self { min: [-200.0, 80.0, -150.0], max: [200.0, 450.0, 150.0] }
    }
}

impl LeapVolume {
    /// Point of the device frame (millimetres) in the raw unit cube of [`crate::hands`]: the
    /// volume is stretched to 0..1 on each axis (not clamped), then turned according to the
    /// orientation into x right, y up, z from the screen (0) toward the performer (1).
    pub fn raw_point(&self, p: V3, orientation: Orientation) -> V3 {
        let n: V3 = std::array::from_fn(|i| {
            let extent = self.max[i] - self.min[i];
            let extent = if extent.abs() < 1e-3 { 1e-3 } else { extent };
            (p[i] - self.min[i]) / extent
        });
        match orientation {
            // Device y is up, device z points toward the performer.
            Orientation::Desk => n,
            // Turned upside down around its long axis: y down, z toward the screen.
            Orientation::Hanging => [n[0], 1.0 - n[1], 1.0 - n[2]],
            // Tipped up around its long axis: y toward the performer, z down.
            Orientation::FacingUser => [n[0], 1.0 - n[2], n[1]],
        }
    }
}

/// A hand of a tracking frame, joints in device millimetres ([`joint`] order).
#[derive(Debug, Clone, PartialEq)]
pub struct LeapHandJoints {
    pub handedness: Handedness,
    pub confidence: f32,
    pub joints: [V3; JOINTS],
}

/// A tracking frame, as published by the polling thread.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LeapFrame {
    /// Microseconds, LeapC clock.
    pub timestamp: i64,
    pub hands: Vec<LeapHandJoints>,
}

fn v(p: leapc::LeapVector) -> V3 {
    [p.x, p.y, p.z]
}

/// The 21 joints of a LeapC hand, in device millimetres. Each digit gives its four joints from
/// its bones: base of the proximal bone, base of the intermediate one, base and tip of the
/// distal one. For the thumb, whose LeapC metacarpal has a zero length, that is the CMC, MCP,
/// IP and tip; for the fingers, the MCP, PIP, DIP and tip. The wrist is the end of the arm
/// (the base of the middle metacarpal when the arm is missing).
pub fn hand_joints(h: &LeapHand) -> LeapHandJoints {
    let mut joints = [[0.0f32; 3]; JOINTS];
    for (f, digit) in h.digits.iter().enumerate() {
        let b = &digit.bones;
        let points = [b[1].prev_joint, b[2].prev_joint, b[3].prev_joint, b[3].next_joint];
        for (k, p) in points.into_iter().enumerate() {
            joints[FINGER_JOINTS[f][k]] = v(p);
        }
    }
    let arm_missing = h.arm.prev_joint == h.arm.next_joint;
    joints[joint::WRIST] = if arm_missing { v(h.digits[2].bones[0].prev_joint) } else { v(h.arm.next_joint) };
    LeapHandJoints {
        handedness: if h.type_ == leapc::HAND_LEFT { Handedness::Left } else { Handedness::Right },
        confidence: h.confidence,
        joints,
    }
}

/// A tracking event as a [`LeapFrame`].
///
/// # Safety
/// `e.p_hands` must point to `e.n_hands` valid hands (or be null), as LeapC gives them, for the
/// duration of the call.
pub unsafe fn tracking_frame(e: &LeapTrackingEvent) -> LeapFrame {
    let hands = if e.p_hands.is_null() || e.n_hands == 0 {
        &[][..]
    } else {
        // SAFETY: guaranteed by the caller.
        unsafe { std::slice::from_raw_parts(e.p_hands, e.n_hands as usize) }
    };
    LeapFrame { timestamp: e.info.timestamp, hands: hands.iter().map(hand_joints).collect() }
}

/// A [`LeapFrame`] in the raw unit cube of [`crate::hands`] (timestamp in seconds).
pub fn hand_frame(f: &LeapFrame, volume: &LeapVolume, orientation: Orientation) -> HandFrame {
    let mut out = HandFrame::new(f.timestamp as f64 * 1e-6);
    for h in f.hands.iter().take(MAX_HANDS) {
        let joints = h.joints.map(|p| volume.raw_point(p, orientation));
        out.push(Hand::from_joints(h.handedness, h.confidence, joints));
    }
    out
}

/// What the node knows of the device.
#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Starting,
    /// LeapC not found: the text says what to install.
    LibraryMissing(String),
    /// A LeapC call failed.
    Failed(String),
    /// LeapC loaded, the hand tracking service does not answer.
    NoService,
    /// Service reached, no device plugged.
    NoDevice,
    /// A device is plugged but sends no frames (paused, starting...).
    DeviceIdle,
    Streaming { fps: f32 },
}

impl Status {
    pub fn text(&self) -> String {
        match self {
            Self::Starting => projekt_i18n::t!("node.channels.leap_motion.status.starting"),
            Self::LibraryMissing(e) | Self::Failed(e) => e.clone(),
            Self::NoService => projekt_i18n::t!("node.channels.leap_motion.status.no_service"),
            Self::NoDevice => projekt_i18n::t!("node.channels.leap_motion.status.no_device"),
            Self::DeviceIdle => projekt_i18n::t!("node.channels.leap_motion.status.idle"),
            Self::Streaming { fps } => projekt_i18n::t!("node.channels.leap_motion.status.streaming", fps = format!("{fps:.0}")),
        }
    }
}

/// Slot shared by the polling thread and the node.
#[derive(Debug)]
struct Shared {
    status: Status,
    /// Newest frame not yet taken by the node.
    frame: Option<LeapFrame>,
    /// Orientation wanted by the node.
    orientation: Orientation,
}

/// LeapC of the process, once loaded (kept for the life of the process, like the threads that
/// use it).
fn library() -> Result<&'static Library, String> {
    static LIB: Mutex<Option<&'static Library>> = Mutex::new(None);
    let mut slot = LIB.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(lib) = *slot {
        return Ok(lib);
    }
    let lib: &'static Library = Box::leak(Box::new(leapc::load_from(&leapc::candidates())?));
    *slot = Some(lib);
    Ok(lib)
}

/// Sleeps `d`, by short steps; false if `stop` was raised meanwhile.
fn wait(d: Duration, stop: &AtomicBool) -> bool {
    let end = Instant::now() + d;
    while Instant::now() < end {
        if stop.load(Ordering::Relaxed) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50).min(end.saturating_duration_since(Instant::now())));
    }
    !stop.load(Ordering::Relaxed)
}

fn set_status(shared: &Mutex<Shared>, status: Status) {
    if let Ok(mut s) = shared.lock() {
        s.status = status;
    }
}

/// Body of the polling thread: until `stop`, load LeapC, open a connection and poll it.
fn run(shared: Arc<Mutex<Shared>>, stop: Arc<AtomicBool>) {
    while !stop.load(Ordering::Relaxed) {
        let lib = match library() {
            Ok(lib) => lib,
            Err(e) => {
                set_status(&shared, Status::LibraryMissing(e));
                wait(RETRY, &stop);
                continue;
            }
        };
        let mut connection: LeapConnection = std::ptr::null_mut();
        // SAFETY: a null configuration is allowed; `connection` receives the handle.
        let rs = unsafe { (lib.create_connection)(std::ptr::null(), &mut connection) };
        if rs != leapc::RS_SUCCESS || connection.is_null() {
            set_status(&shared, Status::Failed(projekt_i18n::t!("node.channels.leap_motion.error.call", name = "LeapCreateConnection", code = format!("{rs:#010x}"))));
            wait(RETRY, &stop);
            continue;
        }
        // SAFETY: `connection` was just created.
        let rs = unsafe { (lib.open_connection)(connection) };
        if rs == leapc::RS_SUCCESS {
            session(lib, connection, &shared, &stop);
        } else {
            set_status(&shared, Status::Failed(projekt_i18n::t!("node.channels.leap_motion.error.call", name = "LeapOpenConnection", code = format!("{rs:#010x}"))));
        }
        // SAFETY: the connection is not used after this.
        unsafe {
            (lib.close_connection)(connection);
            (lib.destroy_connection)(connection);
        }
        wait(Duration::from_millis(100), &stop);
    }
}

/// Polls an open connection until `stop`, or until the service has not answered for
/// [`RETRY`] (the caller then opens a new connection).
fn session(lib: &Library, connection: LeapConnection, shared: &Mutex<Shared>, stop: &AtomicBool) {
    let opened = Instant::now();
    let mut connected = false;
    let mut devices: Vec<u32> = Vec::new();
    let mut applied: Option<Orientation> = None;
    let mut last_frame: Option<Instant> = None;
    let mut fps = 0.0f32;
    while !stop.load(Ordering::Relaxed) {
        let wanted = shared.lock().map(|s| s.orientation).unwrap_or_default();
        if connected && applied != Some(wanted) {
            let (set, clear) = wanted.policy_flags();
            // SAFETY: open connection; flags of `LeapC.h`.
            unsafe {
                (lib.set_policy_flags)(connection, set, clear);
                if let Some(mode) = lib.set_tracking_mode {
                    mode(connection, wanted.tracking_mode());
                }
            }
            applied = Some(wanted);
        }
        let mut msg = LeapConnectionMessage::default();
        let polled = Instant::now();
        // SAFETY: open connection, `msg` is a valid message to fill.
        let rs = unsafe { (lib.poll_connection)(connection, POLL_TIMEOUT_MS, &mut msg) };
        if rs == leapc::RS_SUCCESS {
            match msg.type_ {
                event::CONNECTION => connected = true,
                event::CONNECTION_LOST => {
                    connected = false;
                    applied = None;
                    devices.clear();
                }
                event::DEVICE if !msg.event.is_null() => {
                    // SAFETY: a device event carries a `LEAP_DEVICE_EVENT`.
                    let id = unsafe { (*msg.event.cast::<LeapDeviceEvent>()).device.id };
                    if !devices.contains(&id) {
                        devices.push(id);
                    }
                }
                event::DEVICE_LOST if !msg.event.is_null() => {
                    // SAFETY: a device lost event carries a `LEAP_DEVICE_EVENT`.
                    let id = unsafe { (*msg.event.cast::<LeapDeviceEvent>()).device.id };
                    devices.retain(|d| *d != id);
                    last_frame = None;
                }
                event::TRACKING if !msg.event.is_null() => {
                    // SAFETY: a tracking event carries a `LEAP_TRACKING_EVENT`, valid until
                    // the next poll.
                    let e = unsafe { &*msg.event.cast::<LeapTrackingEvent>() };
                    // SAFETY: as given by LeapC.
                    let frame = unsafe { tracking_frame(e) };
                    connected = true;
                    fps = e.framerate;
                    last_frame = Some(Instant::now());
                    let device_id = msg.device_id;
                    if !devices.contains(&device_id) && devices.is_empty() {
                        devices.push(device_id);
                    }
                    if let Ok(mut s) = shared.lock() {
                        s.frame = Some(frame);
                    }
                }
                _ => {}
            }
        } else if polled.elapsed() < Duration::from_millis(5) {
            // Not connected yet: LeapC answers at once, do not spin.
            wait(Duration::from_millis(50), stop);
        }
        let streaming = last_frame.is_some_and(|t| t.elapsed() < STREAM_TIMEOUT);
        let status = if streaming {
            Status::Streaming { fps }
        } else if !connected {
            Status::NoService
        } else if devices.is_empty() {
            Status::NoDevice
        } else {
            Status::DeviceIdle
        };
        set_status(shared, status);
        if !connected && opened.elapsed() >= RETRY && rs != leapc::RS_SUCCESS {
            return;
        }
    }
}

/// The polling thread of a node; stopped (without waiting) when dropped.
struct Worker {
    shared: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
}

impl Worker {
    fn start() -> Self {
        let shared = Arc::new(Mutex::new(Shared { status: Status::Starting, frame: None, orientation: Orientation::Desk }));
        let stop = Arc::new(AtomicBool::new(false));
        let (s, st) = (shared.clone(), stop.clone());
        let spawned = std::thread::Builder::new().name("projekt-leapc".into()).spawn(move || run(s, st));
        if let Err(e) = spawned
            && let Ok(mut s) = shared.lock()
        {
            s.status = Status::Failed(projekt_i18n::t!("node.channels.leap_motion.error.thread", e = e));
        }
        Self { shared, stop }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// The LeapC hand source.
#[derive(Default)]
pub struct LeapSource {
    worker: Option<Worker>,
    status: Option<Status>,
    /// Timestamp of the last frame received, seconds (for the empty frames).
    last_timestamp: f64,
}

impl HandSource for LeapSource {
    fn poll(&mut self, ctx: &mut Context<'_>) -> Result<Option<HandFrame>, String> {
        let orientation = Orientation::from_param(ctx.params.int("orientation"));
        let volume = LeapVolume { min: ctx.params.vec3("leap_volume_min"), max: ctx.params.vec3("leap_volume_max") };
        let worker = self.worker.get_or_insert_with(Worker::start);
        let Ok(mut shared) = worker.shared.try_lock() else { return Ok(None) };
        shared.orientation = orientation;
        let frame = shared.frame.take();
        let status = shared.status.clone();
        drop(shared);
        let streaming = matches!(status, Status::Streaming { .. });
        self.status = Some(status);
        if let Some(f) = frame {
            let out = hand_frame(&f, &volume, orientation);
            self.last_timestamp = out.timestamp;
            return Ok(Some(out));
        }
        // Without a device, the hands leave (frames without hands).
        Ok(if streaming { None } else { Some(HandFrame::new(self.last_timestamp)) })
    }

    fn info(&self) -> Option<String> {
        self.status.as_ref().map(Status::text)
    }

    fn stop(&mut self) {
        self.worker = None;
        self.status = None;
    }
}

operator!("channels.leap_motion", HandSourceNode<LeapSource>);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::leapc::{LeapBone, LeapDigit, LeapVector};

    fn vec(p: V3) -> LeapVector {
        LeapVector { x: p[0], y: p[1], z: p[2] }
    }

    fn bone(a: V3, b: V3) -> LeapBone {
        LeapBone { prev_joint: vec(a), next_joint: vec(b), ..LeapBone::default() }
    }

    /// A right hand above a desk device, fingers pointing away from the performer (-z), palm
    /// down: an open hand, 25 cm above the sensor.
    fn synthetic_hand() -> LeapHand {
        let mut h = LeapHand { type_: leapc::HAND_RIGHT, confidence: 0.9, ..LeapHand::default() };
        let y = 250.0;
        h.arm = bone([0.0, y, 250.0], [0.0, y, 60.0]);
        // Digits: x of the knuckle, base of the metacarpal.
        for (f, x) in [-60.0f32, -35.0, -10.0, 15.0, 38.0].iter().enumerate() {
            let base = [x * 0.5, y, 60.0];
            let knuckle = if f == 0 { base } else { [*x, y, -10.0] };
            let mut pts = vec![base, knuckle];
            for k in 1..=3 {
                pts.push([*x, y, knuckle[2] - 25.0 * k as f32]);
            }
            if f == 0 {
                // Thumb: zero length metacarpal, then CMC to MCP to IP to tip, outward.
                pts = vec![base, base, [-50.0, y, 30.0], [-65.0, y, 5.0], [-75.0, y, -15.0]];
            }
            let mut d = LeapDigit { finger_id: f as i32, ..LeapDigit::default() };
            for b in 0..4 {
                d.bones[b] = bone(pts[b], pts[b + 1]);
            }
            h.digits[f] = d;
        }
        h
    }

    #[test]
    fn leap_hand_converts_to_the_21_joints() {
        let h = synthetic_hand();
        let j = hand_joints(&h);
        assert_eq!(j.handedness, Handedness::Right);
        assert_eq!(j.joints[joint::WRIST], [0.0, 250.0, 60.0]);
        assert_eq!(j.joints[joint::THUMB_CMC], v(h.digits[0].bones[1].prev_joint));
        assert_eq!(j.joints[joint::THUMB_MCP], [-50.0, 250.0, 30.0]);
        assert_eq!(j.joints[joint::THUMB_TIP], [-75.0, 250.0, -15.0]);
        assert_eq!(j.joints[joint::INDEX_MCP], [-35.0, 250.0, -10.0]);
        assert_eq!(j.joints[joint::INDEX_TIP], [-35.0, 250.0, -85.0]);
        assert_eq!(j.joints[joint::PINKY_DIP], [38.0, 250.0, -60.0]);

        let leap = LeapFrame { timestamp: 2_500_000, hands: vec![j] };
        let frame = hand_frame(&leap, &LeapVolume::default(), Orientation::Desk);
        assert_eq!(frame.timestamp, 2.5);
        assert_eq!(frame.hands.len(), 1);
        let hand = &frame.hands[0];
        assert_eq!(hand.confidence, 0.9);
        // Wrist: centered in x, (250 - 80) / 370 high, (60 + 150) / 300 deep.
        let w = hand.joints[joint::WRIST];
        assert!((w[0] - 0.5).abs() < 1e-5 && (w[1] - 170.0 / 370.0).abs() < 1e-5 && (w[2] - 0.7).abs() < 1e-5, "{w:?}");
        // Fingers point toward the screen (z decreasing), the palm faces down.
        assert!(hand.direction[2] < -0.99, "{:?}", hand.direction);
        assert!(hand.normal[1] < -0.9, "palm down: {:?}", hand.normal);
        let m = crate::hands::measure(hand);
        assert!(m.fist < 0.1 && m.openness > 0.5, "open hand {m:?}");
    }

    #[test]
    fn leap_orientations_turn_the_device_frame() {
        let vol = LeapVolume { min: [-100.0, 0.0, -100.0], max: [100.0, 200.0, 100.0] };
        let p = [100.0, 50.0, -100.0];
        assert_eq!(vol.raw_point(p, Orientation::Desk), [1.0, 0.25, 0.0]);
        // Hanging: far below the sensor is low, device z points to the screen.
        assert_eq!(vol.raw_point(p, Orientation::Hanging), [1.0, 0.75, 1.0]);
        // Facing the user: distance from the sensor goes toward the performer.
        assert_eq!(vol.raw_point(p, Orientation::FacingUser), [1.0, 1.0, 0.25]);
        assert_eq!(Orientation::from_param(1), Orientation::Hanging);
        assert_eq!(Orientation::from_param(9), Orientation::Desk);
        assert_eq!(Orientation::Hanging.policy_flags(), (policy::OPTIMIZE_SCREENTOP, policy::OPTIMIZE_HMD));
        assert_eq!(Orientation::Desk.policy_flags().0, 0);
    }

    #[test]
    fn leap_tracking_event_with_no_hand_pointer_is_empty() {
        let e = LeapTrackingEvent {
            info: leapc::LeapFrameHeader { reserved: std::ptr::null_mut(), frame_id: 1, timestamp: 10 },
            tracking_frame_id: 1,
            n_hands: 2,
            p_hands: std::ptr::null(),
            framerate: 90.0,
        };
        // SAFETY: a null pointer is handled.
        assert!(unsafe { tracking_frame(&e) }.hands.is_empty());
        let hands = [synthetic_hand(), LeapHand { type_: leapc::HAND_LEFT, ..synthetic_hand() }];
        let e = LeapTrackingEvent { n_hands: 2, p_hands: hands.as_ptr(), ..e };
        // SAFETY: two valid hands.
        let f = unsafe { tracking_frame(&e) };
        assert_eq!(f.hands.len(), 2);
        assert_eq!(f.hands[1].handedness, Handedness::Left);
    }

    #[test]
    fn leap_statuses_are_clear() {
        let missing = leapc::load_from(&[std::path::PathBuf::from("/nonexistent/projekt/libLeapC.so")]).err().expect("no library there");
        let text = Status::LibraryMissing(missing).text();
        assert!(text.contains("Ultraleap Hand Tracking") && text.contains("Gemini 5"), "{text}");
        for s in [Status::Starting, Status::NoService, Status::NoDevice, Status::DeviceIdle, Status::Streaming { fps: 89.6 }] {
            let t = s.text();
            assert!(!t.is_empty() && !t.starts_with("node."), "{s:?}: {t}");
        }
        assert!(Status::Streaming { fps: 89.6 }.text().contains("90"));
    }

    #[test]
    fn leap_source_without_device_sends_empty_frames() {
        let mut s = LeapSource { status: Some(Status::NoDevice), ..LeapSource::default() };
        assert!(s.info().is_some_and(|t| !t.is_empty()));
        s.stop();
        assert!(s.info().is_none() && s.worker.is_none());
    }

    /// Demo mode through the registered definition: synthetic hands, no device opened.
    #[test]
    fn leap_demo_mode_publishes_hands_without_hardware() {
        use crate::Operator;
        use crate::hands::HandSourceNode;
        use projekt_graph::{NodeId, ParamValue, TextureFormat, hands::param};
        let Some(e) = crate::tests::engine() else { return };
        let (device, queue) = (e.device(), e.queue());
        let def = projekt_graph::registry().get("channels.leap_motion").expect("registered").clone();
        let mut node = projekt_graph::Node {
            id: NodeId(1),
            kind: def.id.clone(),
            name: String::new(),
            position: [0.0; 2],
            params: Default::default(),
            bindings: Default::default(),
            expressions: Default::default(),
            parent: None,
            exposed: Default::default(),
            size: None,
        };
        node.params.insert(param::DEMO.to_string(), ParamValue::Bool(true));
        let output = crate::create_texture(device, 64, 48, TextureFormat::Rgba8, "test.leap");
        let mut resources = crate::operator::Resources::new(device);
        let (inputs, states, pending) = (Default::default(), Default::default(), Default::default());
        let mut op = HandSourceNode::<LeapSource>::default();
        let mut enc = device.create_command_encoder(&Default::default());
        let result = {
            let mut ctx = Context {
                device,
                queue,
                encoder: &mut enc,
                node: node.id,
                params: crate::Params::new(&node, Some(&def)),
                time: 1.0,
                dt: 1.0 / 60.0,
                output: Some(&output),
                project_resolution: [64, 48],
                project_folder: None,
                ableton: None,
                inputs: &inputs,
                states: &states,
                pending: &pending,
                resources: &mut resources,
                preview_watched: true,
            };
            op.evaluate(&mut ctx).expect("evaluate")
        };
        queue.submit(Some(enc.finish()));
        let crate::OpResult::ChannelsAndImage(channels) = result else { panic!("{result:?}") };
        let value = |n: &str| channels.iter().find(|(c, _)| c == n).map(|(_, v)| *v);
        assert_eq!(value("l_presence"), Some(1.0));
        assert_eq!(value("hands_count"), Some(2.0));
        assert_eq!(channels.len(), projekt_graph::hands::channel_names().len());
        assert!(op.source.worker.is_none(), "no device opened in demo mode");
        assert_eq!(op.secondary_textures().len(), 1);
    }

    /// With an Ultraleap device and the Gemini service: `cargo test -p projekt-engine --lib
    /// leap_hardware -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs an Ultraleap device and the hand tracking service"]
    fn leap_hardware_prints_a_few_frames() {
        let worker = Worker::start();
        let end = Instant::now() + Duration::from_secs(15);
        let mut printed = 0;
        while Instant::now() < end && printed < 10 {
            std::thread::sleep(Duration::from_millis(100));
            let (status, frame) = {
                let mut s = worker.shared.lock().unwrap();
                (s.status.clone(), s.frame.take())
            };
            println!("{}", status.text());
            if let Some(f) = frame {
                let h = hand_frame(&f, &LeapVolume::default(), Orientation::Desk);
                println!("t = {:.3} s, {} hand(s)", h.timestamp, h.hands.len());
                for hand in &h.hands {
                    println!("  {:?} palm {:?} confidence {:.2}", hand.handedness, hand.palm, hand.confidence);
                }
                printed += 1;
            }
            if let Status::LibraryMissing(_) = status {
                break;
            }
        }
    }
}
