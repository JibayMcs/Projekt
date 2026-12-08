//! Channels received from the network (`channels.websocket_in`, `channels.http_in`): parsing of
//! the messages and the store shared between a network thread and the render thread.
//!
//! A message is either a JSON object `{"name": value}` (numbers and booleans, other values are
//! ignored) or text `name=value`, one per line or separated by `;`. Names are reduced to
//! letters, digits and `_`, like the OSC addresses.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// Maximum number of distinct channels kept by a node.
pub const CHANNEL_LIMIT: usize = 1024;

/// Maximum size of a message or of a request body.
pub const MESSAGE_LIMIT: usize = 64 * 1024;

/// Maximum length of a channel name (longer ones are cut).
const NAME_LIMIT: usize = 64;

/// Channel name of a received name: surrounding spaces and leading `/` removed, every
/// character that is not a letter, a digit or `_` replaced by `_`.
pub fn channel_name(name: &str) -> String {
    name.trim()
        .trim_start_matches('/')
        .chars()
        .take(NAME_LIMIT)
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
        .collect()
}

fn text_value(value: &str) -> Option<f32> {
    match value.trim() {
        "true" => Some(1.0),
        "false" => Some(0.0),
        number => number.parse().ok(),
    }
}

fn json_value(value: &serde_json::Value) -> Option<f32> {
    match value {
        serde_json::Value::Number(n) => n.as_f64().map(|v| v as f32),
        serde_json::Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        _ => None,
    }
}

/// Channels of a message. `None` if it holds none (invalid JSON, no `name=value`, only values
/// that are not finite numbers).
pub fn parse_message(text: &str) -> Option<Vec<(String, f32)>> {
    let text = text.trim();
    let pairs: Vec<(String, f32)> = if text.starts_with('{') {
        let object: serde_json::Map<String, serde_json::Value> = serde_json::from_str(text).ok()?;
        object.iter().filter_map(|(k, v)| Some((channel_name(k), json_value(v)?))).collect()
    } else {
        text.split(['\n', ';'])
            .filter_map(|item| item.split_once('='))
            .filter_map(|(k, v)| Some((channel_name(k), text_value(v)?)))
            .collect()
    };
    let pairs: Vec<_> = pairs.into_iter().filter(|(name, v)| !name.is_empty() && v.is_finite()).collect();
    (!pairs.is_empty()).then_some(pairs)
}

/// JSON object of channels (values that are not finite are left out).
pub fn to_json<'a>(channels: impl IntoIterator<Item = (&'a String, &'a f32)>) -> String {
    let object: serde_json::Map<String, serde_json::Value> = channels
        .into_iter()
        .filter_map(|(name, v)| {
            // Through the decimal form of the f32, so that 0.1 is not written 0.10000000149...
            let number: f64 = v.to_string().parse().ok()?;
            Some((name.clone(), serde_json::Number::from_f64(number)?.into()))
        })
        .collect();
    serde_json::Value::Object(object).to_string()
}

/// Channels received so far.
#[derive(Debug, Default)]
pub struct ChannelStore {
    values: BTreeMap<String, f32>,
    /// Incremented each time a value changes.
    version: u64,
    /// Messages that held no channel.
    unreadable: u64,
}

impl ChannelStore {
    pub fn apply(&mut self, pairs: Vec<(String, f32)>) {
        for (name, value) in pairs {
            if self.values.len() >= CHANNEL_LIMIT && !self.values.contains_key(&name) {
                continue;
            }
            if self.values.insert(name, value) != Some(value) {
                self.version += 1;
            }
        }
    }

    /// Applies a message; false (and counted) if it holds no channel.
    pub fn receive(&mut self, text: &str) -> bool {
        match parse_message(text) {
            Some(pairs) => {
                self.apply(pairs);
                true
            }
            None => {
                self.unreadable += 1;
                false
            }
        }
    }

    pub fn json(&self) -> String {
        to_json(&self.values)
    }
}

pub type SharedStore = Arc<Mutex<ChannelStore>>;

/// Render-thread side of a [`SharedStore`]: never waits for the network thread.
#[derive(Default)]
pub struct StoreReader {
    published: Option<u64>,
    unreadable: u64,
}

impl StoreReader {
    /// The channels if they changed since the last call (always at the first one).
    pub fn changes(&mut self, store: &SharedStore) -> Option<Vec<(String, f32)>> {
        let store = store.try_lock().ok()?;
        self.unreadable = store.unreadable;
        if self.published == Some(store.version) {
            return None;
        }
        self.published = Some(store.version);
        Some(store.values.iter().map(|(k, v)| (k.clone(), *v)).collect())
    }

    /// Messages without any channel, as of the last read.
    pub fn unreadable(&self) -> u64 {
        self.unreadable
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(list: &[(&str, f32)]) -> Vec<(String, f32)> {
        list.iter().map(|(n, v)| (n.to_string(), *v)).collect()
    }

    #[test]
    fn json_objects_keep_numbers_and_booleans() {
        let parsed = parse_message(r#" {"b": true, "fader/1": 0.5, "text": "x", "none": null, "list": [1]} "#);
        assert_eq!(parsed, Some(pairs(&[("b", 1.0), ("fader_1", 0.5)])));
        assert_eq!(parse_message("{\"a\": "), None);
        assert_eq!(parse_message("{}"), None);
        assert_eq!(parse_message("[1, 2]"), None);
    }

    #[test]
    fn text_messages_are_name_value_pairs() {
        assert_eq!(parse_message("x=0.25"), Some(pairs(&[("x", 0.25)])));
        assert_eq!(parse_message(" /a b = -2 ; on=true\noff=false\n"), Some(pairs(&[("a_b", -2.0), ("on", 1.0), ("off", 0.0)])));
        assert_eq!(parse_message("hello"), None);
        assert_eq!(parse_message("x=abc;=1;y=inf;z=NaN"), None);
        assert_eq!(parse_message(""), None);
    }

    #[test]
    fn the_store_publishes_changes_only_and_is_bounded() {
        let store = SharedStore::default();
        let mut reader = StoreReader::default();
        assert_eq!(reader.changes(&store), Some(Vec::new()));
        assert_eq!(reader.changes(&store), None);
        assert!(store.lock().unwrap().receive("b=0.1;a=2"));
        assert_eq!(reader.changes(&store), Some(pairs(&[("a", 2.0), ("b", 0.1)])));
        assert!(store.lock().unwrap().receive("a=2"));
        assert!(!store.lock().unwrap().receive("nothing"));
        assert_eq!(reader.changes(&store), None);
        assert_eq!(reader.unreadable(), 1);
        assert_eq!(store.lock().unwrap().json(), r#"{"a":2.0,"b":0.1}"#);
        store.lock().unwrap().apply((0..CHANNEL_LIMIT * 2).map(|i| (format!("c{i}"), 1.0)).collect());
        assert_eq!(store.lock().unwrap().values.len(), CHANNEL_LIMIT);
    }
}
