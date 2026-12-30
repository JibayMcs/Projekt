use projekt_graph::{Command, Graph, GraphError, History, NodeId, ParamValue};

use crate::Engine;
use crate::cues::ParamOverrides;
use crate::tests::*;

fn set(h: &mut History, node: NodeId, key: &str, text: &str) {
    let expression = h.graph().parse_expression(node, key, text).unwrap();
    h.apply(Command::SetExpression { node, param: key.into(), expression }).unwrap();
}

/// Channels node named `name` that publishes `channels` (`x = 1`...).
fn source(h: &mut History, name: &str, channels: &str) -> NodeId {
    let n = add_node(h, "channels.constant");
    h.apply(Command::RenameNode { node: n, name: name.into() }).unwrap();
    param(h, n, "channels", ParamValue::Text(channels.into()));
    n
}

fn eval(e: &mut Engine, h: &History, time: f32, node: NodeId) {
    e.evaluate(h.graph(), time, &[node]).unwrap();
}

fn float(e: &Engine, node: NodeId, param: &str) -> f32 {
    match e.bound_value(node, param) {
        Some(ParamValue::Float(x)) => *x,
        other => panic!("{param}: {other:?}, {:?}", e.warning(node)),
    }
}

#[test]
fn a_formula_reads_the_time_and_a_channel_of_a_node_by_name() {
    let Some(mut e) = engine() else { return };
    let mut h = History::new(Graph::new());
    let s = source(&mut h, "Été \"live\" \\ 1", "kick = 0.25");
    let n = add_node(&mut h, "texture.noise");
    set(&mut h, n, "scale", r#"3 + sin(time) * 0.5 + ch("Été \"live\" \\ 1", "kick")"#);
    for time in [0.0, 1.0, 2.5] {
        eval(&mut e, &h, time, n);
        assert!((float(&e, n, "scale") - (3.25 + time.sin() * 0.5)).abs() < 1e-5);
    }
    assert!(e.warning(n).is_none());
    // Renamed: same value, the new text is compiled and computed once.
    set(&mut h, n, "scale", r#"ch("Été \"live\" \\ 1", "kick") * 8"#);
    eval(&mut e, &h, 3.0, n);
    let counts = (e.expressions.compilations, e.expressions.evaluations);
    h.apply(Command::RenameNode { node: s, name: "Analyse".into() }).unwrap();
    for time in [3.0, 4.0] {
        eval(&mut e, &h, time, n);
        assert_eq!(float(&e, n, "scale"), 2.0);
        assert_eq!((e.expressions.compilations, e.expressions.evaluations), (counts.0 + 1, counts.1 + 1));
    }
}

#[test]
fn two_hundred_still_expressions_are_computed_once() {
    let Some(mut e) = engine() else { return };
    let mut h = History::new(Graph::new());
    let s = source(&mut h, "Source", "x = 2");
    let nodes: Vec<NodeId> = (0..200)
        .map(|i| {
            let n = add_node(&mut h, "channels.math");
            // Half of them share one text.
            let text = if i % 2 == 0 { "ch(\"Source\", \"x\") * value".into() } else { format!("ch(\"Source\", \"x\") + {i}") };
            set(&mut h, n, "operand", &text);
            n
        })
        .collect();
    for frame in 0..10 {
        let report = e.evaluate(h.graph(), frame as f32, &nodes).unwrap();
        assert_eq!((e.expressions.compilations, e.expressions.evaluations), (101, 200), "frame {frame}");
        assert_eq!(report.recomputed.is_empty(), frame > 0);
    }
    assert_eq!(float(&e, nodes[0], "operand"), 2.0);
    assert_eq!(float(&e, nodes[1], "operand"), 3.0);
    // The entered value of one parameter: one evaluation.
    param(&mut h, nodes[0], "operand", ParamValue::Float(10.0));
    e.evaluate(h.graph(), 10.0, &nodes).unwrap();
    assert_eq!((e.expressions.compilations, e.expressions.evaluations), (101, 201));
    assert_eq!(float(&e, nodes[0], "operand"), 20.0);
    // The source: all of them, once, without compiling.
    param(&mut h, s, "channels", ParamValue::Text("x = 3".into()));
    for time in [11.0, 12.0] {
        e.evaluate(h.graph(), time, &nodes).unwrap();
        assert_eq!((e.expressions.compilations, e.expressions.evaluations), (101, 401));
    }
    assert_eq!(float(&e, nodes[1], "operand"), 4.0);
    // One that reads the time: it alone follows, once per instant.
    set(&mut h, nodes[1], "operand", "time");
    for (time, evaluations) in [(13.0, 402), (13.0, 402), (14.0, 403)] {
        e.evaluate(h.graph(), time, &nodes).unwrap();
        assert_eq!((e.expressions.compilations, e.expressions.evaluations), (102, evaluations));
    }
}

#[test]
fn a_failing_expression_keeps_the_entered_value_and_warns() {
    let Some(mut e) = engine() else { return };
    let mut h = History::new(Graph::new());
    source(&mut h, "Source", "x = 2");
    let n = add_node(&mut h, "texture.noise");
    param(&mut h, n, "speed", ParamValue::Float(0.0));
    eval(&mut e, &h, 0.0, n);
    let image = e.read_rgba8(n).unwrap();
    for (text, expected, position) in [
        ("1 +", "", None),
        ("  missing", "missing", Some((1, 3))),
        ("1 +\n nope(2)", "nope", Some((2, 2))),
        ("ch(\"Source\", \"kick\")", "kick", Some((1, 1))),
        ("throw \"boom\"", "boom", Some((1, 1))),
        ("loop { }", "5000", None),
        ("0.0 / 0.0", "fini", None),
        ("\"text\"", "nombre", None),
        ("timestamp(); 1", "timestamp", Some((1, 1))),
        ("sleep(10); 1", "sleep", Some((1, 1))),
        ("eval(\"1\")", "", None),
    ] {
        set(&mut h, n, "scale", text);
        eval(&mut e, &h, 0.0, n);
        let error = e.expression_error(n, "scale").unwrap_or_else(|| panic!("{text}: no error"));
        assert!(error.message.contains(expected), "{text}: {error}");
        assert!(position.is_none() || error.position == position, "{text}: {error:?}");
        assert!(e.warning(n).is_some_and(|w| w.contains("scale") && w.contains(&error.message)), "{text}");
        assert!(e.error(n).is_none() && e.bound_value(n, "scale").is_none(), "{text}");
        assert_eq!(e.read_rgba8(n).unwrap(), image, "{text}");
    }
    // An error is memorized like a value.
    let count = e.expressions.evaluations;
    eval(&mut e, &h, 1.0, n);
    assert_eq!(e.expressions.evaluations, count);
    set(&mut h, n, "scale", "5");
    eval(&mut e, &h, 1.0, n);
    assert!(e.warning(n).is_none() && e.expression_error(n, "scale").is_none());
}

#[test]
fn a_removed_source_is_named_and_comes_back_with_undo() {
    let Some(mut e) = engine() else { return };
    let mut h = History::new(Graph::new());
    let s = source(&mut h, "Analyse", "x = 2");
    let n = add_node(&mut h, "texture.noise");
    set(&mut h, n, "scale", "ch(\"Analyse\", \"x\")");
    eval(&mut e, &h, 0.0, n);
    assert_eq!(float(&e, n, "scale"), 2.0);
    h.apply(Command::RemoveNode { node: s }).unwrap();
    eval(&mut e, &h, 1.0, n);
    assert!(e.warning(n).is_some_and(|w| w.contains("Analyse")));
    assert!(e.bound_value(n, "scale").is_none() && e.error(n).is_none());
    h.undo().unwrap();
    eval(&mut e, &h, 2.0, n);
    assert_eq!(float(&e, n, "scale"), 2.0);
    assert!(e.warning(n).is_none());
}

#[test]
fn every_type_is_converted_and_bounded() {
    let Some(mut e) = engine() else { return };
    let mut h = History::new(Graph::new());
    let n = add_node(&mut h, "texture.text");
    param(&mut h, n, "color", ParamValue::Color([0.1, 0.2, 0.3, 0.5]));
    let mut check = |key: &str, text: &str, expected: Option<ParamValue>| {
        set(&mut h, n, key, text);
        eval(&mut e, &h, 2.0, n);
        let param = projekt_graph::split_expression_key(key).0;
        assert_eq!(e.bound_value(n, param).cloned(), expected, "{key} = {text}: {:?}", e.warning(n));
        h.undo().unwrap();
    };
    check("size", "100", Some(ParamValue::Float(2.0)));
    check("size", "-1", Some(ParamValue::Float(0.005)));
    check("size", "clamp(time, 0, 1)", Some(ParamValue::Float(1.0)));
    check("size", "lerp(0, 1, 0.5) * cos(0)", Some(ParamValue::Float(0.5)));
    check("align", "1.6", Some(ParamValue::Int(2)));
    check("align", "value + 7", Some(ParamValue::Int(2)));
    check("antialiasing", "time < 1", Some(ParamValue::Bool(false)));
    check("antialiasing", "0.7", Some(ParamValue::Bool(true)));
    check("position", "0.25", Some(ParamValue::Vec2([0.25; 2])));
    check("position", "[value[1], 9]", Some(ParamValue::Vec2([0.5, 2.0])));
    check("position", "[1, 2, 3]", None);
    check("position.y", "value * 2", Some(ParamValue::Vec2([0.5, 1.0])));
    check("color", "0.75", Some(ParamValue::Color([0.75, 0.75, 0.75, 0.5])));
    check("color", "[1, 0, 1]", Some(ParamValue::Color([1.0, 0.0, 1.0, 0.5])));
    check("color", "[1, 0, 1, 0]", Some(ParamValue::Color([1.0, 0.0, 1.0, 0.0])));
    check("color.g", "1", Some(ParamValue::Color([0.1, 1.0, 0.3, 0.5])));
    check("text", "`${value} ${time.to_int()}`", Some(ParamValue::Text("Projekt 2".into())));
    check("text", "42", None);
}

#[test]
fn components_combine_with_the_whole_parameter_whatever_drives_them() {
    let Some(mut e) = engine() else { return };
    let mut h = History::new(Graph::new());
    let s = source(&mut h, "Source", "x = 0.5");
    let n = add_node(&mut h, "texture.color");
    let bind = |param: &str| Command::BindParam { node: n, param: param.into(), binding: projekt_graph::Binding::new(s, "x") };
    set(&mut h, n, "color", "[0.1, 0.2, 0.3, 1]");
    h.apply(bind("color.g")).unwrap();
    set(&mut h, n, "color.b", "1");
    eval(&mut e, &h, 0.0, n);
    assert_eq!(e.bound_value(n, "color"), Some(&ParamValue::Color([0.1, 0.5, 1.0, 1.0])));
}

#[test]
fn an_expression_wins_over_a_preset_fade_and_value_follows_it() {
    let Some(mut e) = engine() else { return };
    let mut h = History::new(Graph::new());
    let n = add_node(&mut h, "texture.noise");
    e.set_param_overrides(&ParamOverrides::from([(n, [("scale".to_string(), ParamValue::Float(7.0))].into())]));
    set(&mut h, n, "scale", "3");
    eval(&mut e, &h, 0.0, n);
    assert_eq!(float(&e, n, "scale"), 3.0);
    set(&mut h, n, "scale", "value * 2");
    eval(&mut e, &h, 0.0, n);
    assert_eq!(float(&e, n, "scale"), 14.0);
    e.set_param_overrides(&ParamOverrides::new());
    eval(&mut e, &h, 0.0, n);
    assert_eq!(float(&e, n, "scale"), 8.0);
}

#[test]
fn tempo_comes_from_ableton_and_is_zero_without_it() {
    use std::time::{Duration, Instant};
    let Some(mut e) = engine() else { return };
    let mut h = History::new(Graph::new());
    let n = add_node(&mut h, "channels.math");
    set(&mut h, n, "operand", "if playing { tempo } else { -1 }");
    eval(&mut e, &h, 0.0, n);
    assert_eq!(float(&e, n, "operand"), -1.0);
    let state = simulated_ableton(Instant::now(), &[(Duration::ZERO, msg_transport(true, 183.0, 0.0, 4, 4))], Duration::ZERO);
    e.set_ableton(Some(state));
    eval(&mut e, &h, 0.0, n);
    assert_eq!(float(&e, n, "operand"), 183.0);
}

#[test]
fn offline_values_are_the_same_on_every_run() {
    let run = || {
        let mut e = engine()?;
        e.set_offline(true);
        let mut h = History::new(Graph::new());
        let lfo = add_node(&mut h, "value.lfo");
        h.apply(Command::RenameNode { node: lfo, name: "LFO".into() }).unwrap();
        let n = add_node(&mut h, "texture.noise");
        set(&mut h, n, "scale", "5 + ch(\"LFO\", \"value\") * sin(time * 3) + dt");
        let frames = (0..30).map(|i| {
            eval(&mut e, &h, i as f32 / 30.0, n);
            float(&e, n, "scale").to_bits()
        });
        Some(frames.collect::<Vec<_>>())
    };
    let Some(first) = run() else { return };
    assert_eq!(Some(&first), run().as_ref());
    assert!(first.iter().any(|x| *x != first[0]));
}

#[test]
fn copies_of_a_replicator_compile_once_and_get_their_own_values() {
    let Some(mut e) = engine() else { return };
    let mut h = History::new(Graph::new());
    let index = add_node(&mut h, "component.replicator_index");
    h.apply(Command::RenameNode { node: index, name: "Index".into() }).unwrap();
    let color = add_node(&mut h, "texture.color");
    set(&mut h, color, "color.r", "ch(\"Index\", \"index\") / 10");
    let t = h.apply(Command::Group { nodes: vec![index, color], name: None }).unwrap().created.unwrap();
    let r = add_node(&mut h, "component.replicator");
    int(&mut h, r, "template", t.0 as i32);
    int(&mut h, r, "copies", 4);
    let copies: Vec<NodeId> = h
        .graph()
        .expanded()
        .nodes()
        .filter(|n| n.kind == "texture.color" && projekt_graph::replicator::is_synthetic(n.id))
        .map(|n| n.id)
        .collect();
    e.evaluate(h.graph(), 0.0, &copies).unwrap();
    let mut reds: Vec<f32> = copies
        .iter()
        .map(|n| match e.bound_value(*n, "color") {
            Some(ParamValue::Color(c)) => c[0],
            other => panic!("{other:?}"),
        })
        .collect();
    reds.sort_by(f32::total_cmp);
    assert_eq!(reds, [0.0, 0.1, 0.2, 0.3]);
    assert_eq!((e.expressions.compilations, e.expressions.evaluations), (1, 4));
}

#[test]
fn a_cycle_is_refused_and_the_frame_still_renders() {
    let Some(mut e) = engine() else { return };
    let mut h = History::new(Graph::new());
    let a = source(&mut h, "A", "x = 1");
    let b = add_node(&mut h, "channels.math");
    h.apply(Command::RenameNode { node: b, name: "B".into() }).unwrap();
    set(&mut h, b, "operand", "ch(\"A\", \"x\")");
    let back = h.graph().parse_expression(a, "channels", "ch(\"B\", \"x\")").unwrap();
    let refused = h.apply(Command::SetExpression { node: a, param: "channels".into(), expression: back }).unwrap_err();
    assert_eq!(refused, GraphError::ExpressionCycle("B".into()));
    eval(&mut e, &h, 0.0, b);
    assert_eq!(float(&e, b, "operand"), 1.0);
}
