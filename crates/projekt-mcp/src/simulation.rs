//! What an offline render simulates: tempo, Projekt Link slots and warmup. Shared by the tool
//! `snapshot_at` and by the command line (`--snapshot`, `--export`).

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::Value;

/// Number of Projekt Link slots (`projekt_link::SLOTS`).
pub const LINK_SLOTS: u8 = 16;
/// Accepted tempos, in quarter notes per minute.
pub const BPM_RANGE: std::ops::RangeInclusive<f64> = 1.0..=999.0;
/// Longest warmup, in seconds.
pub const MAX_WARMUP: f64 = 600.0;

/// Channels of a simulated slot that can be given as values: the analysis channels (names of
/// `audio.analysis`), the levels of `ableton.level` and the eight macros.
pub const SLOT_CHANNELS: [&str; 17] = [
    "bass", "mids", "treble", "level", "bass_attack", "mids_attack", "treble_attack", "rms", "peak", "macro1", "macro2",
    "macro3", "macro4", "macro5", "macro6", "macro7", "macro8",
];

/// Options of an offline render; everything absent keeps the default behaviour.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SimulationOptions {
    /// Tempo of the simulated transport (absent: the tempo of the scene, else 120).
    pub bpm: Option<f64>,
    /// Simulated Projekt Link FX slots.
    pub link_slots: Vec<LinkSlot>,
    /// Seconds simulated before the requested instant, to replay the state of the nodes.
    pub warmup: Option<f64>,
}

/// One simulated Projekt Link slot.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkSlot {
    /// 1 to [`LINK_SLOTS`].
    pub slot: u8,
    pub source: LinkSource,
}

/// Values of a channel over the song: `(seconds, value)` keys in time order.
pub type Keys = Vec<(f64, f32)>;

#[derive(Debug, Clone, PartialEq)]
pub enum LinkSource {
    /// Audio file (stem) analyzed like the FX plugin does, or `.json` file of values.
    File(PathBuf),
    /// Values by channel name (see [`SLOT_CHANNELS`]).
    Values(BTreeMap<String, Keys>),
}

/// Why a JSON of slot values is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValuesError {
    /// Not a non-empty object.
    NotAnObject,
    /// Unknown channel name.
    UnknownChannel(String),
    /// The value of this channel is neither a number nor a list of `[seconds, value]`.
    BadKeys(String),
}

impl std::fmt::Display for ValuesError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotAnObject => write!(f, "slot values: a non-empty JSON object is expected"),
            Self::UnknownChannel(c) => write!(f, "slot values: unknown channel \"{c}\" (channels: {})", SLOT_CHANNELS.join(", ")),
            Self::BadKeys(c) => write!(f, "slot values: channel \"{c}\" expects a number or a list of [seconds, value]"),
        }
    }
}

/// Reads `{"level": 0.5, "bass": [[0, 0], [2.5, 1]]}`: a number is a constant, a list gives
/// keys in song seconds (linear in between, held before the first and after the last).
pub fn parse_values(value: &Value) -> Result<LinkSource, ValuesError> {
    let object = value.as_object().filter(|o| !o.is_empty()).ok_or(ValuesError::NotAnObject)?;
    let mut channels = BTreeMap::new();
    for (name, v) in object {
        if !SLOT_CHANNELS.contains(&name.as_str()) {
            return Err(ValuesError::UnknownChannel(name.clone()));
        }
        let bad = || ValuesError::BadKeys(name.clone());
        let mut keys: Keys = match v {
            Value::Number(n) => vec![(0.0, n.as_f64().ok_or_else(bad)? as f32)],
            Value::Array(list) if !list.is_empty() => list
                .iter()
                .map(|key| match key.as_array().map(Vec::as_slice) {
                    Some([t, v]) => Ok((t.as_f64().ok_or_else(bad)?, v.as_f64().ok_or_else(bad)? as f32)),
                    _ => Err(bad()),
                })
                .collect::<Result<_, _>>()?,
            _ => return Err(bad()),
        };
        keys.sort_by(|a, b| a.0.total_cmp(&b.0));
        channels.insert(name.clone(), keys);
    }
    Ok(LinkSource::Values(channels))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn constants_and_keys_are_read() {
        let LinkSource::Values(v) = parse_values(&json!({"level": 0.5, "bass": [[2, 1], [0, 0]]})).unwrap() else {
            panic!("values expected")
        };
        assert_eq!(v["level"], vec![(0.0, 0.5)]);
        assert_eq!(v["bass"], vec![(0.0, 0.0), (2.0, 1.0)]);
        assert_eq!(parse_values(&json!({})), Err(ValuesError::NotAnObject));
        assert_eq!(parse_values(&json!(3)), Err(ValuesError::NotAnObject));
        assert_eq!(parse_values(&json!({"volume": 1})), Err(ValuesError::UnknownChannel("volume".into())));
        assert_eq!(parse_values(&json!({"level": [[1]]})), Err(ValuesError::BadKeys("level".into())));
        assert_eq!(parse_values(&json!({"level": "x"})), Err(ValuesError::BadKeys("level".into())));
    }
}
