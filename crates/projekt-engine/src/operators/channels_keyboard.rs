//! `channels.keyboard`: one channel per key of the `keys` list (space separated, names as in
//! `crate::InputFrame`: `a`, `1`, `space`, `up`, `shift`...). `toggle` mode flips the channel at
//! each key press; `hold` mode gives 1 while the key is down. The application only reports keys
//! when the output window or the editor has the keyboard focus.

use std::collections::BTreeMap;

use crate::{Context, OpResult, Operator, operator};

#[derive(Default)]
struct Keyboard {
    /// Toggle state of each key (toggle mode).
    toggled: BTreeMap<String, bool>,
    /// Frame whose presses were last handled: a frame is handled once.
    last_serial: Option<u64>,
}

/// Key names of the `keys` parameter, lowercase, without duplicates, in order.
fn key_names(text: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for key in text.split_whitespace().map(str::to_lowercase) {
        if !names.contains(&key) {
            names.push(key);
        }
    }
    names
}

impl Operator for Keyboard {
    fn time_dependent(&self, _params: &crate::Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let keys = key_names(&ctx.params.text("keys"));
        let input = ctx.input_frame();
        let fresh = self.last_serial != Some(input.serial);
        self.last_serial = Some(input.serial);
        let hold = ctx.params.int("mode") == 1;
        let output = keys
            .iter()
            .map(|key| {
                let value = if hold {
                    input.keys_down.iter().any(|d| d.eq_ignore_ascii_case(key))
                } else {
                    if fresh && input.keys_pressed.iter().any(|p| p.eq_ignore_ascii_case(key)) {
                        let state = self.toggled.entry(key.clone()).or_insert(false);
                        *state = !*state;
                    }
                    self.toggled.get(key).copied().unwrap_or(false)
                };
                (key.clone(), if value { 1.0 } else { 0.0 })
            })
            .collect();
        Ok(OpResult::Channels(output))
    }
}

operator!("channels.keyboard", Keyboard);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use crate::InputFrame;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn channel(e: &crate::Engine, n: NodeId, name: &str) -> f32 {
        e.channels(n).iter().find(|(k, _)| k == name).unwrap().1
    }

    fn frame(serial: u64, down: &[&str], pressed: &[&str]) -> InputFrame {
        InputFrame {
            serial,
            keys_down: down.iter().map(|s| s.to_string()).collect(),
            keys_pressed: pressed.iter().map(|s| s.to_string()).collect(),
            ..InputFrame::default()
        }
    }

    #[test]
    fn names_are_lowercase_and_unique() {
        assert_eq!(super::key_names("A s  a SPACE"), vec!["a", "s", "space"]);
    }

    #[test]
    fn hold_mode_follows_the_keys_down() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let k = add_node(&mut g, "channels.keyboard");
        param(&mut g, k, "keys", ParamValue::Text("a s".into()));
        param(&mut g, k, "mode", ParamValue::Int(1));
        e.set_input(frame(1, &["a"], &[]));
        e.evaluate(g.graph(), 0.0, &[k]).unwrap();
        assert_eq!((channel(&e, k, "a"), channel(&e, k, "s")), (1.0, 0.0));
        e.set_input(frame(2, &[], &[]));
        e.evaluate(g.graph(), 1.0, &[k]).unwrap();
        assert_eq!(channel(&e, k, "a"), 0.0);
    }

    #[test]
    fn toggle_mode_flips_at_each_press_once_per_frame() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let k = add_node(&mut g, "channels.keyboard");
        param(&mut g, k, "keys", ParamValue::Text("space".into()));
        e.set_input(frame(1, &["space"], &["space"]));
        e.evaluate(g.graph(), 0.0, &[k]).unwrap();
        assert_eq!(channel(&e, k, "space"), 1.0);
        // Same frame evaluated again at another instant: no second flip.
        e.evaluate(g.graph(), 0.5, &[k]).unwrap();
        assert_eq!(channel(&e, k, "space"), 1.0);
        e.set_input(frame(2, &[], &[]));
        e.evaluate(g.graph(), 1.0, &[k]).unwrap();
        assert_eq!(channel(&e, k, "space"), 1.0);
        e.set_input(frame(3, &[], &["Space"]));
        e.evaluate(g.graph(), 2.0, &[k]).unwrap();
        assert_eq!(channel(&e, k, "space"), 0.0);
    }

    #[test]
    fn no_focus_no_keys() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let k = add_node(&mut g, "channels.keyboard");
        param(&mut g, k, "keys", ParamValue::Text("a".into()));
        param(&mut g, k, "mode", ParamValue::Int(1));
        e.set_input(InputFrame::default());
        e.evaluate(g.graph(), 0.0, &[k]).unwrap();
        assert_eq!(channel(&e, k, "a"), 0.0);
    }
}
