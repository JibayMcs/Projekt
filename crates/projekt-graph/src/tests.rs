use crate::*;

fn add(g: &mut Graph, kind: &str) -> NodeId {
    g.apply(Command::AddNode { kind: kind.into(), position: [0.0, 0.0], name: None }).unwrap().created.unwrap()
}
fn c(n: NodeId, p: &str) -> (NodeId, String) {
    (n, p.to_string())
}
fn connect(a: NodeId, b: NodeId, port: &str) -> Command {
    Command::Connect { from: c(a, "output"), to: c(b, port) }
}
fn set(n: NodeId, p: &str, v: f32) -> Command {
    Command::SetParam { node: n, param: p.into(), value: ParamValue::Float(v) }
}

/// Applies, then the inverse: the graph must come back identical.
fn round_trip(g: &mut Graph, cmd: Command) {
    let before = g.clone();
    let a = g.apply(cmd).unwrap();
    assert_ne!(*g, before);
    g.apply(a.inverse.clone()).unwrap();
    assert_eq!(*g, before);
    g.apply(a.forward).unwrap();
    g.apply(a.inverse).unwrap();
    assert_eq!(*g, before);
}

/// Every label, category, parameter and choice of the registry is in the catalog.
#[test]
fn registry_texts_are_all_in_the_catalog() {
    for k in registry().list() {
        assert!(!k.label.is_empty() && !k.category.is_empty(), "{}", k.id);
        for p in &k.params {
            assert!(!p.label.is_empty(), "{}.{}", k.id, p.id);
            assert!(p.choices.iter().all(|c| !c.is_empty()), "{}.{}", k.id, p.id);
        }
    }
    let _ = crate::component::type_param();
    assert!(projekt_i18n::missing().is_empty(), "missing keys: {:?}", projekt_i18n::missing());
}

/// Every error has its message (a missing key would show the key).
#[test]
fn graph_errors_have_a_french_message() {
    let id = crate::NodeId(1);
    let errors = [
        GraphError::UnknownNodeKind("x".into()),
        GraphError::UnknownNode(id),
        GraphError::IncompatibleTypes { from: PortType::Texture, to: PortType::Value },
        GraphError::InvalidResolution([0, 9000]),
        GraphError::Cycle,
        GraphError::LegacyFormat(2),
    ];
    for e in errors {
        assert!(!e.to_string().starts_with("error.graph."), "{e:?}");
    }
    assert_eq!(GraphError::Cycle.to_string(), "ce lien créerait un cycle");
    assert_eq!(GraphError::InvalidResolution([0, 9000]).to_string(), "résolution invalide : 0x9000 (chaque côté entre 1 et 8192)");
    assert_eq!(GraphError::UnknownNode(id).to_string(), "nœud inconnu : NodeId(1)");
    assert!(projekt_i18n::missing().is_empty());
}

#[test]
fn registry_is_queryable() {
    let r = registry();
    for id in ["texture.color", "texture.noise", "texture.shader", "texture.mix", "output.screen", "value.lfo"] {
        let k = r.get(id).unwrap();
        assert!(!k.label.is_empty());
    }
    assert_eq!(r.get("texture.noise").unwrap().label, "Bruit");
    // 19 own params (code, p1 to p16, c1, c2), then the 4 common to Texture nodes.
    assert_eq!(r.get("texture.shader").unwrap().params.len(), 23);
    assert!(r.get("texture.shader").unwrap().input("a").unwrap().optional);
    assert_eq!(r.get("value.lfo").unwrap().outputs[0].type_, PortType::Channels);
    // At least the four original nodes (the list grows with each new node).
    assert!(r.by_category("Texture").len() >= 4);
    assert!(r.get("nimporte.quoi").is_none());
    serde_json::to_string(r).unwrap();
}

#[test]
fn add_and_inverse() {
    let mut g = Graph::new();
    let a = g.apply(Command::AddNode { kind: "texture.noise".into(), position: [1.0, 2.0], name: None }).unwrap();
    let id = a.created.unwrap();
    assert_eq!(g.node(id).unwrap().name, "Bruit");
    assert_eq!(g.node(id).unwrap().params["scale"], ParamValue::Float(4.0));
    g.apply(a.inverse).unwrap();
    assert!(g.node(id).is_none());
    // The id is not reused.
    assert_eq!(add(&mut g, "texture.noise"), NodeId(id.0 + 1));
}

#[test]
fn commands_and_inverses() {
    let mut g = Graph::new();
    let n = add(&mut g, "texture.noise");
    let m = add(&mut g, "texture.mix");
    round_trip(&mut g, connect(n, m, "a"));
    round_trip(&mut g, set(n, "scale", 8.0));
    round_trip(&mut g, Command::MoveNode { node: n, position: [10.0, 20.0] });
    round_trip(&mut g, Command::RenameNode { node: n, name: "Mon bruit".into() });
    g.apply(connect(n, m, "a")).unwrap();
    round_trip(&mut g, Command::Disconnect { from: c(n, "output"), to: c(m, "a") });
}

#[test]
fn removal_restores_links() {
    let mut g = Graph::new();
    let n = add(&mut g, "texture.noise");
    let m = add(&mut g, "texture.mix");
    let s = add(&mut g, "output.screen");
    g.apply(connect(n, m, "a")).unwrap();
    g.apply(connect(m, s, "input")).unwrap();
    g.apply(set(m, "factor", 0.9)).unwrap();
    let before = g.clone();
    let a = g.apply(Command::RemoveNode { node: m }).unwrap();
    assert_eq!(g.links().count(), 0);
    assert!(g.node(m).is_none());
    assert!(a.touched.contains(&n) && a.touched.contains(&s));
    g.apply(a.inverse).unwrap();
    assert_eq!(g, before);
}

#[test]
fn rejections() {
    let mut g = Graph::new();
    let n = add(&mut g, "texture.noise");
    let l = add(&mut g, "value.lfo");
    let m = add(&mut g, "texture.mix");
    let m2 = add(&mut g, "texture.mix");
    let rev = g.revision();
    // unknown node type
    assert!(matches!(
        g.apply(Command::AddNode { kind: "x.y".into(), position: [0.0; 2], name: None }),
        Err(GraphError::UnknownNodeKind(_))
    ));
    // type incompatible
    assert!(matches!(g.apply(connect(l, m, "a")), Err(GraphError::IncompatibleTypes { .. })));
    // missing port and wrong direction
    assert!(matches!(g.apply(connect(n, m, "zzz")), Err(GraphError::UnknownPort { .. })));
    assert!(matches!(
        g.apply(Command::Connect { from: c(m, "a"), to: c(n, "output") }),
        Err(GraphError::UnknownPort { .. })
    ));
    // unknown node
    let ghost = NodeId(999);
    assert_eq!(g.apply(connect(ghost, m, "a")), Err(GraphError::UnknownNode(ghost)));
    assert!(g.apply(Command::RemoveNode { node: ghost }).is_err());
    assert!(g.apply(Command::MoveNode { node: ghost, position: [0.0; 2] }).is_err());
    // params
    assert!(matches!(g.apply(set(n, "scale", 1000.0)), Err(GraphError::OutOfRange(_))));
    assert!(matches!(g.apply(set(n, "scale", f32::NAN)), Err(GraphError::NotFinite)));
    assert!(matches!(g.apply(set(n, "inexistant", 1.0)), Err(GraphError::UnknownParam { .. })));
    assert!(matches!(
        g.apply(Command::SetParam { node: n, param: "scale".into(), value: ParamValue::Int(3) }),
        Err(GraphError::WrongValueType(_))
    ));
    assert!(matches!(
        g.apply(Command::SetParam { node: n, param: "seed".into(), value: ParamValue::Int(-1) }),
        Err(GraphError::OutOfRange(_))
    ));
    assert!(matches!(g.apply(Command::RenameNode { node: n, name: "  ".into() }), Err(GraphError::EmptyName)));
    assert!(matches!(g.apply(Command::Disconnect { from: c(n, "output"), to: c(m, "a") }), Err(GraphError::LinkNotFound)));
    // input already taken
    g.apply(connect(n, m, "a")).unwrap();
    assert!(matches!(g.apply(connect(n, m, "a")), Err(GraphError::InputOccupied { .. })));
    // cycle (direct and self-link)
    g.apply(connect(m, m2, "a")).unwrap();
    let feedback = Command::Connect { from: c(m2, "output"), to: c(m, "b") };
    assert_eq!(g.apply(feedback), Err(GraphError::Cycle));
    assert_eq!(g.apply(Command::Connect { from: c(m, "output"), to: c(m, "b") }), Err(GraphError::Cycle));
    // nothing moved except the 2 valid links
    assert_eq!(g.revision(), rev + 2);
    assert_eq!(g.links().count(), 2);
}

#[test]
fn atomic_batch_rolls_back_on_error() {
    let mut g = Graph::new();
    let n = add(&mut g, "texture.noise");
    let before = g.clone();
    let rev = g.revision();
    let r = g.apply(Command::Batch(vec![
        Command::AddNode { kind: "texture.mix".into(), position: [0.0; 2], name: None },
        set(n, "scale", 2.0),
        set(n, "scale", 5000.0),
    ]));
    assert!(r.is_err());
    assert_eq!(g, before);
    assert_eq!(g.revision(), rev);
    // Lot valide : un seul inverse annule tout.
    let a = g.apply(Command::Batch(vec![
        Command::AddNode { kind: "texture.mix".into(), position: [0.0; 2], name: None },
        set(n, "scale", 2.0),
    ])).unwrap();
    assert_eq!(g.revision(), rev + 1);
    assert_eq!(g.nodes().count(), 2);
    g.apply(a.inverse).unwrap();
    // Ids are never reused: only `next_id` differs.
    assert!(g.nodes().eq(before.nodes()) && g.links().eq(before.links()));
}

#[test]
fn undo_redo() {
    let mut h = History::new(Graph::new());
    let a = h.apply(Command::AddNode { kind: "texture.noise".into(), position: [0.0; 2], name: None }).unwrap();
    let n = a.created.unwrap();
    let b = h.apply(Command::AddNode { kind: "texture.mix".into(), position: [0.0; 2], name: None }).unwrap();
    let m = b.created.unwrap();
    h.apply(connect(n, m, "a")).unwrap();
    h.apply(set(n, "scale", 9.0)).unwrap();
    let final_ = h.graph().clone();
    while h.undo().unwrap().is_some() {}
    assert_eq!(h.graph().nodes().count(), 0);
    assert!(!h.can_undo() && h.can_redo());
    while h.redo().unwrap().is_some() {}
    assert_eq!(*h.graph(), final_);
    // A new command clears the redo stack.
    h.undo().unwrap();
    h.apply(set(n, "scale", 3.0)).unwrap();
    assert!(!h.can_redo());
    assert!(h.redo().unwrap().is_none());
}

#[test]
fn gesture_grouping() {
    let mut h = History::new(Graph::new());
    let n = h.apply(Command::AddNode { kind: "texture.noise".into(), position: [0.0; 2], name: None }).unwrap().created.unwrap();
    // Without a group, no merge.
    h.apply(set(n, "scale", 1.0)).unwrap();
    h.apply(set(n, "scale", 2.0)).unwrap();
    h.undo().unwrap();
    assert_eq!(h.graph().node(n).unwrap().params["scale"], ParamValue::Float(1.0));
    h.redo().unwrap();
    // Group: one gesture, one entry.
    h.begin_group();
    for i in 0..10 {
        h.apply(set(n, "scale", 10.0 + i as f32)).unwrap();
        h.apply(Command::MoveNode { node: n, position: [i as f32, 0.0] }).unwrap();
    }
    h.end_group();
    assert_eq!(h.graph().node(n).unwrap().params["scale"], ParamValue::Float(19.0));
    h.undo().unwrap();
    assert_eq!(h.graph().node(n).unwrap().params["scale"], ParamValue::Float(2.0));
    assert_eq!(h.graph().node(n).unwrap().position, [0.0, 0.0]);
    h.redo().unwrap();
    assert_eq!(h.graph().node(n).unwrap().params["scale"], ParamValue::Float(19.0));
    // A single undo does not touch the previous entry.
    h.undo().unwrap();
    assert_eq!(h.graph().node(n).unwrap().params["scale"], ParamValue::Float(2.0));
    // Merge by explicit key.
    for v in [3.0, 4.0, 5.0] {
        h.apply_with_key(set(n, "scale", v), "glisse").unwrap();
    }
    h.undo().unwrap();
    assert_eq!(h.graph().node(n).unwrap().params["scale"], ParamValue::Float(2.0));
}

#[test]
fn no_merge_after_undo_or_redo() {
    let mut h = History::new(Graph::new());
    let n = h.apply(Command::AddNode { kind: "texture.noise".into(), position: [0.0; 2], name: None }).unwrap().created.unwrap();
    let scale = |h: &History| h.graph().node(n).unwrap().params["scale"].clone();
    h.apply_with_key(set(n, "scale", 1.0), "k").unwrap();
    h.apply_with_key(set(n, "scale", 2.0), "j").unwrap();
    h.undo().unwrap();
    assert_eq!(scale(&h), ParamValue::Float(1.0));
    // Same key as the entry that became the last one: a new entry, not a merge.
    h.apply_with_key(set(n, "scale", 3.0), "k").unwrap();
    h.undo().unwrap();
    assert_eq!(scale(&h), ParamValue::Float(1.0));
    // Same after a redo.
    h.redo().unwrap();
    h.apply_with_key(set(n, "scale", 5.0), "k").unwrap();
    h.undo().unwrap();
    assert_eq!(scale(&h), ParamValue::Float(3.0));
}

#[test]
fn batch_in_history_is_one_entry() {
    let mut h = History::new(Graph::new());
    h.apply_batch(vec![
        Command::AddNode { kind: "texture.noise".into(), position: [0.0; 2], name: None },
        Command::AddNode { kind: "texture.mix".into(), position: [0.0; 2], name: None },
    ]).unwrap();
    assert!(h.apply_batch(vec![Command::RemoveNode { node: NodeId(1) }, Command::RemoveNode { node: NodeId(77) }]).is_err());
    assert_eq!(h.graph().nodes().count(), 2);
    h.undo().unwrap();
    assert_eq!(h.graph().nodes().count(), 0);
    assert!(h.undo().unwrap().is_none());
    h.redo().unwrap();
    assert_eq!(h.graph().nodes().count(), 2);
}

#[test]
fn revision_and_touched_nodes() {
    let mut g = Graph::new();
    let n = add(&mut g, "texture.noise");
    let m = add(&mut g, "texture.mix");
    let r = g.revision();
    assert_eq!(r, 2);
    g.apply(connect(n, m, "a")).unwrap();
    assert_eq!(g.revision(), r + 1);
    let a = g.apply(set(n, "scale", 2.0)).unwrap();
    assert_eq!(a.touched, vec![n]);
    assert_eq!(g.revision(), r + 2);
}

#[test]
fn serialization_round_trip() {
    let mut g = Graph::new();
    let n = add(&mut g, "texture.noise");
    let s = add(&mut g, "texture.shader");
    let e = add(&mut g, "output.screen");
    g.apply(connect(n, s, "a")).unwrap();
    g.apply(connect(s, e, "input")).unwrap();
    g.apply(Command::SetParam { node: s, param: "code".into(), value: ParamValue::Text("// é".into()) }).unwrap();
    g.apply(set(s, "p1", 0.25)).unwrap();
    let json = g.to_json();
    assert!(json.contains("\"version\""));
    let g2 = Graph::from_json(&json).unwrap();
    assert_eq!(g, g2);
    assert_eq!(g2.to_json(), json);
    // Ids continue after reloading.
    let mut g2 = g2;
    assert_eq!(add(&mut g2, "texture.mix"), NodeId(4));
    // Future version and invalid JSON
    let future_version = json.replacen("\"version\": 2", "\"version\": 99", 1);
    assert_eq!(Graph::from_json(&future_version), Err(GraphError::UnsupportedVersion(99)));
    assert!(matches!(Graph::from_json("{"), Err(GraphError::Json(_))));
}

#[test]
fn load_rejects_inconsistent_counter_or_id() {
    let mut g = Graph::new();
    add(&mut g, "texture.noise");
    add(&mut g, "texture.mix");
    let json = g.to_json();
    // Counter too low: a creation would overwrite an existing node.
    let bad = json.replacen("\"next_id\": 3", "\"next_id\": 1", 1);
    assert_ne!(bad, json);
    assert_eq!(Graph::from_json(&bad), Err(GraphError::InconsistentCounter { next: 1, max: 2 }));
    // Node id different from its key.
    let bad = json.replacen("\"id\": 2", "\"id\": 7", 1);
    assert_ne!(bad, json);
    assert_eq!(Graph::from_json(&bad), Err(GraphError::InconsistentId(NodeId(2))));
    // The healthy file reloads.
    assert!(Graph::from_json(&json).is_ok());
}

#[test]
fn empty_name_rejected_on_load_and_restore() {
    let mut g = Graph::new();
    let n = add(&mut g, "texture.noise");
    let json = g.to_json();
    let bad = json.replacen("\"name\": \"Bruit\"", "\"name\": \"  \"", 1);
    assert_ne!(bad, json);
    assert_eq!(Graph::from_json(&bad), Err(GraphError::EmptyName));
    let mut node = g.node(n).unwrap().clone();
    g.apply(Command::RemoveNode { node: n }).unwrap();
    let before = g.clone();
    node.name = String::new();
    assert_eq!(g.apply(Command::RestoreNode { node, links: vec![] }), Err(GraphError::EmptyName));
    assert_eq!(g, before);
}

#[test]
fn default_shader_follows_image_contract() {
    let k = registry().get("texture.shader").unwrap();
    let ParamValue::Text(code) = &k.param("code").unwrap().default else { panic!("code non textuel") };
    assert!(code.contains("fn image(uv: vec2<f32>, t: f32)"));
    assert!(!code.contains("fn effect"));
}

#[test]
fn topological_order() {
    let mut g = Graph::new();
    let b1 = add(&mut g, "texture.noise");
    let b2 = add(&mut g, "texture.noise");
    let mix = add(&mut g, "texture.mix");
    let sh = add(&mut g, "texture.shader");
    let out = add(&mut g, "output.screen");
    let unused = add(&mut g, "texture.color");
    g.apply(connect(b1, mix, "a")).unwrap();
    g.apply(connect(b2, mix, "b")).unwrap();
    g.apply(connect(mix, sh, "a")).unwrap();
    g.apply(connect(sh, out, "input")).unwrap();
    let order = g.evaluation_order(&[out]).unwrap();
    assert_eq!(order, vec![b1, b2, mix, sh, out]);
    assert!(!order.contains(&unused));
    let pos = |x| order.iter().position(|n| *n == x).unwrap();
    for l in g.links() {
        assert!(pos(l.from.node) < pos(l.to.node));
    }
    // Several outputs: no duplicate.
    assert_eq!(g.evaluation_order(&[mix, out]).unwrap(), vec![b1, b2, mix, sh, out]);
    assert!(g.evaluation_order(&[NodeId(500)]).is_err());
    assert!(g.evaluation_order(&[]).unwrap().is_empty());
}

#[test]
fn registry_contains_prototype_nodes() {
    let r = registry();
    for id in ["texture.color", "texture.noise", "texture.shader", "texture.mix", "output.screen", "value.lfo"] {
        assert!(r.get(id).is_some(), "{id} absent du registre");
    }
    // Each definition registers once, under its own id.
    assert_eq!(Registry::builtin().list().count(), r.list().count());
}

#[test]
fn texture_nodes_carry_common_params() {
    use crate::resolution::*;
    for def in registry().list() {
        let common = [PARAM_RESOLUTION, PARAM_WIDTH, PARAM_HEIGHT, PARAM_FORMAT];
        for p in common {
            assert_eq!(def.param(p).is_some(), def.produces_texture(), "{} / {p}", def.id);
        }
    // The tex_ prefix is reserved for common params.
        for p in &def.params {
            assert!(!p.id.starts_with(COMMON_PREFIX) || common.contains(&p.id.as_str()), "{} / {}", def.id, p.id);
        }
    }
    // The output relays its input: no texture param, only the chosen screen.
    let ids: Vec<&str> = registry().get("output.screen").unwrap().params.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, vec!["screen"]);
}

fn set_int(n: NodeId, p: &str, v: i32) -> Command {
    Command::SetParam { node: n, param: p.into(), value: ParamValue::Int(v) }
}

#[test]
fn resolution_inherited_from_first_linked_input() {
    use crate::resolution::*;
    let mut g = Graph::new();
    assert_eq!(g.resolution(), DEFAULT_PROJECT_RESOLUTION);
    let a = add(&mut g, "texture.color");
    let b = add(&mut g, "texture.color");
    let m = add(&mut g, "texture.mix");
    let sh = add(&mut g, "texture.shader");
    let out = add(&mut g, "output.screen");
    let size = |g: &Graph, n| g.texture_output(n).map(|s| (s.width, s.height));
    // No input: project resolution.
    assert_eq!(size(&g, m), Some((1920, 1080)));
    assert_eq!(g.texture_output(m).unwrap().format, TextureFormat::Rgba16Float);
    assert_eq!(g.texture_output(out), None);
    g.apply(set_int(a, PARAM_RESOLUTION, ResolutionMode::Fixed as i32)).unwrap();
    g.apply(set_int(a, PARAM_WIDTH, 320)).unwrap();
    g.apply(set_int(a, PARAM_HEIGHT, 200)).unwrap();
    g.apply(set_int(b, PARAM_RESOLUTION, ResolutionMode::Fixed as i32)).unwrap();
    g.apply(set_int(b, PARAM_WIDTH, 64)).unwrap();
    g.apply(set_int(b, PARAM_HEIGHT, 64)).unwrap();
    assert_eq!(size(&g, a), Some((320, 200)));
    // Only b is linked: it provides the resolution.
    g.apply(connect(b, m, "b")).unwrap();
    assert_eq!(size(&g, m), Some((64, 64)));
    // a, the first input of the definition, wins as soon as it is linked; and inheritance propagates.
    g.apply(connect(a, m, "a")).unwrap();
    g.apply(connect(m, sh, "b")).unwrap();
    assert_eq!(size(&g, m), Some((320, 200)));
    assert_eq!(size(&g, sh), Some((320, 200)));
    // Project mode: ignores the inputs, follows the project resolution.
    g.apply(set_int(m, PARAM_RESOLUTION, ResolutionMode::Project as i32)).unwrap();
    assert_eq!(size(&g, m), Some((1920, 1080)));
    g.apply(Command::SetResolution { resolution: [800, 600] }).unwrap();
    assert_eq!(size(&g, m), Some((800, 600)));
    assert_eq!(size(&g, sh), Some((800, 600)));
    // Format set by the node, not inherited.
    g.apply(set_int(m, PARAM_FORMAT, TextureFormat::Rgba8 as i32)).unwrap();
    assert_eq!(g.texture_output(m).unwrap().format, TextureFormat::Rgba8);
    assert_eq!(g.texture_output(sh).unwrap().format, TextureFormat::Rgba16Float);
}

#[test]
fn project_resolution_settable_undoable_and_saved() {
    use crate::resolution::*;
    let mut g = Graph::new();
    add(&mut g, "texture.noise");
    round_trip(&mut g, Command::SetResolution { resolution: [640, 480] });
    let before = g.clone();
    for bad in [[0, 480], [640, SIDE_MAX + 1]] {
        assert_eq!(g.apply(Command::SetResolution { resolution: bad }), Err(GraphError::InvalidResolution(bad)));
    }
    assert_eq!(g, before);
    g.apply(Command::SetResolution { resolution: [640, 480] }).unwrap();
    let json = g.to_json();
    assert_eq!(Graph::from_json(&json).unwrap().resolution(), [640, 480]);
    // A file without resolution (older than the setting) keeps the historical resolution.
    let mut v: serde_json::Value = serde_json::from_str(&json).unwrap();
    v.as_object_mut().unwrap().remove("resolution");
    assert_eq!(Graph::from_json(&v.to_string()).unwrap().resolution(), LEGACY_RESOLUTION);
    v["resolution"] = serde_json::json!([0, 10]);
    assert_eq!(Graph::from_json(&v.to_string()), Err(GraphError::InvalidResolution([0, 10])));
}

fn bind_param(n: NodeId, p: &str, source: NodeId, channel: &str) -> Command {
    Command::BindParam { node: n, param: p.into(), binding: Binding::new(source, channel) }
}

#[test]
fn binding_commands_and_inverses() {
    let mut g = Graph::new();
    let lfo = add(&mut g, "value.lfo");
    let noise = add(&mut g, "texture.noise");
    round_trip(&mut g, bind_param(noise, "scale", lfo, "value"));
    // Rebinding: the inverse restores the previous one.
    g.apply(bind_param(noise, "scale", lfo, "value")).unwrap();
    let mut l2 = Binding::new(lfo, "autre");
    l2.scale = 2.0;
    l2.range = Some([0.0, 5.0]);
    round_trip(&mut g, Command::BindParam { node: noise, param: "scale".into(), binding: l2 });
    round_trip(&mut g, Command::UnbindParam { node: noise, param: "scale".into() });
    assert_eq!(
        g.apply(Command::UnbindParam { node: noise, param: "seed".into() }),
        Err(GraphError::BindingNotFound("seed".into()))
    );
}

#[test]
fn binding_validations() {
    let mut g = Graph::new();
    let lfo = add(&mut g, "value.lfo");
    let noise = add(&mut g, "texture.noise");
    let shader = add(&mut g, "texture.shader");
    // The channel is not checked at edit time.
    g.apply(bind_param(noise, "scale", lfo, "inexistant")).unwrap();
    assert!(matches!(g.apply(bind_param(noise, "inconnu", lfo, "value")), Err(GraphError::UnknownParam { .. })));
    assert!(matches!(g.apply(bind_param(shader, "code", lfo, "value")), Err(GraphError::ParamNotBindable(_))));
    let maths = add(&mut g, "channels.math");
    assert!(matches!(g.apply(bind_param(maths, "operand", maths, "value")), Err(GraphError::Cycle)));
    assert!(matches!(g.apply(bind_param(noise, "scale", shader, "value")), Err(GraphError::SourceWithoutChannels(_))));
    assert!(matches!(g.apply(bind_param(noise, "scale", NodeId(99), "value")), Err(GraphError::UnknownNode(_))));
    assert!(matches!(g.apply(bind_param(noise, "scale", lfo, " ")), Err(GraphError::EmptyChannel)));
    let mut l = Binding::new(lfo, "value");
    l.scale = f32::NAN;
    assert_eq!(g.apply(Command::BindParam { node: noise, param: "scale".into(), binding: l }), Err(GraphError::NotFinite));
}

#[test]
fn binding_cycle_rejected_and_evaluation_order() {
    let mut g = Graph::new();
    let lfo = add(&mut g, "value.lfo");
    let maths = add(&mut g, "channels.math");
    let noise = add(&mut g, "texture.noise");
    // lfo -> math (link), math -> noise (binding): noise evaluated after both.
    g.apply(connect(lfo, maths, "a")).unwrap();
    g.apply(bind_param(noise, "scale", maths, "value")).unwrap();
    let order = g.evaluation_order(&[noise]).unwrap();
    assert_eq!(order, vec![lfo, maths, noise]);
    // A binding that would close a loop is rejected, including through a link.
    assert_eq!(g.apply(bind_param(lfo, "frequency", maths, "value")), Err(GraphError::Cycle));
    // And so is a link that would close a loop formed by a binding.
    let maths2 = add(&mut g, "channels.math");
    g.apply(bind_param(maths2, "operand", maths, "value")).unwrap();
    assert_eq!(g.apply(connect(maths2, maths, "b")), Err(GraphError::Cycle));
}

#[test]
fn binding_source_removal_and_inverse() {
    let mut g = Graph::new();
    let lfo = add(&mut g, "value.lfo");
    let noise = add(&mut g, "texture.noise");
    g.apply(bind_param(noise, "scale", lfo, "value")).unwrap();
    round_trip(&mut g, Command::RemoveNode { node: lfo });
    assert!(g.node(noise).unwrap().bindings.contains_key("scale"));
    // Removing the bound node then undoing also restores its binding.
    round_trip(&mut g, Command::RemoveNode { node: noise });
}

#[test]
fn binding_json_round_trip_and_old_files() {
    let mut g = Graph::new();
    let lfo = add(&mut g, "value.lfo");
    let noise = add(&mut g, "texture.noise");
    g.apply(bind_param(noise, "scale", lfo, "value")).unwrap();
    let json = g.to_json();
    assert_eq!(Graph::from_json(&json).unwrap(), g);
    // Without a binding, the field is not written: files stay compatible.
    g.apply(Command::UnbindParam { node: noise, param: "scale".into() }).unwrap();
    assert!(!g.to_json().contains("bindings"));
    // An old file (without the field) loads.
    let old = include_str!("../../../examples/v3/demo.projekt");
    assert!(!old.contains("bindings"));
    Graph::from_json(old).unwrap();
    // A file with a cyclic binding is rejected.
    let mut cyc = Graph::new();
    let a = add(&mut cyc, "channels.math");
    let b = add(&mut cyc, "channels.math");
    let mut v: serde_json::Value = serde_json::from_str(&cyc.to_json()).unwrap();
    let target = |s: NodeId| serde_json::json!({"operand": {"source": s.0, "channel": "value", "scale": 1.0, "offset": 0.0}});
    v["nodes"][a.0.to_string()]["bindings"] = target(b);
    v["nodes"][b.0.to_string()]["bindings"] = target(a);
    assert!(matches!(Graph::from_json(&v.to_string()), Err(GraphError::Cycle)));
}

#[test]
fn binding_via_history_with_undo() {
    let mut h = History::new(Graph::new());
    let lfo = h.apply(Command::AddNode { kind: "value.lfo".into(), position: [0.0; 2], name: None }).unwrap().created.unwrap();
    let noise = h.apply(Command::AddNode { kind: "texture.noise".into(), position: [0.0; 2], name: None }).unwrap().created.unwrap();
    let before = h.graph().clone();
    h.apply(bind_param(noise, "scale", lfo, "value")).unwrap();
    assert_eq!(h.graph().node(noise).unwrap().bindings.len(), 1);
    h.undo().unwrap();
    assert_eq!(*h.graph(), before);
    h.redo().unwrap();
    assert_eq!(h.graph().node(noise).unwrap().bindings.len(), 1);
}

// ---------------------------------------------------------------------------
// Comments and frames
// ---------------------------------------------------------------------------

fn frame(title: &str) -> Comment {
    let mut c = Comment::new(CommentKind::Frame, [10.0, 20.0], [300.0, 200.0]);
    c.title = title.into();
    c
}

#[test]
fn comments_add_remove_and_inverses() {
    let mut g = Graph::new();
    let a = g.apply(Command::AddComment { comment: frame("Entrée") }).unwrap();
    let id = CommentId(1);
    assert_eq!(g.comment(id).unwrap().title, "Entrée");
    assert_eq!(g.next_comment_id(), CommentId(2));
    // The forward command carries the id: replayable identically.
    assert!(matches!(&a.forward, Command::RestoreComment { comment } if comment.id == id));
    // The id counter is never given back: undo only removes the frame.
    let b = g.apply(Command::AddComment { comment: frame("Autre") }).unwrap();
    assert_eq!(g.comments().count(), 2);
    g.apply(b.inverse).unwrap();
    assert_eq!(g.comments().count(), 1);
    assert_eq!(g.next_comment_id(), CommentId(3));
    let mut modified = g.comment(id).unwrap().clone();
    modified.title = "Renommé".into();
    modified.position = [0.0, 0.0];
    round_trip(&mut g, Command::UpdateComment { comment: modified });
    round_trip(&mut g, Command::RemoveComment { id });
}

#[test]
fn invalid_comments_rejected() {
    let mut g = Graph::new();
    let mut c = frame("x");
    c.size = [0.0, 10.0];
    assert_eq!(g.apply(Command::AddComment { comment: c }).unwrap_err(), GraphError::InvalidSize);
    let mut c = frame("x");
    c.position = [f32::NAN, 0.0];
    assert_eq!(g.apply(Command::AddComment { comment: c }).unwrap_err(), GraphError::NotFinite);
    assert_eq!(g.apply(Command::RemoveComment { id: CommentId(9) }).unwrap_err(), GraphError::UnknownComment(CommentId(9)));
    let mut unknown = frame("x");
    unknown.id = CommentId(5);
    assert!(g.apply(Command::UpdateComment { comment: unknown }).is_err());
}

#[test]
fn comments_serialized_and_old_files_readable() {
    let mut g = Graph::new();
    add(&mut g, "texture.noise");
    // Without a comment, the JSON stays as before (compatible both ways).
    let json = g.to_json();
    assert!(!json.contains("comments") && !json.contains("next_comment"));
    assert_eq!(Graph::from_json(&json).unwrap(), g);
    g.apply(Command::AddComment { comment: frame("Zone") }).unwrap();
    let json = g.to_json();
    assert!(json.contains("comments"));
    let reloaded = Graph::from_json(&json).unwrap();
    assert_eq!(reloaded, g);
    assert_eq!(reloaded.next_comment_id(), CommentId(2));
}

#[test]
fn comments_in_atomic_batch() {
    let mut g = Graph::new();
    let before = g.clone();
    let batch = Command::Batch(vec![
        Command::AddComment { comment: frame("a") },
        Command::RemoveComment { id: CommentId(42) },
    ]);
    assert!(g.apply(batch).is_err());
    assert_eq!(g, before);
}

#[test]
fn legacy_file_is_refused_with_the_migration_script_in_the_message() {
    let legacy = r#"{"version": 1, "next_id": 1, "nodes": {}, "links": [], "commentaires": {}}"#;
    let err = Graph::from_json(legacy).unwrap_err();
    assert_eq!(err, GraphError::LegacyFormat(1));
    assert!(err.to_string().contains("scripts/migrate-projekt.py"));
    let legacy_component = r#"{"format": "projekt.composant", "version": 1, "noeuds": [], "liens": []}"#;
    assert_eq!(crate::ComponentFile::from_json(legacy_component), Err(GraphError::LegacyFormat(1)));
}

#[test]
fn node_size_round_trip_with_and_without_size() {
    let mut g = Graph::new();
    let n = add(&mut g, "texture.noise");
    // Automatic size: the field is not written, the file stays as before.
    let json = g.to_json();
    assert!(!json.contains("\"size\""));
    assert_eq!(g.node(n).unwrap().body_size(), Node::SIZE_DEFAULT);
    // Resized node: the field is written and reloaded identically.
    g.apply(Command::ResizeNode { node: n, size: Some([300.0, 200.0]) }).unwrap();
    let json = g.to_json();
    assert!(json.contains("\"size\""));
    let reloaded = Graph::from_json(&json).unwrap();
    assert_eq!(reloaded, g);
    assert_eq!(reloaded.node(n).unwrap().body_size(), [300.0, 200.0]);
    // Back to the automatic size: the field disappears again.
    g.apply(Command::ResizeNode { node: n, size: None }).unwrap();
    assert!(!g.to_json().contains("\"size\""));
    // Old files (no size anywhere) load with the automatic size.
    let old = include_str!("../../../examples/v3/demo.projekt");
    assert!(!old.contains("\"size\""));
    let demo = Graph::from_json(old).unwrap();
    assert!(demo.nodes().all(|n| n.size.is_none()));
}

#[test]
fn resize_command_is_undoable_and_validated() {
    let mut h = History::new(Graph::new());
    let n = h.apply(Command::AddNode { kind: "texture.noise".into(), position: [0.0; 2], name: None }).unwrap().created.unwrap();
    let before = h.graph().clone();
    h.apply(Command::ResizeNode { node: n, size: Some([250.0, 150.0]) }).unwrap();
    assert_eq!(h.graph().node(n).unwrap().size, Some([250.0, 150.0]));
    h.undo().unwrap();
    assert_eq!(*h.graph(), before, "undo restores the automatic size");
    h.redo().unwrap();
    assert_eq!(h.graph().node(n).unwrap().size, Some([250.0, 150.0]));
    // Out of the limits or not finite: refused, graph unchanged.
    let rev = h.graph().revision();
    let too_small = Command::ResizeNode { node: n, size: Some([Node::SIZE_MIN[0] - 1.0, 100.0]) };
    assert_eq!(h.apply(too_small), Err(GraphError::InvalidSize));
    assert!(matches!(h.apply(Command::ResizeNode { node: n, size: Some([f32::NAN, 100.0]) }), Err(GraphError::NotFinite)));
    assert_eq!(h.graph().revision(), rev);
    assert_eq!(h.graph().node(n).unwrap().size, Some([250.0, 150.0]));
    // A file with a size out of the limits is refused.
    let mut v: serde_json::Value = serde_json::from_str(&h.graph().to_json()).unwrap();
    v["nodes"][n.0.to_string()]["size"] = serde_json::json!([10.0, 10.0]);
    assert_eq!(Graph::from_json(&v.to_string()), Err(GraphError::InvalidSize));
}

#[test]
fn resize_drag_is_one_history_entry() {
    let mut h = History::new(Graph::new());
    let n = h.apply(Command::AddNode { kind: "texture.noise".into(), position: [0.0; 2], name: None }).unwrap().created.unwrap();
    let key = format!("resize:{}:7", n.0);
    for step in 1..=5 {
        let w = 168.0 + 10.0 * step as f32;
        h.apply_with_key(Command::ResizeNode { node: n, size: Some([w, 94.5]) }, &key).unwrap();
    }
    assert_eq!(h.graph().node(n).unwrap().size, Some([218.0, 94.5]));
    // One undo takes the whole drag back.
    h.undo().unwrap();
    assert_eq!(h.graph().node(n).unwrap().size, None);
    assert!(h.can_undo(), "l'ajout du nœud reste annulable");
}

#[test]
fn path_parameters_declare_their_nature() {
    use crate::{ParamKind, PathKind, registry};
    for def in registry().list() {
        for p in &def.params {
            // Every parameter named like a path is declared as such, and only `Text` ones are.
            if matches!(p.id.as_str(), "file" | "font" | "folder") {
                assert!(p.path.is_some(), "{}.{}", def.id, p.id);
            }
            if p.path.is_some() {
                assert_eq!(p.type_, ParamKind::Text, "{}.{}", def.id, p.id);
            }
        }
    }
    let path = |kind: &str, id: &str| registry().get(kind).and_then(|d| d.param(id)).and_then(|p| p.path.clone()).unwrap();
    for kind in ["texture.text", "geometry.text", "texture.subtitles"] {
        assert_eq!(path(kind, "font"), PathKind::File { extensions: vec!["ttf".into(), "otf".into()] }, "{kind}");
    }
    assert_eq!(path("texture.subtitles", "file"), PathKind::File { extensions: vec!["srt".into(), "lrc".into()] });
    assert_eq!(path("audio.analysis", "file"), path("audio.player", "file"));
    assert_eq!(path("output.file", "folder"), PathKind::Folder);
    // A device is not a file of the project.
    assert_eq!(registry().get("output.v4l2loopback").and_then(|d| d.param("device")).and_then(|p| p.path.clone()), None);
}

#[test]
fn a_path_kind_accepts_by_extension_or_folder() {
    use crate::PathKind;
    use std::path::Path;
    let file = PathKind::File { extensions: vec!["ttf".into()] };
    assert!(file.accepts(Path::new("/a/Font.TTF"), false));
    assert!(!file.accepts(Path::new("/a/font.otf"), false));
    assert!(!file.accepts(Path::new("/a/folder.ttf"), true));
    assert!(PathKind::Folder.accepts(Path::new("/a/b"), true));
    assert!(!PathKind::Folder.accepts(Path::new("/a/b.mp4"), false));
}

/// Test-only kind with a `Points` parameter (no built-in node uses the type yet). Texts are
/// set directly: the catalog does not know it.
mod points_kind {
    use crate::*;

    fn definition() -> NodeKindDef {
        // Borrows the texts of an existing kind, so the catalog sees no unknown key.
        let mut def = NodeKindDef::new("value.lfo", "value");
        def.id = "test.points".into();
        def.label = "Test points".into();
        let mut p = ParamDef::new("pts", ParamValue::Points(regular_grid(2, 2))).range(0.0, 1.0).max_points(4);
        p.label = "Points".into();
        def.with_param(p)
    }
    define_node!(definition);
}

fn points(v: &[[f32; 2]]) -> ParamValue {
    ParamValue::Points(v.to_vec())
}

#[test]
fn points_param_is_validated_and_saved() {
    let mut g = Graph::new();
    let n = add(&mut g, "test.points");
    let set_pts = |v: ParamValue| Command::SetParam { node: n, param: "pts".into(), value: v };
    g.apply(set_pts(points(&[[0.1, 0.2], [0.3, 0.4], [0.5, 0.6]]))).unwrap();
    assert!(matches!(g.apply(set_pts(points(&[[0.0; 2]; 5]))), Err(GraphError::TooManyPoints(_))));
    assert!(matches!(g.apply(set_pts(points(&[[f32::NAN, 0.0]]))), Err(GraphError::NotFinite)));
    assert!(matches!(g.apply(set_pts(points(&[[2.0, 0.0]]))), Err(GraphError::OutOfRange(_))));
    assert!(matches!(g.apply(set_pts(ParamValue::Float(1.0))), Err(GraphError::WrongValueType(_))));
    // Not bindable to a channel.
    let lfo = add(&mut g, "value.lfo");
    assert!(matches!(g.apply(bind_param(n, "pts", lfo, "value")), Err(GraphError::ParamNotBindable(_))));
    // The file reloads identically.
    let back = Graph::from_json(&g.to_json()).unwrap();
    assert_eq!(back, g);
}

#[test]
fn points_set_param_is_undoable_and_redoable() {
    let mut h = History::new(Graph::new());
    let n = h.apply(Command::AddNode { kind: "test.points".into(), position: [0.0, 0.0], name: None }).unwrap().created.unwrap();
    let before = h.graph().clone();
    let value = points(&[[0.25, 0.75], [0.5, 0.5]]);
    h.apply(Command::SetParam { node: n, param: "pts".into(), value: value.clone() }).unwrap();
    assert_eq!(h.graph().node(n).unwrap().params["pts"], value);
    h.undo().unwrap();
    assert_eq!(*h.graph(), before);
    h.redo().unwrap();
    assert_eq!(h.graph().node(n).unwrap().params["pts"], value);
}
