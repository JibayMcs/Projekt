use super::*;
use crate::{Binding, Command, ComponentFile, History, ParamValue};

fn add(h: &mut History, kind: &str, name: &str) -> NodeId {
    h.apply(Command::AddNode { kind: kind.into(), position: [0.0; 2], name: Some(name.into()) }).unwrap().created.unwrap()
}

fn set(h: &mut History, node: NodeId, key: &str, text: &str) -> Result<(), GraphError> {
    let expression = h.graph().parse_expression(node, key, text)?;
    h.apply(Command::SetExpression { node, param: key.into(), expression }).map(|_| ())
}

fn get<'a>(h: &'a History, node: NodeId, key: &str) -> &'a Expression {
    &h.graph().node(node).unwrap().expressions[key]
}

/// Content of the graph, without the id counter (it never goes back).
fn nodes(h: &History) -> Vec<Node> {
    h.graph().nodes().cloned().collect()
}

fn names(text: &str) -> Vec<String> {
    citations(text).unwrap().into_iter().map(|c| c.name).collect()
}

/// An LFO named "LFO" and a noise whose scale reads it.
fn example() -> (History, NodeId, NodeId) {
    let mut h = History::new(Graph::new());
    let lfo = add(&mut h, "value.lfo", "LFO");
    let noise = add(&mut h, "texture.noise", "Noise");
    set(&mut h, noise, "scale", "4 + ch(\"LFO\", \"value\")").unwrap();
    (h, lfo, noise)
}

#[test]
fn citations_are_found_where_the_language_sees_calls() {
    assert_eq!(names(r#"sin(time) * 0.5 + ch("Analyse", "kick")"#), ["Analyse"]);
    assert_eq!(names(r#"ch ( "a" , "x") + ch("b","y")"#), ["a", "b"]);
    assert_eq!(names(r#"ch("say \"hi\" \\ \u00e9", "x")"#), ["say \"hi\" \\ é"]);
    assert_eq!(names(r#"ch("say ""hi""", "x")"#), ["say \"hi\""]);
    // Comments, strings and other words do not count.
    assert_eq!(names(r##"/* ch("a", "x") /* */ */ "ch(" + '"' + #"ch("b", "x")"# + batch("c") // ch("d", "x")"##), [""; 0]);
    // The expressions of a template string do.
    assert_eq!(names(r#"`it's "x" ${ if true { ch("in", "x") } else { 0 } } ch("out", "x") ${ch("last", "x")}` + ch("end", "x")"#), ["in", "last", "end"]);
    assert_eq!(names(r#"for i in 0..ch("a", "x") {}"#), ["a"]);
    for bad in [r#"ch(name, "x")"#, r#"ch("a" + 1, "x")"#, r#"ch("a")"#, r#""a".ch("x")"#, "ch(`a`, \"x\")", "ch(0, \"x\")", "ch(\"a", "ch("] {
        assert_eq!(citations(bad), Err(GraphError::ExpressionSourceNotQuoted), "{bad}");
    }
    // Truncated texts never panic.
    let text = r##"`a ${ch("é\u00e9", "x")} b` + #"r"# /* c */ + 'c' + "\x41\U0001F600""##;
    for (i, _) in text.char_indices() {
        let _ = citations(&text[..i]);
    }
}

#[test]
fn indexed_text_keeps_the_positions_and_ignores_the_names() {
    let e = Expression { text: r#"ch("é", "x") + ch("LFO", "y")"#.into(), sources: vec![None, None] };
    assert_eq!(e.indexed_text(), r#"ch(0  , "x") + ch(1    , "y")"#);
}

#[test]
fn set_replace_remove_and_undo() {
    let (mut h, lfo, noise) = example();
    assert_eq!(get(&h, noise, "scale").sources, [Some(lfo)]);
    let first = h.graph().clone();
    set(&mut h, noise, "scale", "value * 2").unwrap();
    assert!(get(&h, noise, "scale").sources.is_empty());
    h.undo().unwrap();
    assert_eq!(*h.graph(), first);
    h.apply(Command::RemoveExpression { node: noise, param: "scale".into() }).unwrap();
    assert!(h.graph().node(noise).unwrap().expressions.is_empty());
    h.undo().unwrap();
    assert_eq!(*h.graph(), first);
    h.redo().unwrap();
    assert!(h.graph().node(noise).unwrap().expressions.is_empty());
    assert_eq!(
        h.apply(Command::RemoveExpression { node: noise, param: "seed".into() }).unwrap_err(),
        GraphError::ExpressionNotFound("seed".into())
    );
}

#[test]
fn an_expression_and_a_binding_exclude_each_other_on_a_key() {
    let (mut h, lfo, noise) = example();
    let with_expression = h.graph().clone();
    h.apply(Command::BindParam { node: noise, param: "scale".into(), binding: Binding::new(lfo, "value") }).unwrap();
    let with_binding = h.graph().clone();
    assert!(h.graph().node(noise).unwrap().expressions.is_empty());
    set(&mut h, noise, "scale", "1").unwrap();
    assert!(h.graph().node(noise).unwrap().bindings.is_empty());
    h.undo().unwrap();
    assert_eq!(*h.graph(), with_binding);
    h.undo().unwrap();
    assert_eq!(*h.graph(), with_expression);
    h.redo().unwrap();
    assert_eq!(*h.graph(), with_binding);
    // Another key of the same node is independent.
    set(&mut h, noise, "seed", "3").unwrap();
    let n = h.graph().node(noise).unwrap();
    assert_eq!((n.bindings.len(), n.expressions.len()), (1, 1));
}

#[test]
fn saved_and_loaded_and_old_projects_are_rewritten_identically() {
    let (mut h, lfo, noise) = example();
    let json = h.graph().to_json();
    let loaded = Graph::from_json(&json).unwrap();
    assert_eq!(loaded, *h.graph());
    assert_eq!(loaded.to_json(), json);
    // A removed source survives the file.
    h.apply(Command::RemoveNode { node: lfo }).unwrap();
    let json = h.graph().to_json();
    assert_eq!(Graph::from_json(&json).unwrap().to_json(), json);
    // Without an expression, nothing about them is written.
    h.apply(Command::RemoveExpression { node: noise, param: "scale".into() }).unwrap();
    assert!(!h.graph().to_json().contains("expressions"));
    let old = Graph::from_json(include_str!("../../../../examples/v3/demo.projekt")).unwrap().to_json();
    assert!(!old.contains("expressions"));
    assert_eq!(Graph::from_json(&old).unwrap().to_json(), old);
}

#[test]
fn a_text_edited_in_the_file_is_resolved_again_and_a_cycle_is_refused() {
    let (h, lfo, noise) = example();
    let mut v: serde_json::Value = serde_json::from_str(&h.graph().to_json()).unwrap();
    v["nodes"][noise.0.to_string()]["expressions"]["scale"] = serde_json::json!({"text": "ch(\"LFO\", \"value\") + ch(\"Gone\", \"x\")"});
    let g = Graph::from_json(&v.to_string()).unwrap();
    assert_eq!(g.node(noise).unwrap().expressions["scale"].sources, [Some(lfo), None]);

    let mut h = History::new(Graph::new());
    let (a, b) = (add(&mut h, "channels.math", "A"), add(&mut h, "channels.math", "B"));
    set(&mut h, a, "operand", "ch(\"B\", \"x\")").unwrap();
    let mut v: serde_json::Value = serde_json::from_str(&h.graph().to_json()).unwrap();
    v["nodes"][b.0.to_string()]["expressions"] = serde_json::json!({"operand": {"text": "ch(\"A\", \"x\")", "sources": [a.0]}});
    assert!(matches!(Graph::from_json(&v.to_string()), Err(GraphError::ExpressionCycle(_))));
}

#[test]
fn renaming_a_node_rewrites_the_text_and_undo_restores_it() {
    let (mut h, lfo, noise) = example();
    // An escape the rewriting would not choose, and an explicit id.
    set(&mut h, noise, "seed", &format!("ch(\"LF\\u004f\", \"value\") + ch(\"LFO#{}\", \"LFO\")", lfo.0)).unwrap();
    let before = h.graph().clone();
    h.apply(Command::RenameNode { node: lfo, name: "Été \"live\" \\ 2".into() }).unwrap();
    assert_eq!(get(&h, noise, "scale").text, r#"4 + ch("Été \"live\" \\ 2", "value")"#);
    let renamed = format!(r#"ch("Été \"live\" \\ 2", "value") + ch("Été \"live\" \\ 2#{}", "LFO")"#, lfo.0);
    assert_eq!(get(&h, noise, "seed").text, renamed);
    assert_eq!(get(&h, noise, "scale").sources, [Some(lfo)]);
    // The rewritten text can be entered again as it is.
    let text = get(&h, noise, "seed").text.clone();
    assert_eq!(h.graph().parse_expression(noise, "speed", &text).unwrap().sources, [Some(lfo), Some(lfo)]);
    h.undo().unwrap();
    assert_eq!(*h.graph(), before);
    h.redo().unwrap();
    assert_eq!(get(&h, noise, "seed").text, renamed);
}

#[test]
fn removing_a_cited_node_keeps_the_expression_and_is_undone() {
    let (mut h, lfo, noise) = example();
    let before = nodes(&h);
    let a = h.apply(Command::RemoveNode { node: lfo }).unwrap();
    assert!(a.touched.contains(&noise));
    assert_eq!(get(&h, noise, "scale").sources, [Some(lfo)]);
    assert_eq!(h.graph().evaluation_order(&[noise]).unwrap(), [noise]);
    // A new node does not take the place of the removed one.
    let other = add(&mut h, "value.lfo", "LFO");
    assert_ne!(other, lfo);
    // Entering the text again finds the new one.
    set(&mut h, noise, "scale", "ch(\"LFO\", \"value\")").unwrap();
    assert_eq!(get(&h, noise, "scale").sources, [Some(other)]);
    for _ in 0..3 {
        h.undo().unwrap();
    }
    assert_eq!(nodes(&h), before);
    assert_eq!(h.graph().evaluation_order(&[noise]).unwrap(), [lfo, noise]);

    // Both nodes at once, in either order, and inside a component.
    for removed in [[lfo, noise], [noise, lfo]] {
        h.apply(Command::Batch(removed.map(|node| Command::RemoveNode { node }).to_vec())).unwrap();
        h.undo().unwrap();
        assert_eq!(nodes(&h), before);
    }
    let c = h.apply(Command::Group { nodes: vec![lfo, noise], name: None }).unwrap().created.unwrap();
    let grouped = h.graph().clone();
    h.apply(Command::RemoveNode { node: c }).unwrap();
    h.undo().unwrap();
    assert_eq!(*h.graph(), grouped);
}

#[test]
fn duplicate_names_are_ambiguous_until_an_id_tells_them_apart() {
    let (mut h, lfo, noise) = example();
    let second = add(&mut h, "value.lfo", "LFO");
    let e = set(&mut h, noise, "seed", "ch(\"LFO\", \"value\")").unwrap_err();
    let GraphError::ExpressionSourceAmbiguous { name, choices } = &e else { panic!("{e}") };
    assert_eq!((name.as_str(), choices.as_str()), ("LFO", format!("\"LFO#{}\", \"LFO#{}\"", lfo.0, second.0).as_str()));
    set(&mut h, noise, "seed", &format!("ch(\"LFO#{}\", \"value\")", second.0)).unwrap();
    assert_eq!(get(&h, noise, "seed").sources, [Some(second)]);
    // The expression that already cites the name keeps its node when it is edited.
    set(&mut h, noise, "scale", "5 + ch(\"LFO\", \"value\")").unwrap();
    assert_eq!(get(&h, noise, "scale").sources, [Some(lfo)]);
    // A node without channels does not make a name ambiguous.
    add(&mut h, "value.lfo", "Pulse");
    add(&mut h, "texture.color", "Pulse");
    set(&mut h, noise, "speed", "ch(\"Pulse\", \"value\")").unwrap();
    // A whole name comes before `name#id`.
    let odd = add(&mut h, "value.lfo", &format!("LFO#{}", second.0));
    set(&mut h, noise, "tex_resolution", &format!("ch(\"LFO#{}\", \"value\")", second.0)).unwrap();
    assert_eq!(get(&h, noise, "tex_resolution").sources, [Some(odd)]);
}

#[test]
fn names_are_looked_up_at_the_level_of_the_node() {
    let (mut h, lfo, noise) = example();
    let c = h.apply(Command::Group { nodes: vec![lfo, noise], name: None }).unwrap().created.unwrap();
    let outer = add(&mut h, "value.lfo", "LFO");
    let outside = add(&mut h, "texture.noise", "Outside");
    // The same name on another level is not ambiguous.
    set(&mut h, noise, "seed", "ch(\"LFO\", \"value\")").unwrap();
    assert_eq!(get(&h, noise, "seed").sources, [Some(lfo)]);
    set(&mut h, outside, "scale", "ch(\"LFO\", \"value\")").unwrap();
    assert_eq!(get(&h, outside, "scale").sources, [Some(outer)]);
    h.apply(Command::RenameNode { node: lfo, name: "Inner".into() }).unwrap();
    assert_eq!(set(&mut h, outside, "seed", "ch(\"Inner\", \"x\")").unwrap_err(), GraphError::ExpressionSourceElsewhere("Inner".into()));
    assert_eq!(set(&mut h, outside, "seed", "ch(\"Nope\", \"x\")").unwrap_err(), GraphError::ExpressionSourceNotFound("Nope".into()));
    assert!(h.graph().is_component(c));
}

#[test]
fn only_the_values_an_expression_can_compute_are_accepted() {
    let mut h = History::new(Graph::new());
    let text = add(&mut h, "texture.text", "Text");
    for key in ["text", "size", "align", "position", "position.x", "position.y", "color", "color.a", "antialiasing"] {
        set(&mut h, text, key, "value").unwrap_or_else(|e| panic!("{key}: {e}"));
    }
    for key in ["position.z", "position.r", "color.x", "size.x", "text.r"] {
        assert_eq!(set(&mut h, text, key, "value").unwrap_err(), GraphError::ExpressionNotAllowed(key.into()));
    }
    assert!(matches!(set(&mut h, text, "nope", "1"), Err(GraphError::UnknownParam { .. })));
    assert_eq!(set(&mut h, text, "size", "  "), Err(GraphError::ExpressionEmpty));
    assert_eq!(set(&mut h, text, "size", "ch(\"Text\", \"x\")"), Err(GraphError::ExpressionSourceWithoutChannels("Text".into())));
    assert!(matches!(set(&mut h, text, "size", &"1".repeat(5000)), Err(GraphError::ExpressionTooLong(_))));
    let r = add(&mut h, crate::replicator::KIND_REPLICATOR, "R");
    assert!(matches!(set(&mut h, r, "copies", "2"), Err(GraphError::ExpressionNotAllowed(_))));
    let wrong = Expression { text: "ch(\"Text\", \"x\")".into(), sources: vec![] };
    let e = h.apply(Command::SetExpression { node: text, param: "size".into(), expression: wrong }).unwrap_err();
    assert_eq!(e, GraphError::ExpressionSourceCount { cited: 1, sources: 0 });
}

#[test]
fn a_citation_orders_the_evaluation_and_a_cycle_is_refused() {
    let mut h = History::new(Graph::new());
    let b = add(&mut h, "channels.math", "B");
    let a = add(&mut h, "channels.math", "A");
    set(&mut h, b, "operand", "ch(\"A\", \"x\")").unwrap();
    assert_eq!(h.graph().evaluation_order(&[b]).unwrap(), [a, b]);
    let before = h.graph().clone();
    let e = set(&mut h, a, "operand", "ch(\"B\", \"x\")").unwrap_err();
    assert_eq!(e, GraphError::ExpressionCycle("B".into()));
    assert!(e.to_string().contains('B'));
    assert!(matches!(set(&mut h, a, "operand", "ch(\"A\", \"x\")"), Err(GraphError::ExpressionCycle(_))));
    // Through a link and a binding too.
    let link = Command::Connect { from: (b, "output".into()), to: (a, "a".into()) };
    assert_eq!(h.apply(link).unwrap_err(), GraphError::Cycle);
    let bind = Command::BindParam { node: a, param: "operand".into(), binding: Binding::new(b, "x") };
    assert_eq!(h.apply(bind).unwrap_err(), GraphError::Cycle);
    assert_eq!(*h.graph(), before);
}

#[test]
fn grouping_keeps_the_ids_and_refuses_to_cut_a_citation() {
    let (mut h, lfo, noise) = example();
    assert_eq!(h.apply(Command::Group { nodes: vec![noise], name: None }).unwrap_err(), GraphError::BindingCrossesBoundary);
    assert_eq!(h.apply(Command::Group { nodes: vec![lfo], name: None }).unwrap_err(), GraphError::BindingCrossesBoundary);
    let before = nodes(&h);
    let expression = get(&h, noise, "scale").clone();
    let c = h.apply(Command::Group { nodes: vec![lfo, noise], name: None }).unwrap().created.unwrap();
    assert_eq!(*get(&h, noise, "scale"), expression);
    h.apply(Command::Ungroup { component: c }).unwrap();
    assert_eq!(*get(&h, noise, "scale"), expression);
    h.undo().unwrap();
    h.undo().unwrap();
    assert_eq!(nodes(&h), before);
    // A removed source does not prevent the grouping.
    h.apply(Command::RemoveNode { node: lfo }).unwrap();
    h.apply(Command::Group { nodes: vec![noise], name: None }).unwrap();
}

#[test]
fn a_component_file_carries_its_expressions() {
    let (mut h, lfo, noise) = example();
    let gone = add(&mut h, "value.lfo", "Gone");
    set(&mut h, noise, "seed", "ch(\"Gone\", \"value\")").unwrap();
    h.apply(Command::RemoveNode { node: gone }).unwrap();
    let c = h.apply(Command::Group { nodes: vec![lfo, noise], name: None }).unwrap().created.unwrap();
    let file = ComponentFile::from_json(&h.graph().export_component(c).unwrap().to_json()).unwrap();
    let mut other = History::new(Graph::new());
    // Ids already taken in the destination: a stale id would designate one of these.
    for _ in 0..6 {
        add(&mut other, "value.lfo", "LFO");
    }
    let (cmd, _) = file.import_command(other.graph(), [0.0; 2], None).unwrap();
    other.apply(cmd).unwrap();
    let copy = other.graph().nodes().find(|n| n.kind == "texture.noise").unwrap();
    let source = other.graph().node(copy.expressions["scale"].sources[0].unwrap()).unwrap();
    assert_eq!((source.name.as_str(), source.parent), ("LFO", copy.parent));
    assert_eq!(copy.expressions["seed"].sources, [None]);
}

#[test]
fn copies_of_a_replicator_read_their_own_nodes() {
    let mut h = History::new(Graph::new());
    let index = add(&mut h, "component.replicator_index", "Index");
    let color = add(&mut h, "texture.color", "Color");
    set(&mut h, color, "color.r", "ch(\"Index\", \"fraction\")").unwrap();
    let t = h.apply(Command::Group { nodes: vec![index, color], name: None }).unwrap().created.unwrap();
    let r = add(&mut h, crate::replicator::KIND_REPLICATOR, "R");
    for (param, v) in [("template", t.0 as i32), ("copies", 3)] {
        h.apply(Command::SetParam { node: r, param: param.into(), value: ParamValue::Int(v) }).unwrap();
    }
    let g = h.graph().expanded();
    let copies: Vec<&Node> = g.nodes().filter(|n| n.kind == "texture.color" && crate::replicator::is_synthetic(n.id)).collect();
    assert_eq!(copies.len(), 3);
    let mut sources: Vec<NodeId> = vec![];
    for n in copies {
        let e = &n.expressions["color.r"];
        assert_eq!(e.text, "ch(\"Index\", \"fraction\")");
        let s = g.node(e.sources[0].unwrap()).unwrap();
        assert_eq!((s.kind.as_str(), s.parent), ("component.replicator_index", n.parent));
        sources.push(s.id);
    }
    sources.dedup();
    assert_eq!(sources.len(), 3);
}

#[test]
fn an_expression_keeps_state_like_a_binding() {
    let mut h = History::new(Graph::new());
    let wave = add(&mut h, "channels.wave", "Wave");
    let def = registry().get("channels.wave").unwrap();
    assert!(!def.keeps_state(h.graph().node(wave).unwrap()));
    set(&mut h, wave, "frequency", "1 + sin(time)").unwrap();
    assert!(def.keeps_state(h.graph().node(wave).unwrap()));
}
