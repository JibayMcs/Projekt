//! `channels.constant`: several named channels with a fixed value. The `channels` parameter
//! follows the form `name = value`, separated by `;` (or a newline).

use crate::{Context, Operator, OpResult, operator};

#[derive(Default)]
struct Constant;

/// Reads `name = value; name2 = value2`. A malformed line is an error carried by the node.
fn parse_channels(text: &str) -> Result<Vec<(String, f32)>, String> {
    let mut channels = Vec::new();
    for piece in text.split([';', '\n']).map(str::trim).filter(|m| !m.is_empty()) {
        let (name, value) = piece.split_once('=').ok_or_else(|| projekt_i18n::t!("engine.channels.constant.missing_equals", piece = piece))?;
        let name = name.trim();
        if name.is_empty() {
            return Err(projekt_i18n::t!("engine.channels.constant.missing_name", piece = piece));
        }
        let value: f32 = value.trim().parse().map_err(|_| projekt_i18n::t!("engine.channels.constant.unreadable_value", piece = piece))?;
        if !value.is_finite() {
            return Err(projekt_i18n::t!("engine.channels.constant.not_finite", piece = piece));
        }
        channels.push((name.to_string(), value));
    }
    Ok(channels)
}

impl Operator for Constant {
    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        parse_channels(&ctx.params.text("channels")).map(OpResult::Channels)
    }
}

operator!("channels.constant", Constant);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    #[test]
    fn several_named_channels() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "channels.constant");
        param(&mut g, c, "channels", ParamValue::Text("x = 0.5; y = -2 ;\nz=3".into()));
        e.evaluate(g.graph(), 0.0, &[c]).unwrap();
        assert_eq!(e.channels(c), [("x".to_string(), 0.5), ("y".to_string(), -2.0), ("z".to_string(), 3.0)]);
        assert!(e.error(c).is_none());
    }

    #[test]
    fn invalid_line_reported() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "channels.constant");
        param(&mut g, c, "channels", ParamValue::Text("x = 1; y".into()));
        e.evaluate(g.graph(), 0.0, &[c]).unwrap();
        assert!(e.error(c).unwrap().contains("« = »"));
    }
}
