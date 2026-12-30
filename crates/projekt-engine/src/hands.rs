//! Hand tracking: the foundation shared by the hand source nodes (Ultraleap Leap Motion through
//! LeapC, camera hand tracking through a MediaPipe style model). Every source produces the same
//! [`HandFrame`]s, and this module turns them into the same channels, gestures and skeleton, so
//! a patch works unchanged whatever the source.
//!
//! # Hand space
//!
//! A [`HandFrame`] given by a source is in the source's **raw unit cube**: each source maps its
//! native coordinates (millimetres above a Leap, image coordinates and estimated depth of a
//! camera) into 0..1 on each axis, roughly isotropic (so that distance ratios such as the pinch
//! stay meaningful), with this orientation:
//!
//! - `x` from 0 (left) to 1 (right), as seen by the performer facing the screen;
//! - `y` from 0 (bottom) to 1 (top). Note: `channels.mouse` has its origin at the top left
//!   by default (its `invert_y` gives this convention); hands use bottom to top, so that
//!   raising a hand increases the value;
//! - `z` from 0 (near: the side of the screen and of the sensor, where the performer pushes the
//!   hand) to 1 (far: toward the performer's body).
//!
//! The frame is right handed (x right, y up, z toward the performer), like the 3D scene of the
//! engine. The common parameters then give the **Projekt hand space**, in which every channel
//! and the skeleton are expressed ([`HandSpace`]): the interaction volume
//! (`hand_volume_min` / `hand_volume_max`, a box of the raw unit cube) is stretched to 0..1, then
//! X is optionally mirrored. Positions outside of the volume are clamped to 0..1 in the channels.
//!
//! HandMeasures measures (pinch, fist, curls, spread, openness) are computed on the raw hand, so that
//! cropping the volume does not change their thresholds.
//!
//! # Joints
//!
//! 21 joints in the MediaPipe hand landmark order ([`joint`]): the wrist, then four joints per
//! finger from the thumb to the pinky (thumb CMC, MCP, IP, tip; then MCP, PIP, DIP, tip for the
//! other fingers). The palm center, palm normal (pointing out of the palm) and direction (wrist
//! to the middle finger MCP) are derived from the joints by [`Hand::from_joints`].
//!
//! # Channels
//!
//! [`HandTracker`] computes, frame after frame, the channels listed by
//! `projekt_graph::hands::channel_names` (stable names whether or not hands are visible): see
//! that module for the list, and [`HandTracker::update`] for the semantics. Angles (`roll`,
//! `pitch`, `yaw`) are normalized with 0.5 for the neutral pose: fingers up, palm facing the
//! screen (the "stop" sign toward the screen).
//!
//! # A node with a Channels output and a skeleton Texture output
//!
//! A node may already have several outputs of different types (Geometry nodes: `output` and
//! `preview`): the engine allocates the node texture as soon as one output is a Texture, and
//! an output other than the first is served by [`Operator::secondary_textures`]. What was
//! missing was a result that says "channels, and the image is drawn": with
//! [`OpResult::Channels`] the engine would clear a freshly allocated texture after the drawing.
//! [`OpResult::ChannelsAndImage`] fills that gap. [`HandSourceNode`] uses it: a source only
//! implements [`HandSource`] and declares `operator!("channels.hands_x", HandSourceNode<X>)`,
//! with the definition built by `projekt_graph::hands::source_node`.

use projekt_graph::hands::{self as shared, param};

use crate::bindings::{Binding, BindingKind};
use crate::render3d::{Draw, Render3dConfig, Target3d};
use crate::{Context, NodeTexture, OpResult, Operator, Params};

/// Number of joints of a hand.
pub const JOINTS: usize = 21;
/// Most hands in a frame.
pub const MAX_HANDS: usize = 2;

/// Joint indices, MediaPipe hand landmark order.
pub mod joint {
    pub const WRIST: usize = 0;
    pub const THUMB_CMC: usize = 1;
    pub const THUMB_MCP: usize = 2;
    pub const THUMB_IP: usize = 3;
    pub const THUMB_TIP: usize = 4;
    pub const INDEX_MCP: usize = 5;
    pub const INDEX_PIP: usize = 6;
    pub const INDEX_DIP: usize = 7;
    pub const INDEX_TIP: usize = 8;
    pub const MIDDLE_MCP: usize = 9;
    pub const MIDDLE_PIP: usize = 10;
    pub const MIDDLE_DIP: usize = 11;
    pub const MIDDLE_TIP: usize = 12;
    pub const RING_MCP: usize = 13;
    pub const RING_PIP: usize = 14;
    pub const RING_DIP: usize = 15;
    pub const RING_TIP: usize = 16;
    pub const PINKY_MCP: usize = 17;
    pub const PINKY_PIP: usize = 18;
    pub const PINKY_DIP: usize = 19;
    pub const PINKY_TIP: usize = 20;
}

/// The four joints of each finger, thumb to pinky (base to tip).
pub const FINGER_JOINTS: [[usize; 4]; 5] = [[1, 2, 3, 4], [5, 6, 7, 8], [9, 10, 11, 12], [13, 14, 15, 16], [17, 18, 19, 20]];

/// Bones of the skeleton (MediaPipe hand connections): fingers and palm.
pub const BONES: [(usize, usize); 21] = [
    (0, 1),
    (1, 2),
    (2, 3),
    (3, 4),
    (0, 5),
    (5, 6),
    (6, 7),
    (7, 8),
    (5, 9),
    (9, 10),
    (10, 11),
    (11, 12),
    (9, 13),
    (13, 14),
    (14, 15),
    (15, 16),
    (13, 17),
    (0, 17),
    (17, 18),
    (18, 19),
    (19, 20),
];

type V3 = [f32; 3];

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn scale(a: V3, s: f32) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn length(a: V3) -> f32 {
    dot(a, a).sqrt()
}
fn normalize(a: V3) -> V3 {
    let l = length(a);
    if l > 1e-9 { scale(a, 1.0 / l) } else { [0.0; 3] }
}
fn lerp3(a: V3, b: V3, t: f32) -> V3 {
    add(a, scale(sub(b, a), t))
}
/// Angle between two vectors, in radians (0 if one is null).
fn angle(a: V3, b: V3) -> f32 {
    let (la, lb) = (length(a), length(b));
    if la < 1e-9 || lb < 1e-9 {
        return 0.0;
    }
    (dot(a, b) / (la * lb)).clamp(-1.0, 1.0).acos()
}

/// Left or right hand (anatomical: mirroring X does not change it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Handedness {
    Left,
    Right,
}

/// One tracked hand.
#[derive(Debug, Clone, PartialEq)]
pub struct Hand {
    pub handedness: Handedness,
    /// Tracking confidence, 0..1.
    pub confidence: f32,
    /// The 21 joints ([`joint`] order).
    pub joints: [V3; JOINTS],
    /// Palm center.
    pub palm: V3,
    /// Unit normal of the palm, pointing out of the palm (the side that grabs).
    pub normal: V3,
    /// Unit direction of the hand, from the wrist toward the fingers.
    pub direction: V3,
}

impl Hand {
    /// Hand from its joints: palm center (mean of the wrist and of the four finger MCPs),
    /// direction (wrist to middle MCP) and palm normal (from the index and pinky MCPs, oriented
    /// by the handedness).
    pub fn from_joints(handedness: Handedness, confidence: f32, joints: [V3; JOINTS]) -> Self {
        use joint::*;
        let wrist = joints[WRIST];
        let palm = scale(
            [WRIST, INDEX_MCP, MIDDLE_MCP, RING_MCP, PINKY_MCP].iter().fold([0.0; 3], |s, &j| add(s, joints[j])),
            0.2,
        );
        let direction = normalize(sub(joints[MIDDLE_MCP], wrist));
        let across = cross(sub(joints[INDEX_MCP], wrist), sub(joints[PINKY_MCP], wrist));
        let normal = normalize(match handedness {
            Handedness::Right => across,
            Handedness::Left => scale(across, -1.0),
        });
        Self { handedness, confidence: confidence.clamp(0.0, 1.0), joints, palm, normal, direction }
    }

    /// Size of the hand: distance from the wrist to the middle finger MCP (scale of the pose
    /// measures).
    pub fn size(&self) -> f32 {
        length(sub(self.joints[joint::MIDDLE_MCP], self.joints[joint::WRIST])).max(1e-6)
    }

    /// Tip of a finger (0 thumb to 4 pinky).
    pub fn tip(&self, finger: usize) -> V3 {
        self.joints[FINGER_JOINTS[finger][3]]
    }
}

/// The hands seen at one instant.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HandFrame {
    /// Capture time, in seconds (any origin, increasing): velocities are computed with it.
    pub timestamp: f64,
    /// At most [`MAX_HANDS`] hands.
    pub hands: Vec<Hand>,
}

impl HandFrame {
    pub fn new(timestamp: f64) -> Self {
        Self { timestamp, hands: Vec::new() }
    }

    /// Adds a hand; false (and nothing added) when the frame already has [`MAX_HANDS`].
    pub fn push(&mut self, hand: Hand) -> bool {
        if self.hands.len() >= MAX_HANDS {
            return false;
        }
        self.hands.push(hand);
        true
    }

    /// The left and right hands of the frame: the most confident hand of each handedness. Two
    /// hands with the same handedness (a misclassification) are split by their X position.
    pub fn sides(&self) -> [Option<&Hand>; 2] {
        let best = |h: Handedness| {
            let mut v: Vec<&Hand> = self.hands.iter().filter(|x| x.handedness == h).collect();
            v.sort_by(|a, b| b.confidence.total_cmp(&a.confidence));
            v
        };
        let (l, r) = (best(Handedness::Left), best(Handedness::Right));
        match (l.len(), r.len()) {
            (0, n) if n >= 2 => {
                let (a, b) = (r[0], r[1]);
                if a.palm[0] <= b.palm[0] { [Some(a), Some(b)] } else { [Some(b), Some(a)] }
            }
            (n, 0) if n >= 2 => {
                let (a, b) = (l[0], l[1]);
                if a.palm[0] <= b.palm[0] { [Some(a), Some(b)] } else { [Some(b), Some(a)] }
            }
            _ => [l.first().copied(), r.first().copied()],
        }
    }
}

/// From the raw unit cube of a source to the Projekt hand space: interaction volume stretched
/// to 0..1, then optional X mirror.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HandSpace {
    pub min: V3,
    pub max: V3,
    pub mirror_x: bool,
}

impl Default for HandSpace {
    fn default() -> Self {
        Self { min: [0.0; 3], max: [1.0; 3], mirror_x: false }
    }
}

impl HandSpace {
    fn extent(&self) -> V3 {
        let e = sub(self.max, self.min);
        e.map(|c| if c.abs() < 1e-6 { 1e-6 } else { c })
    }

    /// Position in hand space (not clamped).
    pub fn point(&self, p: V3) -> V3 {
        let e = self.extent();
        let mut q = [(p[0] - self.min[0]) / e[0], (p[1] - self.min[1]) / e[1], (p[2] - self.min[2]) / e[2]];
        if self.mirror_x {
            q[0] = 1.0 - q[0];
        }
        q
    }

    /// Velocity (or displacement) in hand space.
    pub fn velocity(&self, v: V3) -> V3 {
        let e = self.extent();
        let mut q = [v[0] / e[0], v[1] / e[1], v[2] / e[2]];
        if self.mirror_x {
            q[0] = -q[0];
        }
        q
    }

    /// Hand in hand space: joints and palm moved, direction and normal transformed and
    /// normalized (the normal by the inverse transpose of the stretch).
    pub fn hand(&self, h: &Hand) -> Hand {
        let e = self.extent();
        let mut normal = [h.normal[0] * e[0], h.normal[1] * e[1], h.normal[2] * e[2]];
        if self.mirror_x {
            normal[0] = -normal[0];
        }
        Hand {
            handedness: h.handedness,
            confidence: h.confidence,
            joints: h.joints.map(|j| self.point(j)),
            palm: self.point(h.palm),
            normal: normalize(normal),
            direction: normalize(self.velocity(h.direction)),
        }
    }
}

/// Values of the common parameters (see `projekt_graph::hands::param`).
#[derive(Debug, Clone, PartialEq)]
pub struct HandSettings {
    /// One-pole time constant of the continuous channels, in seconds (0: none).
    pub smoothing: f32,
    pub space: HandSpace,
    /// Grace time before a lost hand leaves, in seconds.
    pub hold: f32,
    /// A hand that left returns to rest (otherwise its channels hold their last values).
    pub rest_on_loss: bool,
    pub pinch_on: f32,
    pub pinch_off: f32,
    pub fist_on: f32,
    pub fist_off: f32,
    pub swipe_speed: f32,
    pub tap_speed: f32,
    pub cooldown: f32,
}

impl Default for HandSettings {
    /// The defaults of the parameters.
    fn default() -> Self {
        Self {
            smoothing: 0.05,
            space: HandSpace::default(),
            hold: 0.15,
            rest_on_loss: false,
            pinch_on: 0.8,
            pinch_off: 0.6,
            fist_on: 0.75,
            fist_off: 0.55,
            swipe_speed: 1.5,
            tap_speed: 0.5,
            cooldown: 0.3,
        }
    }
}

impl HandSettings {
    pub fn from_params(p: &Params<'_>) -> Self {
        Self {
            smoothing: p.float(param::SMOOTHING).max(0.0),
            space: HandSpace { min: p.vec3(param::VOLUME_MIN), max: p.vec3(param::VOLUME_MAX), mirror_x: p.bool(param::MIRROR_X) },
            hold: p.float(param::HOLD).max(0.0),
            rest_on_loss: p.int(param::ON_LOSS) == 1,
            pinch_on: p.float(param::PINCH_ON),
            pinch_off: p.float(param::PINCH_OFF),
            fist_on: p.float(param::FIST_ON),
            fist_off: p.float(param::FIST_OFF),
            swipe_speed: p.float(param::SWIPE_SPEED).max(1e-3),
            tap_speed: p.float(param::TAP_SPEED).max(1e-3),
            cooldown: p.float(param::COOLDOWN).max(0.0),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Measures

/// Largest total bend of a finger (MCP + PIP + DIP), radians: curl 1.
const FINGER_BEND_MAX: f32 = 260.0 * std::f32::consts::PI / 180.0;
/// Largest total bend of the thumb (MCP + IP), radians.
const THUMB_BEND_MAX: f32 = 140.0 * std::f32::consts::PI / 180.0;
/// Mean angle between adjacent fingers for a spread of 1, radians.
const SPREAD_MAX: f32 = 20.0 * std::f32::consts::PI / 180.0;

/// HandMeasures measures of a hand, each in 0..1.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct HandMeasures {
    /// Thumb and index tips together: 1 touching, 0 apart (0.7 hand size or more).
    pub pinch: f32,
    /// Fist (grab): mean curl of the four fingers.
    pub fist: f32,
    /// Fingertips far from the palm: 1 open flat hand, about 0 closed.
    pub openness: f32,
    /// Curl of each finger, thumb to pinky: 0 straight, 1 fully bent.
    pub curl: [f32; 5],
    /// Mean angle between adjacent fingers (index to pinky): 0 together, 1 for 20 degrees.
    pub spread: f32,
}

/// Measures the pose of a hand (scale invariant: distances are divided by [`Hand::size`]).
pub fn measure(h: &Hand) -> HandMeasures {
    use joint::*;
    let size = h.size();
    let j = &h.joints;
    let pinch_distance = length(sub(j[THUMB_TIP], j[INDEX_TIP])) / size;
    let pinch = (1.0 - (pinch_distance - 0.15) / 0.55).clamp(0.0, 1.0);

    let mut curl = [0.0; 5];
    for (f, joints) in FINGER_JOINTS.iter().enumerate() {
        let s1 = sub(j[joints[1]], j[joints[0]]);
        let s2 = sub(j[joints[2]], j[joints[1]]);
        let s3 = sub(j[joints[3]], j[joints[2]]);
        curl[f] = if f == 0 {
            ((angle(s1, s2) + angle(s2, s3)) / THUMB_BEND_MAX).clamp(0.0, 1.0)
        } else {
            // Flexion of the proximal phalanx toward the palm, in the plane of the direction
            // and the normal (the sideways spread does not count).
            let flex = dot(s1, h.normal).atan2(dot(s1, h.direction)).max(0.0);
            ((flex + angle(s1, s2) + angle(s2, s3)) / FINGER_BEND_MAX).clamp(0.0, 1.0)
        };
    }
    let fist = curl[1..].iter().sum::<f32>() / 4.0;

    let reach = (0..5).map(|f| length(sub(h.tip(f), h.palm))).sum::<f32>() / (5.0 * size);
    let openness = ((reach - 0.45) / 0.65).clamp(0.0, 1.0);

    // Proximal phalanges projected on the palm plane.
    let flat = |f: usize| {
        let s = sub(j[FINGER_JOINTS[f][1]], j[FINGER_JOINTS[f][0]]);
        sub(s, scale(h.normal, dot(s, h.normal)))
    };
    let spread_angle = (1..4).map(|f| angle(flat(f), flat(f + 1))).sum::<f32>() / 3.0;
    let spread = (spread_angle / SPREAD_MAX).clamp(0.0, 1.0);
    HandMeasures { pinch, fist, openness, curl, spread }
}

/// Orientation of a hand: `[roll, pitch, yaw]` normalized, 0.5 in the neutral pose (fingers
/// up, palm facing the screen). Decomposition `Rx(pitch) Ry(yaw) Rz(roll)` of the hand frame
/// (x: across the back of the hand, y: direction, z: out of the back of the hand):
/// - roll: tilt in the screen plane, increases when the fingers lean right; 0.5 + angle / 360°;
/// - pitch: increases when the fingertips go back toward the performer (and up, from a flat
///   hand pointing at the screen, 0.25); 0.5 + angle / 360°;
/// - yaw: increases when the palm turns to face the right; 0.5 + angle / 180°.
pub fn orientation(direction: V3, normal: V3) -> [f32; 3] {
    let y = normalize(direction);
    let back = scale(normal, -1.0);
    let z = normalize(sub(back, scale(y, dot(back, y))));
    let x = cross(y, z);
    if length(y) < 0.5 || length(z) < 0.5 {
        return [0.5; 3];
    }
    let pitch = (-z[1]).atan2(z[2]);
    let yaw = z[0].clamp(-1.0, 1.0).asin();
    let roll = (-y[0]).atan2(x[0]);
    let tau = std::f32::consts::TAU;
    [
        (0.5 - roll / tau).clamp(0.0, 1.0),
        (0.5 + pitch / tau).clamp(0.0, 1.0),
        (0.5 - yaw / std::f32::consts::PI).clamp(0.0, 1.0),
    ]
}

// ---------------------------------------------------------------------------------------------
// Channels

/// Layout of the per-hand values, in the order of `projekt_graph::hands::hand_suffixes`.
mod slot {
    pub const PRESENCE: usize = 0;
    pub const CONFIDENCE: usize = 1;
    pub const PALM: usize = 2;
    pub const ANGLES: usize = 5;
    pub const VELOCITY: usize = 8;
    pub const SPEED: usize = 11;
    pub const TIPS: usize = 12;
    pub const PINCH: usize = 27;
    pub const FIST: usize = 28;
    pub const OPENNESS: usize = 29;
    pub const CURLS: usize = 30;
    pub const SPREAD: usize = 35;
    /// Number of continuous values (smoothed, except the presence).
    pub const CONTINUOUS: usize = 36;
    // Gestures, after the continuous values.
    pub const TAP: usize = 36;
    pub const SWIPE_LEFT: usize = 37;
    pub const SWIPE_RIGHT: usize = 38;
    pub const SWIPE_UP: usize = 39;
    pub const SWIPE_DOWN: usize = 40;
    pub const PINCH_PRESS: usize = 41;
    pub const PINCH_RELEASE: usize = 42;
    pub const PINCH_GATE: usize = 43;
    pub const FIST_PRESS: usize = 44;
    pub const FIST_RELEASE: usize = 45;
    pub const FIST_GATE: usize = 46;
    pub const ENTER: usize = 47;
    pub const LEAVE: usize = 48;
    pub const COUNT: usize = 49;
}

/// Values of an absent hand returning to rest: centered position, neutral angles, zeros.
fn rest_values() -> [f32; slot::CONTINUOUS] {
    let mut v = [0.0; slot::CONTINUOUS];
    for i in 0..3 {
        v[slot::PALM + i] = 0.5;
        v[slot::ANGLES + i] = 0.5;
    }
    for t in 0..15 {
        v[slot::TIPS + t] = 0.5;
    }
    v
}

/// Time constant of the velocity estimate, in seconds (fixed: gestures depend on it).
const VELOCITY_SMOOTHING: f32 = 0.03;
/// A source that sends no frame for this long (seconds) is considered to see no hand.
const STALE: f32 = 0.25;

/// One-pole factor for a step `dt` and a time constant `tau`.
fn one_pole(dt: f32, tau: f32) -> f32 {
    if tau <= 0.0 { 1.0 } else { 1.0 - (-dt.max(0.0) / tau).exp() }
}

/// State of one side (left or right).
#[derive(Debug, Clone)]
struct Side {
    /// Last hand seen, in hand space (for the skeleton).
    hand: Option<Hand>,
    present: bool,
    /// Seen in the latest frame received.
    in_latest: bool,
    /// Time since the hand was last seen while it is missing, seconds.
    missing: f32,
    /// Target of the continuous values (last measured, or rest).
    target: [f32; slot::CONTINUOUS],
    /// Smoothed continuous values.
    values: [f32; slot::CONTINUOUS],
    /// Previous palm and index tip positions (hand space) with their timestamp.
    previous: Option<(f64, V3, V3)>,
    velocity: V3,
    tip_velocity: V3,
    pinch_gate: bool,
    fist_gate: bool,
    swipe_armed: bool,
    tap_armed: bool,
    swipe_cooldown: f32,
    tap_cooldown: f32,
    /// Pulses and gates of this evaluation.
    gestures: [f32; slot::COUNT - slot::CONTINUOUS],
}

impl Default for Side {
    fn default() -> Self {
        let rest = rest_values();
        Self {
            hand: None,
            present: false,
            in_latest: false,
            missing: 0.0,
            target: rest,
            values: rest,
            previous: None,
            velocity: [0.0; 3],
            tip_velocity: [0.0; 3],
            pinch_gate: false,
            fist_gate: false,
            swipe_armed: true,
            tap_armed: true,
            swipe_cooldown: 0.0,
            tap_cooldown: 0.0,
            gestures: [0.0; slot::COUNT - slot::CONTINUOUS],
        }
    }
}

impl Side {
    fn pulse(&mut self, s: usize) {
        self.gestures[s - slot::CONTINUOUS] = 1.0;
    }

    /// A new observation of this hand (`raw`: raw unit cube, `hand`: hand space).
    fn observe(&mut self, raw: &Hand, hand: Hand, timestamp: f64, s: &HandSettings) {
        let entered = !self.present;
        if entered {
            self.present = true;
            self.previous = None;
            self.velocity = [0.0; 3];
            self.tip_velocity = [0.0; 3];
            self.swipe_armed = true;
            self.tap_armed = true;
            self.pulse(slot::ENTER);
        }
        self.in_latest = true;
        self.missing = 0.0;

        // Velocities, from the capture timestamps.
        let tip = hand.joints[joint::INDEX_TIP];
        if let Some((t0, palm0, tip0)) = self.previous {
            let dt = (timestamp - t0) as f32;
            if dt > 1e-4 {
                let a = one_pole(dt, VELOCITY_SMOOTHING);
                let v = scale(sub(hand.palm, palm0), 1.0 / dt);
                let vt = scale(sub(tip, tip0), 1.0 / dt);
                self.velocity = lerp3(self.velocity, v, a);
                self.tip_velocity = lerp3(self.tip_velocity, vt, a);
                self.gestures_from_motion(s);
            }
        }
        if self.previous.is_none_or(|(t0, _, _)| timestamp > t0) {
            self.previous = Some((timestamp, hand.palm, tip));
        }

        // HandMeasures and gates.
        let p = measure(raw);
        if !self.pinch_gate && p.pinch >= s.pinch_on {
            self.pinch_gate = true;
            self.pulse(slot::PINCH_PRESS);
        } else if self.pinch_gate && p.pinch <= s.pinch_off {
            self.pinch_gate = false;
            self.pulse(slot::PINCH_RELEASE);
        }
        if !self.fist_gate && p.fist >= s.fist_on {
            self.fist_gate = true;
            self.pulse(slot::FIST_PRESS);
        } else if self.fist_gate && p.fist <= s.fist_off {
            self.fist_gate = false;
            self.pulse(slot::FIST_RELEASE);
        }

        // Targets.
        let clamp01 = |v: f32| v.clamp(0.0, 1.0);
        let t = &mut self.target;
        t[slot::PRESENCE] = 1.0;
        t[slot::CONFIDENCE] = hand.confidence;
        for i in 0..3 {
            t[slot::PALM + i] = clamp01(hand.palm[i]);
            t[slot::VELOCITY + i] = self.velocity[i];
        }
        t[slot::ANGLES..slot::ANGLES + 3].copy_from_slice(&orientation(hand.direction, hand.normal));
        t[slot::SPEED] = length(self.velocity);
        for f in 0..5 {
            for i in 0..3 {
                t[slot::TIPS + f * 3 + i] = clamp01(hand.tip(f)[i]);
            }
        }
        t[slot::PINCH] = p.pinch;
        t[slot::FIST] = p.fist;
        t[slot::OPENNESS] = p.openness;
        t[slot::CURLS..slot::CURLS + 5].copy_from_slice(&p.curl);
        t[slot::SPREAD] = p.spread;
        if entered {
            // No glide from the rest (or held) values: the hand appears where it is.
            self.values = self.target;
        }
        self.hand = Some(hand);
    }

    /// Swipes (palm velocity) and taps (index tip velocity relative to the palm).
    fn gestures_from_motion(&mut self, s: &HandSettings) {
        let [vx, vy, _] = self.velocity;
        let (ax, ay) = (vx.abs(), vy.abs());
        if self.swipe_armed && self.swipe_cooldown <= 0.0 {
            let swipe = if ax >= s.swipe_speed && ax > 1.5 * ay {
                Some(if vx > 0.0 { slot::SWIPE_RIGHT } else { slot::SWIPE_LEFT })
            } else if ay >= s.swipe_speed && ay > 1.5 * ax {
                Some(if vy > 0.0 { slot::SWIPE_UP } else { slot::SWIPE_DOWN })
            } else {
                None
            };
            if let Some(g) = swipe {
                self.pulse(g);
                self.swipe_armed = false;
                self.swipe_cooldown = s.cooldown;
            }
        } else if ax.max(ay) < 0.5 * s.swipe_speed {
            self.swipe_armed = true;
        }
        let relative = sub(self.tip_velocity, self.velocity);
        // Forward is toward the screen (z decreasing), down is y decreasing.
        let poke = (-relative[2]).max(-relative[1]);
        if self.tap_armed && self.tap_cooldown <= 0.0 {
            if poke >= s.tap_speed {
                self.pulse(slot::TAP);
                self.tap_armed = false;
                self.tap_cooldown = s.cooldown;
            }
        } else if poke < 0.5 * s.tap_speed {
            self.tap_armed = true;
        }
    }

    /// The hand is not in the latest frame (or the source is stale) for `dt` more seconds.
    fn absent(&mut self, dt: f32, s: &HandSettings) {
        self.in_latest = false;
        if !self.present {
            return;
        }
        self.missing += dt;
        if self.missing < s.hold {
            return;
        }
        self.present = false;
        self.pulse(slot::LEAVE);
        if self.pinch_gate {
            self.pinch_gate = false;
            self.pulse(slot::PINCH_RELEASE);
        }
        if self.fist_gate {
            self.fist_gate = false;
            self.pulse(slot::FIST_RELEASE);
        }
        self.velocity = [0.0; 3];
        self.tip_velocity = [0.0; 3];
        self.previous = None;
        if s.rest_on_loss {
            self.target = rest_values();
        } else {
            self.target[slot::PRESENCE] = 0.0;
            for i in 0..3 {
                self.target[slot::VELOCITY + i] = 0.0;
            }
            self.target[slot::SPEED] = 0.0;
        }
    }

    /// Smooths the values toward the target and returns every per-hand channel.
    fn output(&mut self, dt: f32, s: &HandSettings) -> [f32; slot::COUNT] {
        let a = one_pole(dt, s.smoothing);
        for (v, t) in self.values.iter_mut().zip(self.target) {
            *v += (t - *v) * a;
        }
        self.values[slot::PRESENCE] = if self.present { 1.0 } else { 0.0 };
        self.gestures[slot::PINCH_GATE - slot::CONTINUOUS] = f32::from(u8::from(self.pinch_gate));
        self.gestures[slot::FIST_GATE - slot::CONTINUOUS] = f32::from(u8::from(self.fist_gate));
        let mut out = [0.0; slot::COUNT];
        out[..slot::CONTINUOUS].copy_from_slice(&self.values);
        out[slot::CONTINUOUS..].copy_from_slice(&self.gestures);
        out
    }
}

/// Computes the hand channels from a stream of [`HandFrame`]s: stateful (gestures, gates,
/// hold on loss, velocities) and dt aware (one-pole smoothing, cooldowns).
///
/// Per hand (`l_`, `r_`, and `a_` = the first visible hand, kept while it stays visible):
/// - `presence` (0 or 1, after the `hold` grace time), `confidence`;
/// - `palm_x/y/z` (hand space, clamped to 0..1), `roll`, `pitch`, `yaw` (see [`orientation`]);
/// - `vel_x/y/z` (palm velocity, hand space units per second, signed) and `speed`;
/// - fingertips `thumb_x` ... `pinky_z`;
/// - pose measures (see [`HandMeasures`]): `pinch`, `fist`, `openness`, `curl_thumb` ... `curl_pinky`,
///   `spread`;
/// - pulses (1 for one evaluation, then 0): `tap`, `swipe_left/right/up/down`, `pinch_press`,
///   `pinch_release`, `fist_press`, `fist_release`, `enter`, `leave`; gates (1 while held):
///   `pinch_gate`, `fist_gate`.
///
/// Two hands: `hands_count`, `hands_distance` (between the palms, hand space), `hands_angle` (of
/// the line from the left palm to the right one, 0.5 horizontal, increases counter-clockwise,
/// 0.5 + angle / 360°), `hands_x/y/z` (midpoint).
///
/// Continuous values are smoothed (`smoothing`); pulses, gates and presence are not. When a hand
/// leaves, its values hold, or glide to rest with `rest_on_loss` (velocities always go to 0);
/// the two-hand values do the same when fewer than two hands are visible.
#[derive(Debug, Clone)]
pub struct HandTracker {
    names: Vec<String>,
    sides: [Side; 2],
    /// Side copied to `a_` (0 left, 1 right).
    any: usize,
    any_present: bool,
    /// Both hands were present at the previous update.
    pair: bool,
    /// Time since the last frame received, seconds.
    stale: f32,
    two_target: [f32; 5],
    two_values: [f32; 5],
}

impl Default for HandTracker {
    fn default() -> Self {
        let names = shared::channel_names();
        debug_assert_eq!(names.len(), slot::COUNT * 3 + shared::TWO_HAND.len());
        Self {
            names,
            sides: [Side::default(), Side::default()],
            any: 0,
            any_present: false,
            pair: false,
            stale: 0.0,
            two_target: [0.0, 0.5, 0.5, 0.5, 0.5],
            two_values: [0.0, 0.5, 0.5, 0.5, 0.5],
        }
    }
}

impl HandTracker {
    /// Advances by `dt` seconds. `frame`: a new frame from the source (raw unit cube), or
    /// `None` when the source has nothing new (the hands of the previous frame are then kept,
    /// until the source has been silent for 0.25 s). Returns every channel, in the order of
    /// `projekt_graph::hands::channel_names`.
    pub fn update(&mut self, frame: Option<&HandFrame>, settings: &HandSettings, dt: f32) -> Vec<(String, f32)> {
        let dt = dt.max(0.0);
        for s in &mut self.sides {
            s.gestures = [0.0; slot::COUNT - slot::CONTINUOUS];
            s.swipe_cooldown = (s.swipe_cooldown - dt).max(0.0);
            s.tap_cooldown = (s.tap_cooldown - dt).max(0.0);
        }
        match frame {
            Some(f) => {
                self.stale = 0.0;
                let sides = f.sides();
                for (i, raw) in sides.into_iter().enumerate() {
                    match raw {
                        Some(raw) => self.sides[i].observe(raw, settings.space.hand(raw), f.timestamp, settings),
                        None => self.sides[i].absent(dt, settings),
                    }
                }
            }
            None => {
                self.stale += dt;
                let stale = self.stale > STALE;
                for s in &mut self.sides {
                    if !s.in_latest || stale {
                        s.absent(dt, settings);
                    }
                }
            }
        }
        let outputs = [self.sides[0].output(dt, settings), self.sides[1].output(dt, settings)];

        // First visible hand.
        let present = [self.sides[0].present, self.sides[1].present];
        if !present[self.any] && present[1 - self.any] {
            self.any = 1 - self.any;
        }
        let mut any = outputs[self.any];
        let any_present = present[0] || present[1];
        any[slot::ENTER] = f32::from(u8::from(any_present && !self.any_present));
        any[slot::LEAVE] = f32::from(u8::from(!any_present && self.any_present));
        self.any_present = any_present;

        // Two hands.
        let count = present.iter().filter(|p| **p).count() as f32;
        let pair = present[0] && present[1];
        if pair {
            let l = &self.sides[0].target[slot::PALM..slot::PALM + 3];
            let r = &self.sides[1].target[slot::PALM..slot::PALM + 3];
            let d = [r[0] - l[0], r[1] - l[1], r[2] - l[2]];
            self.two_target = [
                length(d),
                0.5 + d[1].atan2(d[0]) / std::f32::consts::TAU,
                (l[0] + r[0]) * 0.5,
                (l[1] + r[1]) * 0.5,
                (l[2] + r[2]) * 0.5,
            ];
            if !self.pair {
                // A new pair appears where it is, without gliding from held or rest values.
                self.two_values = self.two_target;
            }
        } else if settings.rest_on_loss {
            self.two_target = [0.0, 0.5, 0.5, 0.5, 0.5];
        }
        let a = one_pole(dt, settings.smoothing);
        for (v, t) in self.two_values.iter_mut().zip(self.two_target) {
            *v += (t - *v) * a;
        }
        self.pair = pair;

        let values = outputs[0]
            .iter()
            .chain(outputs[1].iter())
            .chain(any.iter())
            .copied()
            .chain(std::iter::once(count))
            .chain(self.two_values.iter().copied());
        self.names.iter().cloned().zip(values).collect()
    }

    /// Hands to draw (hand space): `[left, right]`, the last pose of each present hand.
    pub fn visible(&self) -> [Option<&Hand>; 2] {
        [0, 1].map(|i| if self.sides[i].present { self.sides[i].hand.as_ref() } else { None })
    }
}

// ---------------------------------------------------------------------------------------------
// Skeleton

/// How the skeleton is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkeletonStyle {
    pub left: [f32; 4],
    pub right: [f32; 4],
    /// Background, alpha 0 for a transparent texture.
    pub background: [f32; 4],
    /// Bone width, pixels.
    pub line_width: f32,
    /// Joint radius, pixels (larger when the hand is near the screen, smaller when far).
    pub joint_radius: f32,
}

impl Default for SkeletonStyle {
    fn default() -> Self {
        Self {
            left: [0.2, 0.6, 1.0, 1.0],
            right: [1.0, 0.45, 0.15, 1.0],
            background: [0.0; 4],
            line_width: 3.0,
            joint_radius: 5.0,
        }
    }
}

impl SkeletonStyle {
    pub fn from_params(p: &Params<'_>) -> Self {
        Self {
            left: p.color(param::LEFT_COLOR),
            right: p.color(param::RIGHT_COLOR),
            background: p.color(param::BACKGROUND),
            line_width: p.float(param::LINE_WIDTH).max(0.0),
            joint_radius: p.float(param::JOINT_RADIUS).max(0.0),
        }
    }
}

/// Uniforms of the skeleton pass: joints in pixels (origin top left) with their radius factor.
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct SkeletonUniforms {
    /// `[x, y, radius factor, 0]`, hand `h` joint `j` at `h * 21 + j`.
    joints: [[f32; 4]; 2 * JOINTS],
    /// `[visible, 0 left / 1 right, 0, 0]`.
    hands: [[f32; 4]; 2],
    left: [f32; 4],
    right: [f32; 4],
    background: [f32; 4],
    /// `[line width, joint radius, 0, 0]`.
    style: [f32; 4],
}

fn skeleton_uniforms(hands: [Option<&Hand>; 2], style: &SkeletonStyle, width: u32, height: u32) -> SkeletonUniforms {
    let mut u = SkeletonUniforms {
        joints: [[0.0; 4]; 2 * JOINTS],
        hands: [[0.0; 4]; 2],
        left: style.left,
        right: style.right,
        background: style.background,
        style: [style.line_width, style.joint_radius, 0.0, 0.0],
    };
    for (h, hand) in hands.iter().enumerate() {
        let Some(hand) = hand else { continue };
        u.hands[h] = [1.0, if hand.handedness == Handedness::Left { 0.0 } else { 1.0 }, 0.0, 0.0];
        for (j, p) in hand.joints.iter().enumerate() {
            let depth = 1.4 - 0.7 * p[2].clamp(0.0, 1.0);
            u.joints[h * JOINTS + j] = [p[0] * width as f32, (1.0 - p[1]) * height as f32, depth, 0.0];
        }
    }
    u
}

/// Fullscreen pass with a distance field of up to 2 x 21 joints and their bones.
const SKELETON_SHADER: &str = r#"
struct U {
    joints: array<vec4<f32>, 42>,
    hands: array<vec4<f32>, 2>,
    left: vec4<f32>,
    right: vec4<f32>,
    background: vec4<f32>,
    style: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: U;

struct V { @builtin(position) pos: vec4<f32> };

@vertex
fn vs(@builtin(vertex_index) i: u32) -> V {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return V(vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0));
}

fn segment(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-6), 0.0, 1.0);
    return length(pa - ba * h);
}

// Straight alpha "over".
fn over(dst: vec4<f32>, rgb: vec3<f32>, a: vec4<f32>) -> vec4<f32> {
    let alpha = a.x + dst.a * (1.0 - a.x);
    let c = (rgb * a.x + dst.rgb * dst.a * (1.0 - a.x)) / max(alpha, 1e-5);
    return vec4<f32>(c, alpha);
}

@fragment
fn fs(in: V) -> @location(0) vec4<f32> {
    var bones = array<vec2<u32>, 21>(
        vec2<u32>(0u, 1u), vec2<u32>(1u, 2u), vec2<u32>(2u, 3u), vec2<u32>(3u, 4u),
        vec2<u32>(0u, 5u), vec2<u32>(5u, 6u), vec2<u32>(6u, 7u), vec2<u32>(7u, 8u),
        vec2<u32>(5u, 9u), vec2<u32>(9u, 10u), vec2<u32>(10u, 11u), vec2<u32>(11u, 12u),
        vec2<u32>(9u, 13u), vec2<u32>(13u, 14u), vec2<u32>(14u, 15u), vec2<u32>(15u, 16u),
        vec2<u32>(13u, 17u), vec2<u32>(0u, 17u), vec2<u32>(17u, 18u), vec2<u32>(18u, 19u),
        vec2<u32>(19u, 20u)
    );
    let p = in.pos.xy;
    var color = u.background;
    for (var h = 0u; h < 2u; h++) {
        if u.hands[h].x < 0.5 {
            continue;
        }
        let base = select(u.left, u.right, u.hands[h].y > 0.5);
        var d = 1e9;
        for (var b = 0u; b < 21u; b++) {
            let a = u.joints[h * 21u + bones[b].x].xy;
            let c = u.joints[h * 21u + bones[b].y].xy;
            d = min(d, segment(p, a, c));
        }
        let line = clamp(u.style.x * 0.5 - d + 0.5, 0.0, 1.0) * base.a;
        color = over(color, base.rgb, vec4<f32>(line));
        var dj = 1e9;
        for (var j = 0u; j < 21u; j++) {
            let q = u.joints[h * 21u + j];
            dj = min(dj, length(p - q.xy) - u.style.y * q.z);
        }
        let dot_alpha = clamp(0.5 - dj, 0.0, 1.0) * base.a;
        color = over(color, mix(base.rgb, vec3<f32>(1.0), 0.6), vec4<f32>(dot_alpha));
    }
    return color;
}
"#;

fn skeleton_config(format: wgpu::TextureFormat) -> Render3dConfig {
    let mut config = Render3dConfig::new(format);
    config.depth = false;
    config.bindings = vec![BindingKind::Uniform];
    config
}

/// Draws the hands (hand space) into `target`, clearing it with the background.
pub fn draw_skeleton(ctx: &mut Context<'_>, target: &NodeTexture, hands: [Option<&Hand>; 2], style: &SkeletonStyle) -> Result<(), String> {
    let config = skeleton_config(crate::wgpu_format(target.format));
    let pipeline = ctx.pipeline_3d("hands.skeleton", &config, || SKELETON_SHADER.to_string())?;
    let u = skeleton_uniforms(hands, style, target.width, target.height);
    ctx.draw_3d(
        &pipeline,
        &Target3d { color: &target.view, depth: None, background: style.background },
        &[Binding::Uniform(bytemuck::bytes_of(&u))],
        &Draw { vertices: &[], indices: None, vertex_count: 3, instance_count: 1 },
    );
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Source nodes

/// What a hand source node implements: deliver frames in the raw unit cube (see the module
/// documentation). The rest (demo mode, channels, gestures, skeleton) is [`HandSourceNode`].
pub trait HandSource: Default + 'static {
    /// Latest frame of the device, if a new one arrived since the previous call. A device that
    /// is absent or disconnected should rather return frames without hands (`Ok(Some(..))`,
    /// the channels then go to their lost state) and say so in [`HandSource::info`]; an `Err`
    /// is shown on the node and the channels keep their last published values.
    fn poll(&mut self, ctx: &mut Context<'_>) -> Result<Option<HandFrame>, String>;

    /// Status text shown on the node (device, frame rate...).
    fn info(&self) -> Option<String> {
        None
    }

    /// The demo mode was switched on: release the device if needed.
    fn stop(&mut self) {}
}

/// Operator of a hand source node: `output` (Channels, [`HandTracker`]) and `skeleton`
/// (Texture, [`draw_skeleton`]). With the `demo` parameter, [`demo::frame`] replaces the device.
#[derive(Default)]
pub struct HandSourceNode<S: HandSource> {
    pub source: S,
    tracker: HandTracker,
    demo: bool,
    skeleton: Option<NodeTexture>,
}

impl<S: HandSource> Operator for HandSourceNode<S> {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let settings = HandSettings::from_params(&ctx.params);
        let style = SkeletonStyle::from_params(&ctx.params);
        let demo = ctx.params.bool(param::DEMO);
        if demo && !self.demo {
            self.source.stop();
        }
        self.demo = demo;
        let frame = if demo { Some(demo::frame(f64::from(ctx.time))) } else { self.source.poll(ctx)? };
        let channels = self.tracker.update(frame.as_ref(), &settings, ctx.dt);
        let output = ctx.output_texture()?.clone();
        draw_skeleton(ctx, &output, self.tracker.visible(), &style)?;
        self.skeleton = Some(output);
        Ok(OpResult::ChannelsAndImage(channels))
    }

    fn info(&self) -> Option<String> {
        if self.demo { None } else { self.source.info() }
    }

    fn secondary_textures(&self) -> Vec<(String, NodeTexture)> {
        self.skeleton.iter().map(|t| (shared::SKELETON.to_string(), t.clone())).collect()
    }
}

// ---------------------------------------------------------------------------------------------
// Demo

/// Deterministic synthetic hands, for the tests and the `demo` parameter of the sources.
pub mod demo {
    use super::*;

    /// HandMeasures of a synthetic hand.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct DemoShape {
        /// Curl of each finger, thumb to pinky (0 straight, 1 fully bent).
        pub curl: [f32; 5],
        /// Angle between adjacent fingers, 0..1 (20 degrees at 1).
        pub spread: f32,
        /// Thumb and index tips brought together, 0..1.
        pub pinch: f32,
        /// Orientation in radians, same senses as [`orientation`]: roll (fingers lean right),
        /// pitch (fingertips back toward the performer), yaw (palm turns to face the right).
        pub roll: f32,
        pub pitch: f32,
        pub yaw: f32,
        /// Distance from the wrist to the middle finger MCP.
        pub size: f32,
    }

    impl Default for DemoShape {
        /// Open flat hand, fingers up, palm facing the screen.
        fn default() -> Self {
            Self { curl: [0.0; 5], spread: 0.5, pinch: 0.0, roll: 0.0, pitch: 0.0, yaw: 0.0, size: 0.12 }
        }
    }

    /// Rotation of `v` around the unit axis `k` by `a` radians (Rodrigues).
    fn rotate(v: V3, k: V3, a: f32) -> V3 {
        let (s, c) = a.sin_cos();
        add(add(scale(v, c), scale(cross(k, v), s)), scale(k, dot(k, v) * (1.0 - c)))
    }

    /// A hand whose palm center is at `palm`.
    pub fn hand(handedness: Handedness, palm: V3, shape: &DemoShape) -> Hand {
        let size = shape.size;
        // Local frame: fingers along +y, palm facing -z (the screen), thumb toward `side`.
        let side = if handedness == Handedness::Right { -1.0 } else { 1.0 };
        let normal = [0.0, 0.0, -1.0];
        let at = |lateral: f32, height: f32| [side * lateral * size, height * size, 0.0];
        let mut j = [[0.0f32; 3]; JOINTS];
        // Fingers: MCP (lateral, height), splay factor, phalanx lengths.
        let fingers: [(f32, f32, f32, [f32; 3]); 4] = [
            (0.3, 0.95, 1.0, [0.45, 0.27, 0.22]),
            (0.05, 1.0, 0.0, [0.5, 0.3, 0.24]),
            (-0.2, 0.93, -1.0, [0.46, 0.28, 0.23]),
            (-0.42, 0.82, -2.0, [0.36, 0.22, 0.2]),
        ];
        let bends = [90.0f32, 100.0, 70.0].map(f32::to_radians);
        for (f, (lateral, height, splay, lengths)) in fingers.iter().enumerate() {
            let joints = FINGER_JOINTS[f + 1];
            let mcp = at(*lateral, *height);
            j[joints[0]] = mcp;
            // Splay toward the thumb side, in the palm plane.
            let a = splay * shape.spread * super::SPREAD_MAX;
            let mut dir = [side * a.sin(), a.cos(), 0.0];
            let axis = normalize(cross(dir, normal));
            let mut p = mcp;
            for k in 0..3 {
                dir = rotate(dir, axis, bends[k] * shape.curl[f + 1]);
                p = add(p, scale(dir, lengths[k] * size));
                j[joints[k + 1]] = p;
            }
        }
        // Thumb: from the CMC, up and outward, slightly toward the palm side.
        let cmc = at(0.25, 0.25);
        j[joint::THUMB_CMC] = cmc;
        let mut dir = normalize([side * 0.7, 0.7, -0.15]);
        let axis = normalize(cross(dir, normal));
        let mut p = cmc;
        for (k, len) in [0.35f32, 0.3, 0.25].iter().enumerate() {
            if k > 0 {
                dir = rotate(dir, axis, 70f32.to_radians() * shape.curl[0]);
            }
            p = add(p, scale(dir, len * size));
            j[joint::THUMB_MCP + k] = p;
        }
        // Pinch: thumb and index tips meet halfway.
        if shape.pinch > 0.0 {
            let mid = lerp3(j[joint::THUMB_TIP], j[joint::INDEX_TIP], 0.5);
            j[joint::THUMB_TIP] = lerp3(j[joint::THUMB_TIP], mid, shape.pinch);
            j[joint::INDEX_TIP] = lerp3(j[joint::INDEX_TIP], mid, shape.pinch);
            j[joint::THUMB_IP] = lerp3(j[joint::THUMB_IP], mid, shape.pinch * 0.4);
            j[joint::INDEX_DIP] = lerp3(j[joint::INDEX_DIP], mid, shape.pinch * 0.4);
        }
        // Orientation: R = Rx(pitch) Ry(-yaw) Rz(-roll), around the palm center.
        let center = Hand::from_joints(handedness, 1.0, j).palm;
        let rx = |v: V3| rotate(v, [1.0, 0.0, 0.0], shape.pitch);
        let ry = |v: V3| rotate(v, [0.0, 1.0, 0.0], -shape.yaw);
        let rz = |v: V3| rotate(v, [0.0, 0.0, 1.0], -shape.roll);
        let joints = j.map(|q| add(palm, rx(ry(rz(sub(q, center))))));
        Hand::from_joints(handedness, 1.0, joints)
    }

    fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
        let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// Length of the demo loop, seconds.
    pub const PERIOD: f64 = 8.0;

    /// Synthetic frame at `time` seconds (raw unit cube), the same for the same time. Over an
    /// 8 second loop: the left hand drifts, rolls, pinches twice and swipes right at 5 s; the
    /// right hand opens and closes its fist, spreads its fingers, and leaves from 7.5 s to 8 s.
    pub fn frame(time: f64) -> HandFrame {
        let mut f = HandFrame::new(time);
        let c = time.rem_euclid(PERIOD) as f32;
        let t = time as f32;
        let swipe = smoothstep(5.0, 5.2, c) * (1.0 - smoothstep(5.2, 8.0, c));
        let left = DemoShape {
            pinch: smoothstep(0.6, 0.9, (c * std::f32::consts::PI * 0.5).sin().abs()),
            roll: 0.4 * (t * 0.7).sin(),
            spread: 0.6,
            ..DemoShape::default()
        };
        let lx = 0.3 + 0.05 * (t * 0.9).sin() + 0.4 * swipe;
        f.push(hand(Handedness::Left, [lx, 0.45 + 0.1 * (t * 1.3).sin(), 0.5], &left));
        if c < 7.5 {
            let close = 0.5 - 0.5 * (c * std::f32::consts::PI * 0.5).cos();
            let right = DemoShape {
                curl: [close * 0.8, close, close, close, close],
                spread: 0.5 + 0.5 * (t * 0.8).sin(),
                pitch: 0.3 * (t * 0.5).sin(),
                ..DemoShape::default()
            };
            f.push(hand(Handedness::Right, [0.7 + 0.05 * (t * 1.1).cos(), 0.5, 0.45 + 0.1 * (t * 0.6).sin()], &right));
        }
        f
    }
}

#[cfg(test)]
mod tests {
    use super::demo::{DemoShape, hand};
    use super::*;

    const FPS: f32 = 60.0;

    fn value(c: &[(String, f32)], name: &str) -> f32 {
        c.iter().find(|(n, _)| n == name).unwrap_or_else(|| panic!("channel {name} missing")).1
    }

    fn frame_of(time: f64, hands: &[Hand]) -> HandFrame {
        let mut f = HandFrame::new(time);
        for h in hands {
            f.push(h.clone());
        }
        f
    }

    /// Runs `frames` (one per 1/60 s) and returns the channels after each.
    fn run(settings: &HandSettings, frames: &[HandFrame]) -> Vec<Vec<(String, f32)>> {
        let mut t = HandTracker::default();
        frames.iter().map(|f| t.update(Some(f), settings, 1.0 / FPS)).collect()
    }

    fn sharp() -> HandSettings {
        HandSettings { smoothing: 0.0, hold: 0.0, ..HandSettings::default() }
    }

    #[test]
    fn channels_follow_the_stable_names() {
        let mut t = HandTracker::default();
        let empty = t.update(None, &HandSettings::default(), 0.0);
        let names: Vec<String> = empty.iter().map(|(n, _)| n.clone()).collect();
        assert_eq!(names, shared::channel_names());
        assert_eq!(shared::hand_suffixes().len(), slot::COUNT);
        assert_eq!(shared::hand_suffixes()[slot::SPREAD], "spread");
        assert_eq!(shared::hand_suffixes()[slot::PINCH_GATE], "pinch_gate");
        assert_eq!(shared::hand_suffixes()[slot::TIPS + 3], "index_x");
        assert_eq!(value(&empty, "l_presence"), 0.0);
        assert_eq!(value(&empty, "r_palm_x"), 0.5);
    }

    #[test]
    fn hand_model_palm_normal_and_direction() {
        for h in [Handedness::Left, Handedness::Right] {
            let hand = hand(h, [0.5, 0.5, 0.5], &DemoShape::default());
            assert!(length(sub(hand.palm, [0.5, 0.5, 0.5])) < 1e-4);
            assert!(hand.direction[1] > 0.99, "{:?}", hand.direction);
            assert!(hand.normal[2] < -0.99, "palm faces the screen: {:?}", hand.normal);
            let o = orientation(hand.direction, hand.normal);
            assert!(o.iter().all(|v| (v - 0.5).abs() < 0.02), "neutral {o:?}");
        }
        let tilted = hand(Handedness::Right, [0.5; 3], &DemoShape { roll: 0.5, ..DemoShape::default() });
        let o = orientation(tilted.direction, tilted.normal);
        assert!((o[0] - (0.5 + 0.5 / std::f32::consts::TAU)).abs() < 0.01, "roll {o:?}");
        assert!(tilted.direction[0] > 0.3, "fingers lean right: {:?}", tilted.direction);
        let pitched = hand(Handedness::Left, [0.5; 3], &DemoShape { pitch: 0.6, ..DemoShape::default() });
        let o = orientation(pitched.direction, pitched.normal);
        assert!((o[1] - (0.5 + 0.6 / std::f32::consts::TAU)).abs() < 0.01, "pitch {o:?}");
        let yawed = hand(Handedness::Left, [0.5; 3], &DemoShape { yaw: 0.4, ..DemoShape::default() });
        let o = orientation(yawed.direction, yawed.normal);
        assert!((o[2] - (0.5 + 0.4 / std::f32::consts::PI)).abs() < 0.01, "yaw {o:?}");
        assert!(yawed.normal[0] > 0.3, "palm turns right: {:?}", yawed.normal);
    }

    #[test]
    fn pinch_fist_curl_and_openness() {
        let open = measure(&hand(Handedness::Right, [0.5; 3], &DemoShape::default()));
        assert!(open.pinch < 0.05 && open.fist < 0.05, "{open:?}");
        assert!(open.openness > 0.8, "{open:?}");
        assert!((open.spread - 0.5).abs() < 0.05, "{open:?}");
        let pinched = measure(&hand(Handedness::Right, [0.5; 3], &DemoShape { pinch: 1.0, ..DemoShape::default() }));
        assert!(pinched.pinch > 0.95, "{pinched:?}");
        let fist = measure(&hand(Handedness::Left, [0.5; 3], &DemoShape { curl: [1.0; 5], ..DemoShape::default() }));
        assert!(fist.fist > 0.9, "{fist:?}");
        assert!(fist.openness < 0.35, "{fist:?}");
        let half = measure(&hand(Handedness::Left, [0.5; 3], &DemoShape { curl: [0.0, 0.5, 0.0, 1.0, 0.0], ..DemoShape::default() }));
        assert!((half.curl[1] - 0.5).abs() < 0.05, "{half:?}");
        assert!(half.curl[2] < 0.05 && half.curl[3] > 0.95 && half.curl[4] < 0.05, "{half:?}");
        // Curls do not depend on the orientation.
        let turned = measure(&hand(
            Handedness::Left,
            [0.5; 3],
            &DemoShape { curl: [0.0, 0.5, 0.0, 1.0, 0.0], roll: 1.0, pitch: -1.2, yaw: 0.3, ..DemoShape::default() },
        ));
        for f in 0..5 {
            assert!((turned.curl[f] - half.curl[f]).abs() < 1e-3);
        }
    }

    #[test]
    fn pinch_and_fist_gates_with_press_and_release() {
        let s = sharp();
        let shaped = |pinch: f32, curl: f32| hand(Handedness::Right, [0.5; 3], &DemoShape { pinch, curl: [curl; 5], ..DemoShape::default() });
        let frames: Vec<HandFrame> = [(0.0, 0.0), (1.0, 0.0), (1.0, 0.0), (0.0, 1.0), (0.0, 1.0), (0.0, 0.0)]
            .iter()
            .enumerate()
            .map(|(i, &(p, c))| frame_of(i as f64 / 60.0, &[shaped(p, c)]))
            .collect();
        let out = run(&s, &frames);
        let col = |name: &str| out.iter().map(|c| value(c, name)).collect::<Vec<_>>();
        assert_eq!(col("r_pinch_press"), [0.0, 1.0, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(col("r_pinch_gate"), [0.0, 1.0, 1.0, 0.0, 0.0, 0.0]);
        assert_eq!(col("r_pinch_release"), [0.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
        assert_eq!(col("r_fist_press"), [0.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
        assert_eq!(col("r_fist_gate"), [0.0, 0.0, 0.0, 1.0, 1.0, 0.0]);
        assert_eq!(col("r_fist_release"), [0.0, 0.0, 0.0, 0.0, 0.0, 1.0]);
        // The first visible hand mirrors the right one.
        assert_eq!(col("a_fist_gate"), col("r_fist_gate"));
        assert_eq!(col("l_fist_gate"), [0.0; 6]);
    }

    #[test]
    fn swipe_detection_with_cooldown() {
        let s = sharp();
        // At rest, then a fast move to the right (3 units/s), then rest, then a fast move down.
        let mut x = 0.3f32;
        let mut y = 0.6f32;
        let mut frames = Vec::new();
        for i in 0..60 {
            if (10..20).contains(&i) {
                x += 3.0 / FPS;
            }
            if (40..50).contains(&i) {
                y -= 3.0 / FPS;
            }
            frames.push(frame_of(i as f64 / 60.0, &[hand(Handedness::Left, [x, y, 0.5], &DemoShape::default())]));
        }
        let out = run(&s, &frames);
        let count = |name: &str| out.iter().map(|c| value(c, name)).sum::<f32>();
        assert_eq!(count("l_swipe_right"), 1.0);
        assert_eq!(count("l_swipe_down"), 1.0);
        assert_eq!(count("l_swipe_left") + count("l_swipe_up"), 0.0);
        assert_eq!(count("a_swipe_right"), 1.0);
        assert_eq!(count("l_tap"), 0.0, "a whole hand move is not a tap");
        let vx = out[15].iter().find(|(n, _)| n == "l_vel_x").unwrap().1;
        assert!((vx - 3.0).abs() < 0.3, "velocity {vx}");
        // Mirrored: the same move is a swipe left.
        let mirrored = HandSettings { space: HandSpace { mirror_x: true, ..HandSpace::default() }, ..s };
        let out = run(&mirrored, &frames);
        assert_eq!(out.iter().map(|c| value(c, "l_swipe_left")).sum::<f32>(), 1.0);
    }

    #[test]
    fn a_finger_poke_is_a_tap() {
        let s = sharp();
        let mut frames = Vec::new();
        for i in 0..40 {
            let mut h = hand(Handedness::Right, [0.5; 3], &DemoShape::default());
            // The index tip pokes toward the screen for 6 frames (1 unit/s), then comes back.
            let poke = match i {
                10..16 => (i - 9) as f32,
                16..22 => (21 - i) as f32,
                _ => 0.0,
            };
            h.joints[joint::INDEX_TIP][2] -= poke / FPS;
            frames.push(frame_of(i as f64 / 60.0, &[h]));
        }
        let out = run(&s, &frames);
        let taps: Vec<usize> = out.iter().enumerate().filter(|(_, c)| value(c, "r_tap") == 1.0).map(|(i, _)| i).collect();
        assert_eq!(taps.len(), 1, "{taps:?}");
        assert!((10..16).contains(&taps[0]));
    }

    #[test]
    fn enter_leave_hold_and_rest() {
        let present = |i: usize| frame_of(i as f64 / 60.0, &[hand(Handedness::Left, [0.2, 0.8, 0.5], &DemoShape::default())]);
        let empty = |i: usize| frame_of(i as f64 / 60.0, &[]);
        let frames: Vec<HandFrame> = (0..40).map(|i| if (5..10).contains(&i) { present(i) } else { empty(i) }).collect();

        // Hold 0: leaves at the first frame without the hand, values held.
        let out = run(&sharp(), &frames);
        let col = |out: &Vec<Vec<(String, f32)>>, name: &str| out.iter().map(|c| value(c, name)).collect::<Vec<_>>();
        let enter = col(&out, "l_enter");
        let leave = col(&out, "l_leave");
        assert_eq!(enter.iter().sum::<f32>(), 1.0);
        assert_eq!(enter[5], 1.0);
        assert_eq!(leave.iter().sum::<f32>(), 1.0);
        assert_eq!(leave[10], 1.0);
        assert_eq!(col(&out, "a_enter")[5], 1.0);
        assert_eq!(col(&out, "a_leave")[10], 1.0);
        assert_eq!(col(&out, "l_presence")[9], 1.0);
        assert_eq!(col(&out, "l_presence")[10], 0.0);
        assert!((col(&out, "l_palm_x")[39] - 0.2).abs() < 1e-3, "held");
        assert_eq!(col(&out, "hands_count")[7], 1.0);

        // Hold 0.09 s: the hand stays present for 5 more frames after the loss.
        let held = HandSettings { hold: 0.09, ..sharp() };
        let out = run(&held, &frames);
        assert_eq!(col(&out, "l_leave").iter().position(|v| *v == 1.0), Some(15));
        assert_eq!(col(&out, "l_presence")[14], 1.0);

        // Return to rest.
        let rest = HandSettings { rest_on_loss: true, ..sharp() };
        let out = run(&rest, &frames);
        assert!((col(&out, "l_palm_x")[39] - 0.5).abs() < 1e-3, "rest");
        assert!((col(&out, "l_palm_y")[8] - 0.8).abs() < 1e-3);

        // A silent source (no frame at all) also loses the hand after 0.25 s.
        let mut t = HandTracker::default();
        t.update(Some(&present(0)), &sharp(), 1.0 / FPS);
        let mut left_at = None;
        for i in 1..60 {
            let c = t.update(None, &sharp(), 1.0 / FPS);
            if value(&c, "l_leave") == 1.0 {
                left_at = Some(i);
            }
        }
        assert!(left_at.is_some_and(|i| (14..18).contains(&i)), "{left_at:?}");
    }

    #[test]
    fn two_hand_distance_angle_and_midpoint() {
        let l = hand(Handedness::Left, [0.2, 0.4, 0.5], &DemoShape::default());
        let r = hand(Handedness::Right, [0.8, 0.4, 0.5], &DemoShape::default());
        let out = run(&sharp(), &[frame_of(0.0, &[r.clone(), l.clone()])]);
        let c = &out[0];
        assert_eq!(value(c, "hands_count"), 2.0);
        assert!((value(c, "hands_distance") - 0.6).abs() < 1e-4);
        assert!((value(c, "hands_angle") - 0.5).abs() < 1e-4);
        assert!((value(c, "hands_x") - 0.5).abs() < 1e-4);
        assert!((value(c, "l_palm_x") - 0.2).abs() < 1e-4 && (value(c, "r_palm_x") - 0.8).abs() < 1e-4);
        // Right hand higher: positive angle.
        let r2 = hand(Handedness::Right, [0.8, 1.0, 0.5], &DemoShape::default());
        let out = run(&sharp(), &[frame_of(0.0, &[l.clone(), r2])]);
        assert!((value(&out[0], "hands_angle") - 0.625).abs() < 1e-3);
        // Two hands labelled right are split by their position.
        let mut l_as_r = l.clone();
        l_as_r.handedness = Handedness::Right;
        let out = run(&sharp(), &[frame_of(0.0, &[r, l_as_r])]);
        assert!((value(&out[0], "l_palm_x") - 0.2).abs() < 1e-4);
    }

    #[test]
    fn interaction_volume_and_smoothing() {
        let space = HandSpace { min: [0.25, 0.0, 0.0], max: [0.75, 1.0, 1.0], mirror_x: false };
        let s = HandSettings { space, ..sharp() };
        let out = run(&s, &[frame_of(0.0, &[hand(Handedness::Left, [0.375, 0.5, 0.5], &DemoShape::default())])]);
        assert!((value(&out[0], "l_palm_x") - 0.25).abs() < 1e-4);
        // Smoothing: same result at 30 and 120 evaluations per second.
        let smooth = HandSettings { smoothing: 0.2, ..sharp() };
        let at = |fps: usize| {
            let mut t = HandTracker::default();
            let a = frame_of(0.0, &[hand(Handedness::Left, [0.2, 0.5, 0.5], &DemoShape::default())]);
            t.update(Some(&a), &smooth, 0.0);
            let mut c = Vec::new();
            for i in 1..=fps / 2 {
                let b = frame_of(i as f64 / fps as f64, &[hand(Handedness::Left, [0.8, 0.5, 0.5], &DemoShape::default())]);
                c = t.update(Some(&b), &smooth, 1.0 / fps as f32);
            }
            value(&c, "l_palm_x")
        };
        let (a, b) = (at(30), at(120));
        assert!((a - b).abs() < 1e-3, "{a} {b}");
        assert!((a - (0.8 - 0.6 * (-2.5f32).exp())).abs() < 1e-3, "{a}");
    }

    #[test]
    fn the_demo_is_deterministic_and_plays_every_gesture() {
        assert_eq!(demo::frame(3.21), demo::frame(3.21));
        let s = HandSettings::default();
        let mut t = HandTracker::default();
        let mut seen = std::collections::BTreeMap::<String, f32>::new();
        for i in 0..(16 * 60) {
            let f = demo::frame(i as f64 / 60.0);
            for (n, v) in t.update(Some(&f), &s, 1.0 / 60.0) {
                *seen.entry(n).or_default() += v;
            }
        }
        for g in ["l_pinch_press", "l_pinch_release", "l_swipe_right", "r_fist_press", "r_fist_release", "r_leave", "r_enter"] {
            assert!(seen[g] >= 1.0, "{g} never fired");
        }
    }

    /// Renders through [`HandSourceNode`] with a hand-built context: channels and skeleton.
    #[test]
    fn a_source_node_publishes_channels_and_draws_the_skeleton() {
        use projekt_graph::{NodeId, NodeKindDef, ParamValue, TextureFormat};
        let Some(e) = crate::tests::engine() else { return };
        let (device, queue) = (e.device(), e.queue());
        // Built by hand: `NodeKindDef::new` would look up the label of this test kind.
        let def = shared::source_node(NodeKindDef {
            id: "channels.hands_test".into(),
            label: String::new(),
            category: String::new(),
            inputs: vec![],
            outputs: vec![],
            params: vec![],
            framing: None,
            structural: false,
            channels: vec![],
            growing_input: String::new(),
            statefulness: Default::default(),
        });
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
        #[derive(Default)]
        struct NoDevice;
        impl HandSource for NoDevice {
            fn poll(&mut self, _ctx: &mut Context<'_>) -> Result<Option<HandFrame>, String> {
                Ok(None)
            }
        }
        let (w, h) = (96u32, 64u32);
        let output = crate::create_texture(device, w, h, TextureFormat::Rgba8, "test.hands");
        let mut resources = crate::operator::Resources::new(device);
        let (inputs, states, pending) = (Default::default(), Default::default(), Default::default());
        let mut op = HandSourceNode::<NoDevice>::default();
        let mut enc = device.create_command_encoder(&Default::default());
        let result = {
            let mut ctx = Context {
                device,
                queue,
                encoder: &mut enc,
                node: node.id,
                params: Params::new(&node, Some(&def)),
                time: 1.0,
                dt: 1.0 / 60.0,
                output: Some(&output),
                project_resolution: [w, h],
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
        let OpResult::ChannelsAndImage(channels) = result else { panic!("{result:?}") };
        assert_eq!(value(&channels, "l_presence"), 1.0);
        assert_eq!(value(&channels, "r_presence"), 1.0);
        assert_eq!(value(&channels, "hands_count"), 2.0);
        let extras = op.secondary_textures();
        assert_eq!(extras.len(), 1);
        assert_eq!(extras[0].0, shared::SKELETON);

        let row = (w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (row * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        enc.copy_texture_to_buffer(
            output.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) },
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        queue.submit(Some(enc.finish()));
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let data = buffer.slice(..).get_mapped_range().unwrap();
        let pixel = |x: u32, y: u32| -> [u8; 4] { data[(y * row + x * 4) as usize..][..4].try_into().unwrap() };
        let (mut left, mut right, mut opaque) = (0, 0, 0);
        for y in 0..h {
            for x in 0..w {
                let p = pixel(x, y);
                if p[3] > 128 {
                    opaque += 1;
                    if x < w / 2 && p[2] > p[0] {
                        left += 1;
                    }
                    if x >= w / 2 && p[0] > p[2] {
                        right += 1;
                    }
                }
            }
        }
        assert!(left > 20 && right > 20, "left {left}, right {right}");
        assert!(opaque < (w * h / 3) as usize, "mostly transparent background: {opaque}");
        assert_eq!(pixel(0, 0)[3], 0, "transparent corner");
    }
}
