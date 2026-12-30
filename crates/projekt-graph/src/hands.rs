//! Shared definition of the hand tracking source nodes (Ultraleap, camera): the same
//! outputs, channels and parameters for every source, so that a patch built on one source
//! works unchanged on the other.
//!
//! A source node is declared with [`source_node`]:
//!
//! ```ignore
//! fn definition() -> NodeKindDef {
//!     hands::source_node(NodeKindDef::new("channels.hands_leap", "channels"))
//!         .with_param(/* parameters specific to the source */)
//! }
//! ```
//!
//! It gets:
//! - a Channels output `output` with every channel of [`channel_names`] (stable names, present
//!   whether or not hands are visible);
//! - a Texture output `skeleton` (the hands drawn by the engine, see `projekt_engine::hands`);
//! - the common parameters ([`PARAMS`], ids starting with `hand_`, and `demo`).
//!
//! The computation lives in `projekt_engine::hands`, which reads the same constants.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType};

/// Channels output of a hand source.
pub const OUTPUT: &str = "output";
/// Texture output of a hand source: the skeleton of the hands.
pub const SKELETON: &str = "skeleton";

/// Per-hand channel prefixes: left hand, right hand, and the first visible hand (`a_`, kept
/// as long as that hand stays visible: handy for one-hand play).
pub const HAND_PREFIXES: [&str; 3] = ["l_", "r_", "a_"];

/// Finger names, in the MediaPipe order (thumb to pinky).
pub const FINGERS: [&str; 5] = ["thumb", "index", "middle", "ring", "pinky"];

/// Continuous per-hand channels, before the fingertips and curls (see [`channel_names`]).
pub const HAND_VALUES: [&str; 12] =
    ["presence", "confidence", "palm_x", "palm_y", "palm_z", "roll", "pitch", "yaw", "vel_x", "vel_y", "vel_z", "speed"];

/// Pose measures of a hand (0..1), after the fingertips.
pub const HAND_MEASURES: [&str; 3] = ["pinch", "fist", "openness"];

/// Per-hand gesture channels: pulses (1 for one evaluation) and gates (1 while held).
pub const HAND_GESTURES: [&str; 13] = [
    "tap",
    "swipe_left",
    "swipe_right",
    "swipe_up",
    "swipe_down",
    "pinch_press",
    "pinch_release",
    "pinch_gate",
    "fist_press",
    "fist_release",
    "fist_gate",
    "enter",
    "leave",
];

/// Two-hand channels: number of visible hands, distance between the palms, angle of the line
/// from the left palm to the right palm (0.5 = horizontal), midpoint of the palms.
pub const TWO_HAND: [&str; 6] = ["hands_count", "hands_distance", "hands_angle", "hands_x", "hands_y", "hands_z"];

/// Per-hand channel suffixes, in output order: [`HAND_VALUES`], fingertips (`thumb_x`...),
/// [`HAND_MEASURES`], curls (`curl_thumb`...), `spread`, [`HAND_GESTURES`].
pub fn hand_suffixes() -> Vec<String> {
    let mut v: Vec<String> = HAND_VALUES.iter().map(|s| s.to_string()).collect();
    for f in FINGERS {
        for axis in ["x", "y", "z"] {
            v.push(format!("{f}_{axis}"));
        }
    }
    v.extend(HAND_MEASURES.iter().map(|s| s.to_string()));
    v.extend(FINGERS.iter().map(|f| format!("curl_{f}")));
    v.push("spread".to_string());
    v.extend(HAND_GESTURES.iter().map(|s| s.to_string()));
    v
}

/// Every channel of a hand source, in output order: the per-hand channels for `l_`, `r_` then
/// `a_`, then the [`TWO_HAND`] channels.
pub fn channel_names() -> Vec<String> {
    let suffixes = hand_suffixes();
    let mut v = Vec::with_capacity(suffixes.len() * HAND_PREFIXES.len() + TWO_HAND.len());
    for p in HAND_PREFIXES {
        v.extend(suffixes.iter().map(|s| format!("{p}{s}")));
    }
    v.extend(TWO_HAND.iter().map(|s| s.to_string()));
    v
}

/// Ids of the common parameters.
pub mod param {
    /// Synthetic hands (`projekt_engine::hands::demo`) instead of the device.
    pub const DEMO: &str = "demo";
    /// One-pole smoothing time constant of the continuous channels, in seconds (0 = none).
    pub const SMOOTHING: &str = "hand_smoothing";
    /// Interaction volume, lower corner, in the raw unit cube of the source (Vec3).
    pub const VOLUME_MIN: &str = "hand_volume_min";
    /// Interaction volume, upper corner, in the raw unit cube of the source (Vec3).
    pub const VOLUME_MAX: &str = "hand_volume_max";
    /// Mirrors X (x becomes 1 - x).
    pub const MIRROR_X: &str = "hand_mirror_x";
    /// Grace time before a lost hand leaves, in seconds.
    pub const HOLD: &str = "hand_hold";
    /// What the channels of a hand that left do: 0 hold their last values, 1 return to rest.
    pub const ON_LOSS: &str = "hand_on_loss";
    pub const PINCH_ON: &str = "hand_pinch_on";
    pub const PINCH_OFF: &str = "hand_pinch_off";
    pub const FIST_ON: &str = "hand_fist_on";
    pub const FIST_OFF: &str = "hand_fist_off";
    /// Palm speed that triggers a swipe, in hand space units per second.
    pub const SWIPE_SPEED: &str = "hand_swipe_speed";
    /// Index fingertip speed, relative to the palm, that triggers a tap (units per second).
    pub const TAP_SPEED: &str = "hand_tap_speed";
    /// Minimum time between two swipes (or two taps) of the same hand, in seconds.
    pub const COOLDOWN: &str = "hand_cooldown";
    /// Skeleton drawing: left hand color, right hand color, background (alpha 0 = transparent).
    pub const LEFT_COLOR: &str = "hand_left_color";
    pub const RIGHT_COLOR: &str = "hand_right_color";
    pub const BACKGROUND: &str = "hand_background";
    /// Skeleton drawing: bone width and joint radius, in pixels.
    pub const LINE_WIDTH: &str = "hand_line_width";
    pub const JOINT_RADIUS: &str = "hand_joint_radius";
}

/// Ids of the common parameters, in declaration order.
pub const PARAMS: [&str; 19] = [
    param::DEMO,
    param::SMOOTHING,
    param::VOLUME_MIN,
    param::VOLUME_MAX,
    param::MIRROR_X,
    param::HOLD,
    param::ON_LOSS,
    param::PINCH_ON,
    param::PINCH_OFF,
    param::FIST_ON,
    param::FIST_OFF,
    param::SWIPE_SPEED,
    param::TAP_SPEED,
    param::COOLDOWN,
    param::LEFT_COLOR,
    param::RIGHT_COLOR,
    param::BACKGROUND,
    param::LINE_WIDTH,
    param::JOINT_RADIUS,
];

/// Common parameters of the hand sources, with their defaults.
pub fn common_params() -> Vec<ParamDef> {
    let float = |id: &str, v: f32, min: f32, max: f32| ParamDef::new(id, ParamValue::Float(v)).range(min, max);
    vec![
        ParamDef::new(param::DEMO, ParamValue::Bool(false)),
        float(param::SMOOTHING, 0.05, 0.0, 2.0).unit("s"),
        ParamDef::new(param::VOLUME_MIN, ParamValue::Vec3([0.0, 0.0, 0.0])),
        ParamDef::new(param::VOLUME_MAX, ParamValue::Vec3([1.0, 1.0, 1.0])),
        ParamDef::new(param::MIRROR_X, ParamValue::Bool(false)),
        float(param::HOLD, 0.15, 0.0, 5.0).unit("s"),
        ParamDef::new(param::ON_LOSS, ParamValue::Int(0)).choices(2),
        float(param::PINCH_ON, 0.8, 0.0, 1.0),
        float(param::PINCH_OFF, 0.6, 0.0, 1.0),
        float(param::FIST_ON, 0.75, 0.0, 1.0),
        float(param::FIST_OFF, 0.55, 0.0, 1.0),
        float(param::SWIPE_SPEED, 1.5, 0.05, 20.0),
        float(param::TAP_SPEED, 0.5, 0.05, 20.0),
        float(param::COOLDOWN, 0.3, 0.0, 5.0).unit("s"),
        ParamDef::new(param::LEFT_COLOR, ParamValue::Color([0.2, 0.6, 1.0, 1.0])),
        ParamDef::new(param::RIGHT_COLOR, ParamValue::Color([1.0, 0.45, 0.15, 1.0])),
        ParamDef::new(param::BACKGROUND, ParamValue::Color([0.0, 0.0, 0.0, 0.0])),
        float(param::LINE_WIDTH, 3.0, 0.5, 64.0).unit("px"),
        float(param::JOINT_RADIUS, 5.0, 0.5, 64.0).unit("px"),
    ]
}

/// Adds the outputs, channels and common parameters of a hand source to `def` (category
/// `channels`). The source then adds its own parameters.
pub fn source_node(def: NodeKindDef) -> NodeKindDef {
    let mut def = def.with_output(OUTPUT, PortType::Channels).with_output(SKELETON, PortType::Texture);
    for c in channel_names() {
        def = def.with_channel(&c);
    }
    for p in common_params() {
        def = def.with_param(p);
    }
    def
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_names_are_unique_and_stable() {
        let names = channel_names();
        let set: std::collections::BTreeSet<_> = names.iter().collect();
        assert_eq!(set.len(), names.len(), "duplicate channel names");
        assert_eq!(names.len(), hand_suffixes().len() * 3 + TWO_HAND.len());
        for n in ["l_presence", "r_pinch", "a_swipe_left", "l_index_x", "r_curl_pinky", "a_spread", "hands_distance"] {
            assert!(names.iter().any(|c| c == n), "{n} missing");
        }
    }

    #[test]
    fn a_source_has_channels_and_skeleton_outputs_and_the_common_parameters() {
        // Built by hand: `NodeKindDef::new` would look up the label of this test kind.
        let def = source_node(NodeKindDef {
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
        assert_eq!(def.outputs[0].name, OUTPUT);
        assert_eq!(def.outputs[0].type_, PortType::Channels);
        assert_eq!(def.output(SKELETON).map(|p| p.type_), Some(PortType::Texture));
        assert!(def.produces_texture());
        assert_eq!(def.channels, channel_names());
        let ids: Vec<&str> = def.params.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, PARAMS);
        for p in &def.params {
            assert!(!p.label.is_empty() && !p.label.starts_with("param."), "label of {} missing: {}", p.id, p.label);
            assert!(p.choices.iter().all(|c| !c.starts_with("param.")), "choices of {} missing", p.id);
        }
    }
}
