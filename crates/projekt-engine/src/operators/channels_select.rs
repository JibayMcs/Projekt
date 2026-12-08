//! `channels.select`: keeps the channels whose name matches `pattern`.
//!
//! `pattern` is a comma separated list of terms. In a term, `*` stands for any text (empty
//! included) and `[1-8]` for a whole number of that range (without leading zero; `[01-08]`: written with two digits).
//! A term starting with `^` excludes the channels it matches, wherever it is in the list. With
//! exclusions only (or an empty pattern), every other channel is kept. The kept channels follow
//! the order of the terms, then the order of the input; each one appears once.
//!
//! The pattern matching is shared with `channels.rename`.

use crate::{Context, OpResult, Operator, operator};

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Literal(String),
    Star,
    /// Whole number between `low` and `high`, written on `width` digits (0: no leading zero).
    Range { low: u64, high: u64, width: usize },
}

/// One term of a pattern, ready to match channel names.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Pattern(Vec<Token>);

/// `1-8` (the content of a pair of brackets) as a range token.
fn range(content: &str) -> Option<Token> {
    let (a, b) = content.split_once('-')?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    if !digits(a) || !digits(b) {
        return None;
    }
    let (x, y) = (a.parse::<u64>().ok()?, b.parse::<u64>().ok()?);
    let width = if a.len() > 1 && a.starts_with('0') { a.len() } else { 0 };
    Some(Token::Range { low: x.min(y), high: x.max(y), width })
}

impl Pattern {
    /// Brackets that do not hold a range are ordinary characters.
    pub(crate) fn new(term: &str) -> Self {
        let mut tokens = Vec::new();
        let mut literal = String::new();
        let mut rest = term;
        while let Some(c) = rest.chars().next() {
            let (token, len) = match c {
                '*' => (Some(Token::Star), 1),
                '[' => match rest.find(']').and_then(|end| range(&rest[1..end]).map(|t| (t, end + 1))) {
                    Some((token, len)) => (Some(token), len),
                    None => (None, 1),
                },
                _ => (None, c.len_utf8()),
            };
            match token {
                Some(token) => {
                    if !literal.is_empty() {
                        tokens.push(Token::Literal(std::mem::take(&mut literal)));
                    }
                    tokens.push(token);
                }
                None => literal.push(c),
            }
            rest = &rest[len..];
        }
        if !literal.is_empty() {
            tokens.push(Token::Literal(literal));
        }
        Self(tokens)
    }

    /// Texts taken by the `*` and ranges when the whole `name` matches (the first `*` takes as
    /// little as possible), `None` when it does not.
    pub(crate) fn captures<'a>(&self, name: &'a str) -> Option<Vec<&'a str>> {
        let mut captures = Vec::new();
        matches(&self.0, name, &mut captures).then_some(captures)
    }
}

fn matches<'a>(tokens: &[Token], name: &'a str, captures: &mut Vec<&'a str>) -> bool {
    let Some((token, tail)) = tokens.split_first() else {
        return name.is_empty();
    };
    match token {
        Token::Literal(l) => name.strip_prefix(l.as_str()).is_some_and(|rest| matches(tail, rest, captures)),
        Token::Star => {
            for end in name.char_indices().map(|(i, _)| i).chain([name.len()]) {
                captures.push(&name[..end]);
                if matches(tail, &name[end..], captures) {
                    return true;
                }
                captures.pop();
            }
            false
        }
        Token::Range { low, high, width } => {
            // The whole run of digits: `ch[1-8]*` does not take the `1` of `ch10`.
            let end = name.find(|c: char| !c.is_ascii_digit()).unwrap_or(name.len());
            let number = &name[..end];
            let written = if *width > 0 { number.len() == *width } else { number.len() == 1 || !number.starts_with('0') };
            if !written || !number.parse::<u64>().is_ok_and(|n| (*low..=*high).contains(&n)) {
                return false;
            }
            captures.push(number);
            if matches(tail, &name[end..], captures) {
                return true;
            }
            captures.pop();
            false
        }
    }
}

/// Terms of a comma separated list, trimmed, empty ones left out.
pub(crate) fn terms(list: &str) -> impl Iterator<Item = &str> {
    list.split(',').map(str::trim).filter(|t| !t.is_empty())
}

/// Indices of the names kept by `pattern` (see the module documentation).
fn select(pattern: &str, names: &[&str]) -> Vec<usize> {
    let mut included = Vec::new();
    let mut excluded = Vec::new();
    for term in terms(pattern) {
        match term.strip_prefix('^') {
            Some(term) => excluded.push(Pattern::new(term.trim())),
            None => included.push(Pattern::new(term)),
        }
    }
    if included.is_empty() {
        included.push(Pattern::new("*"));
    }
    let mut taken: Vec<bool> = names.iter().map(|n| excluded.iter().any(|p| p.captures(n).is_some())).collect();
    let mut kept = Vec::new();
    for p in &included {
        for (i, name) in names.iter().enumerate() {
            if !taken[i] && p.captures(name).is_some() {
                taken[i] = true;
                kept.push(i);
            }
        }
    }
    kept
}

#[derive(Default)]
struct Select;

impl Operator for Select {
    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let pattern = ctx.params.text("pattern");
        let input = ctx.channels("input");
        let names: Vec<&str> = input.iter().map(|(n, _)| n.as_str()).collect();
        Ok(OpResult::Channels(select(&pattern, &names).into_iter().map(|i| input[i].clone()).collect()))
    }
}

operator!("channels.select", Select);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    fn kept<'a>(pattern: &str, names: &[&'a str]) -> Vec<&'a str> {
        select(pattern, names).into_iter().map(|i| names[i]).collect()
    }

    #[test]
    fn lists_and_wildcards() {
        let names = ["low", "mid", "high", "kick_level", "kick_hit", "snare_hit"];
        assert_eq!(kept("high, low", &names), ["high", "low"]);
        assert_eq!(kept("kick_*", &names), ["kick_level", "kick_hit"]);
        assert_eq!(kept("*_hit", &names), ["kick_hit", "snare_hit"]);
        assert_eq!(kept("*i*", &names), ["mid", "high", "kick_level", "kick_hit", "snare_hit"]);
        assert_eq!(kept("*", &names), names);
        assert_eq!(kept("", &names), names);
        // A channel matched by two terms appears once, and no match gives no channel.
        assert_eq!(kept("kick_hit, kick_*", &names), ["kick_hit", "kick_level"]);
        assert!(kept("nothing", &names).is_empty());
        // The match covers the whole name.
        assert!(kept("kick", &names).is_empty());
    }

    #[test]
    fn numeric_ranges() {
        let names = ["ch0", "ch1", "ch2", "ch8", "ch9", "ch10", "ch01", "ch", "chx", "ch2_a"];
        assert_eq!(kept("ch[1-8]", &names), ["ch1", "ch2", "ch8"]);
        assert_eq!(kept("ch[8-1]", &names), ["ch1", "ch2", "ch8"]);
        assert_eq!(kept("ch[9-12]", &names), ["ch9", "ch10"]);
        assert_eq!(kept("ch[01-08]", &names), ["ch01"]);
        assert_eq!(kept("ch[1-2]*", &names), ["ch1", "ch2", "ch2_a"]);
        assert_eq!(kept("*[10-12]", &names), ["ch10"]);
        // Brackets that do not hold a range are ordinary characters.
        assert_eq!(kept("a[x], b[1-", &["a[x]", "ax", "b[1-"]), ["a[x]", "b[1-"]);
    }

    #[test]
    fn exclusions() {
        let names = ["ch1", "ch2", "ch3", "level"];
        assert_eq!(kept("^level", &names), ["ch1", "ch2", "ch3"]);
        assert_eq!(kept("ch*, ^ch2", &names), ["ch1", "ch3"]);
        assert_eq!(kept("^ch[2-3], *", &names), ["ch1", "level"]);
        assert!(kept("level, ^*", &names).is_empty());
    }

    #[test]
    fn node_keeps_the_matching_channels_with_their_values() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "channels.constant");
        param(&mut g, c, "channels", ParamValue::Text("ch1 = 1; ch2 = 2; ch3 = 3; level = 4".into()));
        let s = add_node(&mut g, "channels.select");
        param(&mut g, s, "pattern", ParamValue::Text("level, ch[1-3], ^ch2".into()));
        link(&mut g, c, s, "input");
        e.evaluate(g.graph(), 0.0, &[s]).unwrap();
        let expected = [("level".to_string(), 4.0), ("ch1".to_string(), 1.0), ("ch3".to_string(), 3.0)];
        assert_eq!(e.channels(s), expected);
    }
}
