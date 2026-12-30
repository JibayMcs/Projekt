use super::*;
use egui::Event;
use projekt_graph::{Binding, registry};

fn add(h: &mut History, kind: &str, name: &str) -> NodeId {
    h.apply(Command::AddNode { kind: kind.into(), position: [0.0, 0.0], name: Some(name.into()) }).unwrap().created.unwrap()
}

fn lfo() -> Source {
    Source { name: "LFO".into(), channels: vec![("value".into(), 0.5), ("phase".into(), 0.0)] }
}

fn labels(text: &str) -> Vec<String> {
    suggestions(text, text.len(), &[lfo()], false).0.into_iter().map(|s| s.label).collect()
}

/// One frame of the field of `key`, its end carried over to the graph like the panel does.
fn frame(ctx: &egui::Context, drafts: &mut Drafts, h: &mut History, node: NodeId, key: &str, events: Vec<Event>) {
    let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0))), events, ..Default::default() };
    let mut ended = None;
    let mut output = ctx.run_ui(input, |ui| {
        let committed = h.graph().node(node).unwrap().expressions.get(key).map(|e| e.text.clone());
        let view = KeyView { key: key.into(), component: None, committed, problem: None };
        ended = drafts.field(ui, node, &view, &[lfo()]);
    });
    output.textures_delta.clear();
    if let Some(end) = ended {
        drafts.finish(h, node, key, end);
    }
}

fn press(key: Key) -> Vec<Event> {
    vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]
}

fn typed(text: &str) -> Vec<Event> {
    vec![Event::Text(text.into())]
}

fn text_of(h: &History, node: NodeId, key: &str) -> Option<String> {
    h.graph().node(node).unwrap().expressions.get(key).map(|e| e.text.clone())
}

#[test]
fn a_typed_expression_is_one_undo_step() {
    let ctx = egui::Context::default();
    let mut h = History::new(Graph::new());
    let node = add(&mut h, "texture.noise", "Noise");
    let mut drafts = Drafts::default();
    drafts.open(&ctx, node, "scale", "2".into(), true);
    for events in [vec![], typed(" * "), typed("time "), press(Key::Enter), vec![]] {
        frame(&ctx, &mut drafts, &mut h, node, "scale", events);
    }
    assert_eq!(text_of(&h, node, "scale").as_deref(), Some("2 * time"));
    assert!(!drafts.concerns(node));
    h.undo().unwrap();
    assert_eq!(text_of(&h, node, "scale"), None);
    assert!(h.graph().node(node).is_some(), "a single step");
}

#[test]
fn escape_gives_up_and_the_expression_stays() {
    let ctx = egui::Context::default();
    let mut h = History::new(Graph::new());
    let node = add(&mut h, "texture.noise", "Noise");
    let mut drafts = Drafts::default();
    drafts.open(&ctx, node, "scale", "time".into(), false);
    drafts.finish(&mut h, node, "scale", End::Validated);
    drafts.open(&ctx, node, "scale", "time".into(), false);
    for events in [vec![], typed(" + 1 "), press(Key::Escape), vec![]] {
        frame(&ctx, &mut drafts, &mut h, node, "scale", events);
    }
    assert_eq!(text_of(&h, node, "scale").as_deref(), Some("time"));
    assert!(!drafts.concerns(node));
}

#[test]
fn a_refused_text_is_kept_with_its_place() {
    let ctx = egui::Context::default();
    let mut h = History::new(Graph::new());
    let node = add(&mut h, "texture.noise", "Noise");
    let mut drafts = Drafts::default();
    for end in [End::Validated, End::Left] {
        drafts.open(&ctx, node, "scale", "1 + ch(\"Gone\", \"x\")".into(), false);
        drafts.finish(&mut h, node, "scale", end);
        let p = registry().get("texture.noise").unwrap().param("scale").unwrap();
        let g = h.graph();
        let engine_less = drafts.map.get(&(node, "scale".to_string())).unwrap();
        assert_eq!(engine_less.refused.as_ref().unwrap().position, Some((1, 8)), "{end:?} {}", p.id);
        assert!(g.node(node).unwrap().expressions.is_empty());
    }
    // A removed node takes its texts with it.
    h.apply(Command::RemoveNode { node }).unwrap();
    drafts.settle(&mut h, 0);
    assert!(!drafts.concerns(node));
}

#[test]
fn a_cycle_is_located() {
    let mut h = History::new(Graph::new());
    let (a, b) = (add(&mut h, "value.lfo", "A"), add(&mut h, "value.lfo", "B"));
    let key = "frequency";
    h.apply(Command::BindParam { node: b, param: key.into(), binding: Binding::new(a, "value") }).unwrap();
    assert_eq!(refused_at(h.graph(), a, key, "time + ch(\"B\", \"value\")"), Some(10));
    assert_eq!(refused_at(h.graph(), a, key, "1 + ch(name, \"x\")"), Some(4));
}

#[test]
fn an_empty_text_removes_only_when_validated() {
    let ctx = egui::Context::default();
    let mut h = History::new(Graph::new());
    let node = add(&mut h, "texture.noise", "Noise");
    let mut drafts = Drafts::default();
    drafts.open(&ctx, node, "scale", "time".into(), false);
    drafts.finish(&mut h, node, "scale", End::Left);
    drafts.open(&ctx, node, "scale", String::new(), false);
    drafts.finish(&mut h, node, "scale", End::Left);
    assert_eq!(text_of(&h, node, "scale").as_deref(), Some("time"));
    drafts.open(&ctx, node, "scale", String::new(), false);
    drafts.finish(&mut h, node, "scale", End::Validated);
    assert_eq!(text_of(&h, node, "scale"), None);
}

#[test]
fn a_field_that_left_the_screen_is_validated() {
    let ctx = egui::Context::default();
    let mut h = History::new(Graph::new());
    let node = add(&mut h, "texture.noise", "Noise");
    let mut drafts = Drafts::default();
    drafts.open(&ctx, node, "scale", "time".into(), false);
    drafts.settle(&mut h, ctx.cumulative_pass_nr());
    assert_eq!(text_of(&h, node, "scale"), None, "drawn next frame");
    drafts.settle(&mut h, ctx.cumulative_pass_nr() + 1);
    assert_eq!(text_of(&h, node, "scale").as_deref(), Some("time"));
}

#[test]
fn the_nodes_then_their_channels_are_completed() {
    assert_eq!(labels("ch("), ["LFO"]);
    assert_eq!(labels("2 * ch(\"l"), ["LFO"]);
    assert_eq!(labels("ch(\"LFO\", "), ["value", "phase"]);
    assert_eq!(labels("ch(\"LFO\", \"ph"), ["phase"]);
    assert!(labels("ch(\"LFO\", \"value\")").is_empty());
    assert!(labels("ch(\"Other\", \"").is_empty());
    let accepted = |text: &str| {
        let s = suggestions(text, text.len(), &[lfo()], false).0.remove(0);
        let mut out = text.to_string();
        out.replace_range(s.from..s.to, &s.insert);
        out
    };
    assert_eq!(accepted("ch(\"L"), "ch(\"LFO\", \"");
    assert_eq!(accepted("ch(\"LFO\", \""), "ch(\"LFO\", \"value\")");
    assert_eq!(accepted("2 + c"), "2 + ch(\"", "the function itself");
}

#[test]
fn the_variables_are_completed_and_a_number_is_not() {
    assert!(labels("1 + ti").contains(&"time".to_string()));
    assert!(labels("va").contains(&"value".to_string()));
    assert!(labels("1 + ").is_empty() && labels("2").is_empty());
    assert!(!labels("st").contains(&"state".to_string()), "a variable of the script node");
}

#[test]
fn places_go_both_ways() {
    let text = "é + 1\n  oops";
    assert_eq!(position_of(text, text.find("oops").unwrap()), (2, 3));
    assert_eq!(byte_of(text, (2, 3)), text.find("oops"));
    assert_eq!(byte_of(text, (1, 3)), text.find('+'));
    assert_eq!(byte_of("a", (1, 9)), Some(1));
    let p = Problem { position: Some((1, 3)), message: "m".into() };
    assert!(p.describe("a b").contains('3') && !p.describe("a b").contains('1'));
}

#[test]
fn only_the_faulty_word_is_underlined() {
    let text = "tempo * oops + 1";
    let underlined = |at: usize| {
        let mut job = highlight::layout_job(text, Language::Rhai, &FontId::monospace(12.0), &highlight::Palette::DARK);
        underline(&mut job, at);
        let parts: String = job.sections.iter().map(|s| &text[s.byte_range.start.0..s.byte_range.end.0]).collect();
        assert_eq!(parts, text, "nothing lost");
        job.sections.iter().filter(|s| s.format.underline.width > 0.0).map(|s| text[s.byte_range.start.0..s.byte_range.end.0].to_string()).collect::<Vec<_>>()
    };
    assert_eq!(underlined(8), ["oops"]);
    assert_eq!(underlined(6), ["*"]);
    assert_eq!(underlined(text.len()), ["1"], "a missing end: the last character");
}
