//! `channels.rename`: renames the channels whose name matches `from` (a comma separated list of
//! patterns, see `channels.select`; empty: every channel). The other channels keep their name,
//! and the values and the order never change.
//!
//! - Pattern mode: `to` is a comma separated list of new names, paired with the terms of `from`
//!   (the last one serves the remaining terms). Each `*` of a new name receives what the next `*`
//!   or range of the term matched. The first matching term wins.
//! - Prefix and suffix mode: `prefix` + name + `suffix`.
//! - Numbering mode: the matching channels are numbered from `start`, on at least `digits`
//!   digits; the number replaces the `*` of `to` (added at the end when `to` has none).
//!
//! Two channels never share a name: a later duplicate gets `_2`, `_3`...

use std::collections::HashSet;

use super::channels_select::{Pattern, terms};
use crate::{Context, OpResult, Operator, operator};

/// Settings of the node.
struct Rule {
    mode: i32,
    from: String,
    to: String,
    prefix: String,
    suffix: String,
    start: i64,
    digits: usize,
}

/// `template` with its `*` replaced by the captures, in order.
fn fill(template: &str, captures: &[&str]) -> String {
    let mut captures = captures.iter();
    let mut pieces = template.split('*');
    let mut name = pieces.next().unwrap_or_default().to_string();
    for piece in pieces {
        name.push_str(captures.next().copied().unwrap_or_default());
        name.push_str(piece);
    }
    name
}

fn rename(rule: &Rule, names: &[&str]) -> Vec<String> {
    let mut from: Vec<Pattern> = terms(&rule.from).map(Pattern::new).collect();
    if from.is_empty() {
        from.push(Pattern::new("*"));
    }
    let to: Vec<&str> = terms(&rule.to).collect();
    let mut number = rule.start;
    let mut used = HashSet::new();
    names
        .iter()
        .map(|name| {
            let found = from.iter().enumerate().find_map(|(i, p)| p.captures(name).map(|c| (i, c)));
            let new = match found {
                None => name.to_string(),
                Some(_) if rule.mode == 1 => format!("{}{name}{}", rule.prefix, rule.suffix),
                Some(_) if rule.mode == 2 => {
                    let n = format!("{number:0width$}", width = rule.digits);
                    number += 1;
                    let template = to.first().copied().unwrap_or("*");
                    if template.contains('*') { template.replace('*', &n) } else { format!("{template}{n}") }
                }
                Some((i, captures)) => match to.get(i).or(to.last()) {
                    Some(template) => fill(template, &captures),
                    None => name.to_string(),
                },
            };
            // An empty result (`to` made of `*` that matched nothing) keeps the old name.
            let new = if new.is_empty() { name.to_string() } else { new };
            let mut unique = new.clone();
            let mut k = 2;
            while !used.insert(unique.clone()) {
                unique = format!("{new}_{k}");
                k += 1;
            }
            unique
        })
        .collect()
}

#[derive(Default)]
struct Rename;

impl Operator for Rename {
    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let p = ctx.params;
        let rule = Rule {
            mode: p.int("mode"),
            from: p.text("from"),
            to: p.text("to"),
            prefix: p.text("prefix"),
            suffix: p.text("suffix"),
            start: i64::from(p.int("start").max(0)),
            digits: p.int("digits").clamp(1, 6) as usize,
        };
        let input = ctx.channels("input");
        let names: Vec<&str> = input.iter().map(|(n, _)| n.as_str()).collect();
        let output = rename(&rule, &names).into_iter().zip(input).map(|(name, (_, v))| (name, *v)).collect();
        Ok(OpResult::Channels(output))
    }
}

operator!("channels.rename", Rename);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    fn rule(mode: i32, from: &str, to: &str) -> Rule {
        Rule { mode, from: from.into(), to: to.into(), prefix: String::new(), suffix: String::new(), start: 1, digits: 1 }
    }

    #[test]
    fn by_pattern_with_wildcards() {
        let names = ["kick_level", "snare_level", "tempo"];
        assert_eq!(rename(&rule(0, "*_level", "lvl_*"), &names), ["lvl_kick", "lvl_snare", "tempo"]);
        assert_eq!(rename(&rule(0, "tempo", "bpm"), &names), ["kick_level", "snare_level", "bpm"]);
        assert_eq!(rename(&rule(0, "*_*", "*.*"), &["a_b_c"]), ["a.b_c"]);
        assert_eq!(rename(&rule(0, "ch[1-8]", "fader*"), &["ch2", "ch9"]), ["fader2", "ch9"]);
        // Lists are paired term by term, the last new name serving the remaining terms.
        assert_eq!(rename(&rule(0, "kick_*, snare_*, tempo", "k, s_*"), &names), ["k", "s_level", "s_"]);
        // Defaults change nothing.
        assert_eq!(rename(&rule(0, "*", "*"), &names), names);
        assert_eq!(rename(&rule(0, "*", ""), &names), names);
    }

    #[test]
    fn by_prefix_and_suffix() {
        let r = Rule { prefix: "a_".into(), suffix: "_z".into(), ..rule(1, "x*", "*") };
        assert_eq!(rename(&r, &["x1", "y"]), ["a_x1_z", "y"]);
    }

    #[test]
    fn by_numbering() {
        let names = ["a", "skip", "b"];
        assert_eq!(rename(&rule(2, "a, b", "ch*"), &names), ["ch1", "skip", "ch2"]);
        let r = Rule { start: 9, digits: 2, ..rule(2, "*", "led") };
        assert_eq!(rename(&r, &names), ["led09", "led10", "led11"]);
    }

    #[test]
    fn duplicate_names_are_numbered() {
        assert_eq!(rename(&rule(0, "*", "x"), &["a", "b", "c"]), ["x", "x_2", "x_3"]);
        assert_eq!(rename(&rule(0, "a", "b"), &["a", "b"]), ["b", "b_2"]);
    }

    #[test]
    fn node_renames_and_keeps_the_values() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "channels.constant");
        param(&mut g, c, "channels", ParamValue::Text("ch1 = 1; ch2 = 2".into()));
        let r = add_node(&mut g, "channels.rename");
        param(&mut g, r, "from", ParamValue::Text("ch*".into()));
        param(&mut g, r, "to", ParamValue::Text("fader*".into()));
        link(&mut g, c, r, "input");
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        assert_eq!(e.channels(r), [("fader1".to_string(), 1.0), ("fader2".to_string(), 2.0)]);
    }
}
