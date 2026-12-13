//! Binding of a numeric parameter to a channel, in the parameters panel: "Lier"
//! button, choice of the Channels node and of the channel, scale, offset, range, unbind. Everything goes
//! through `BindParam` / `UnbindParam` applied to the history.

use egui::{Color32, RichText};
use projekt_engine::Engine;
use projekt_graph::{Command, Graph, History, Binding, NodeId, ParamDef, ParamKind, ParamValue, PortType, registry};

use crate::midi_learn::MidiLearn;
use crate::sync::apply;

/// True if the parameter can be bound to a channel (numeric).
pub fn is_bindable(p: &ParamDef) -> bool {
    p.choices.is_empty() && matches!(p.type_, ParamKind::Float | ParamKind::Int | ParamKind::Vec2 | ParamKind::Vec3 | ParamKind::Color)
}

/// True if a binding (on the whole parameter or on one of its colour components) drives `param`.
pub fn is_bound(bindings: &std::collections::BTreeMap<String, Binding>, param: &str) -> bool {
    bindings.keys().any(|k| projekt_graph::split_binding_key(k).0 == param)
}

/// Graph nodes that produce channels (possible binding sources), at the level
/// of the `target` node (a binding does not cross a component boundary).
pub fn sources(g: &Graph, target: NodeId) -> Vec<(NodeId, String)> {
    let level = g.parent_of(target);
    g.children(level)
        .filter(|n| registry().get(&n.kind).is_some_and(|k| k.outputs.iter().any(|s| s.type_ == PortType::Channels)))
        .map(|n| (n.id, n.name.clone()))
        .collect()
}

/// Row of the parameters panel a wire can be dropped on: a bindable parameter (or one colour
/// component, `param` then being its binding key) of `node`, with its place on screen.
#[derive(Clone, Debug, PartialEq)]
pub struct DropRow {
    pub node: NodeId,
    pub param: String,
    pub rect: egui::Rect,
}

/// Rows published by the parameters panel this frame (see [`publish_rows`]).
fn rows_id() -> egui::Id {
    egui::Id::NULL.with("projekt_binding_drop_rows")
}

/// Forgets the rows of the previous frame (the panel publishes them again while it is drawn).
pub fn begin_rows(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(rows_id(), Vec::<DropRow>::new()));
}

/// Adds one row to the ones the panel publishes this frame.
pub fn publish_row(ctx: &egui::Context, row: DropRow) {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Vec<DropRow>>(rows_id()).push(row));
}

/// Rows published this frame.
pub fn rows(ctx: &egui::Context) -> Vec<DropRow> {
    ctx.data(|d| d.get_temp::<Vec<DropRow>>(rows_id())).unwrap_or_default()
}

/// Row under the point `p`, the last published one when they overlap.
pub fn row_at(rows: &[DropRow], p: egui::Pos2) -> Option<&DropRow> {
    rows.iter().rev().find(|r| r.rect.contains(p))
}

/// Command binding `param` of `node` to `channel` of `source`, with the default scale, offset and range.
pub fn bind_command(node: NodeId, param: &str, source: NodeId, channel: &str) -> Command {
    Command::BindParam { node, param: param.to_string(), binding: Binding::new(source, channel) }
}

/// What a wire from a Channels output dropped on a row leads to.
#[derive(Clone, Debug, PartialEq)]
pub enum Plan {
    /// A single channel: bound right away.
    Bind(Command),
    /// Several channels: the user picks one.
    Choose { channels: Vec<String> },
}

/// Decides what dropping a wire from the Channels output of `source` (whose channels are
/// `channels`) on `row` does. The error is a message for the user, nothing is bound.
pub fn plan_drop(g: &Graph, source: NodeId, channels: &[String], row: &DropRow) -> Result<Plan, String> {
    if row.node == source {
        return Err(projekt_i18n::t!("binding.drop.same_node"));
    }
    let Some(target) = g.node(row.node) else { return Err(projekt_i18n::t!("binding.drop.not_bindable")) };
    if !sources(g, row.node).iter().any(|(id, _)| *id == source) {
        return Err(projekt_i18n::t!("binding.drop.other_level"));
    }
    let base = projekt_graph::split_binding_key(&row.param).0;
    let bindable = registry().get(&target.kind).is_some_and(|k| k.params.iter().any(|p| p.id == base && is_bindable(p)));
    if !bindable {
        return Err(projekt_i18n::t!("binding.drop.not_bindable"));
    }
    match channels {
        [] => Err(projekt_i18n::t!("binding.no_channel")),
        [only] => Ok(Plan::Bind(bind_command(row.node, &row.param, source, only))),
        _ => Ok(Plan::Choose { channels: channels.to_vec() }),
    }
}

/// Text of the current value of a bound parameter.
pub fn text_value(v: &ParamValue) -> String {
    match v {
        ParamValue::Float(x) => crate::theme::format_value(*x),
        ParamValue::Int(x) => format!("{x}"),
        ParamValue::Vec2(x) => crate::theme::format_value(x[0]),
        ParamValue::Vec3(x) => crate::theme::format_value(x[0]),
        ParamValue::Color(x) => crate::theme::format_value(x[0]),
        _ => String::new(),
    }
}

/// Text of the value `v` for the binding key `key`: one component of a colour (`c1.g`) shows
/// only that component.
pub fn value_text(v: &ParamValue, key: &str) -> String {
    match (v, projekt_graph::split_binding_key(key).1) {
        (ParamValue::Color(c), Some(i)) => crate::theme::format_value(c[i]),
        _ => text_value(v),
    }
}

/// Current modulated value of the binding key `key` of `n`, when it is bound.
pub fn bound_text(engine: &Engine, n: NodeId, key: &str) -> Option<String> {
    engine.bound_value(n, projekt_graph::split_binding_key(key).0).map(|v| value_text(v, key))
}

/// Summary of a binding for the graph badge: "param <- Source.channel".
pub fn summary(g: &Graph, param: &str, l: &Binding) -> String {
    let source = g.node(l.source).map_or("?", |n| n.name.as_str());
    format!("{param} <- {source}.{}", l.channel)
}

/// Source of a binding: "Source.channel".
pub fn source_channel(g: &Graph, l: &Binding) -> String {
    format!("{}.{}", g.node(l.source).map_or("?", |n| n.name.as_str()), l.channel)
}

/// "MIDI..." label blinking while a setting waits for a control.
fn waiting_label(ui: &mut egui::Ui) {
    let alpha = crate::midi_learn::blink(ui.input(|i| i.time));
    let color = crate::theme::MODULATION.gamma_multiply(alpha);
    ui.label(RichText::new(projekt_i18n::t!("midi_learn.waiting")).strong().color(color));
    ui.ctx().request_repaint();
}

/// True if "Learn MIDI" can bind the binding key `key` of a parameter of type `kind` to a
/// single MIDI control: a scalar (float, integer) or one colour component (`c1.g`). A whole
/// vector or colour cannot follow a single control: it is learnt component by component.
pub fn is_learnable(kind: ParamKind, key: &str) -> bool {
    match kind {
        ParamKind::Float | ParamKind::Int => true,
        ParamKind::Color => projekt_graph::split_binding_key(key).1.is_some(),
        _ => false,
    }
}

/// Right-click menu of a setting: "Learn MIDI" (disabled, with an explanation, when the setting
/// cannot follow a single control) and, when it reads a MIDI node, "Forget MIDI".
fn learn_menu(ui: &mut egui::Ui, learn: &mut MidiLearn, n: NodeId, p: &ParamDef, is_midi: bool) {
    crate::theme::menu_padding(ui);
    let key = p.id.as_str();
    if !is_learnable(p.type_, key) {
        ui.add_enabled(false, egui::Button::new(projekt_i18n::t!("midi_learn.menu.learn")))
            .on_disabled_hover_text(projekt_i18n::t!("midi_learn.menu.whole_vector"));
    } else if ui.button(projekt_i18n::t!("midi_learn.menu.learn")).clicked() {
        let ctx = ui.ctx().clone();
        learn.arm(Some((n, key.to_string())), move || ctx.request_repaint());
        ui.close();
    }
    if is_midi && ui.button(projekt_i18n::t!("midi_learn.menu.forget")).clicked() {
        ui.ctx().data_mut(|d| d.insert_temp(forget_id(), (n.0, key.to_string())));
        ui.close();
    }
}

fn forget_id() -> egui::Id {
    egui::Id::NULL.with("projekt_midi_forget")
}

/// Setting the user asked to forget MIDI for this frame, if any (to unbind).
pub fn take_forget(ctx: &egui::Context) -> Option<(NodeId, String)> {
    ctx.data_mut(|d| d.remove_temp::<(u64, String)>(forget_id())).map(|(n, k)| (NodeId(n), k))
}

/// Binding row under a parameter's control. Returns any error message.
pub fn line(ui: &mut egui::Ui, h: &mut History, engine: &Engine, n: NodeId, p: &ParamDef, gesture: u64, learn: &mut MidiLearn) -> Option<String> {
    let mut error = None;
    let existing = h.graph().node(n).and_then(|x| x.bindings.get(&p.id)).cloned();
    let waiting = learn.is_waiting_for(n, &p.id);
    if waiting && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        learn.cancel();
    }
    let Some(mut l) = existing else {
        let row = ui.horizontal(|ui| {
            ui.menu_button(projekt_i18n::t!("binding.title"), |ui| {
                crate::theme::menu_padding(ui);
                let sources = sources(h.graph(), n);
                if sources.is_empty() {
                    ui.weak(projekt_i18n::t!("binding.no_channels_node"));
                }
                for (src, name) in sources {
                    ui.menu_button(&name, |ui| {
                        crate::theme::menu_padding(ui);
                        let channels: Vec<String> = engine.channels(src).iter().map(|(c, _)| c.clone()).collect();
                        if channels.is_empty() {
                            ui.weak(projekt_i18n::t!("binding.no_channel"));
                        }
                        for c in channels {
                            if ui.button(&c).clicked() {
                                let cmd = Command::BindParam { node: n, param: p.id.clone(), binding: Binding::new(src, &c) };
                                if let Err(e) = apply(h, cmd, None) {
                                    error = Some(e);
                                }
                                ui.close();
                            }
                        }
                    });
                }
            });
            if waiting {
                waiting_label(ui);
            }
        });
        row.response.context_menu(|ui| learn_menu(ui, learn, n, p, false));
        return error;
    };

    let g = h.graph();
    let source_absent = g.node(l.source).is_none();
    let mut a_change = false;
    let mut unlink = false;
    let is_midi = crate::midi_learn::is_midi_binding(g, &l);
    let frame = egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.horizontal(|ui| {
            crate::theme::icon_modulation(ui, crate::theme::MODULATION);
            ui.label(RichText::new(projekt_i18n::t!("binding.modulated")).strong().color(crate::theme::MODULATION));
            if is_midi {
                let text = crate::midi_learn::indicator(&l).map_or_else(|| "MIDI".to_string(), |t| format!("MIDI {t}"));
                ui.label(RichText::new(text).small().color(crate::theme::MODULATION)).on_hover_text(projekt_i18n::t!("midi_learn.indicator_tooltip"));
            }
            if waiting {
                waiting_label(ui);
            }
            match bound_text(engine, n, &p.id) {
                Some(t) => ui.monospace(t),
                None => ui.weak(projekt_i18n::t!("binding.base_value")),
            };
            if ui.small_button(projekt_i18n::t!("binding.unlink")).clicked() {
                unlink = true;
            }
        });
        // Source node and channel.
        let sources = sources(g, n);
        let name_source = |id: NodeId| g.node(id).map_or_else(|| "?".to_string(), |x| x.name.clone());
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt(("liaison-source", n.0, &p.id))
                .selected_text(name_source(l.source))
                .show_ui(ui, |ui| {
                    for (id, name) in &sources {
                        if ui.selectable_label(*id == l.source, name).clicked() && *id != l.source {
                            l.source = *id;
                            a_change = true;
                        }
                    }
                });
            let channels: Vec<String> = engine.channels(l.source).iter().map(|(c, _)| c.clone()).collect();
            egui::ComboBox::from_id_salt(("liaison-canal", n.0, &p.id)).selected_text(l.channel.clone()).show_ui(ui, |ui| {
                for c in &channels {
                    if ui.selectable_label(*c == l.channel, c).clicked() && *c != l.channel {
                        l.channel = c.clone();
                        a_change = true;
                    }
                }
            });
        });
        ui.horizontal(|ui| {
            ui.label(projekt_i18n::t!("binding.scale"));
            a_change |= ui.add(egui::DragValue::new(&mut l.scale).speed(0.01)).changed();
            ui.label(projekt_i18n::t!("binding.offset"));
            a_change |= ui.add(egui::DragValue::new(&mut l.offset).speed(0.01)).changed();
        });
        ui.horizontal(|ui| {
            let mut bounded = l.range.is_some();
            if ui.checkbox(&mut bounded, projekt_i18n::t!("binding.clamp")).changed() {
                l.range = bounded.then(|| [p.min.unwrap_or(0.0), p.max.unwrap_or(1.0)]);
                a_change = true;
            }
            if let Some(pl) = &mut l.range {
                a_change |= ui.add(egui::DragValue::new(&mut pl[0]).speed(0.01)).changed();
                ui.label(projekt_i18n::t!("binding.clamp_to"));
                a_change |= ui.add(egui::DragValue::new(&mut pl[1]).speed(0.01)).changed();
            }
        });
        if source_absent {
            ui.colored_label(Color32::from_rgb(255, 130, 130), projekt_i18n::t!("binding.source_not_found"));
        }
        if let Some(a) = engine.warning(n) {
            ui.colored_label(Color32::from_rgb(240, 190, 80), a);
        }
    });
    frame.response.context_menu(|ui| learn_menu(ui, learn, n, p, is_midi));
    let cmd = if unlink {
        Some(Command::UnbindParam { node: n, param: p.id.clone() })
    } else if a_change {
        Some(Command::BindParam { node: n, param: p.id.clone(), binding: l })
    } else {
        None
    };
    if let Some(cmd) = cmd {
        // A continuous gesture (DragValue) forms a single history entry.
        let key = format!("binding:{}:{}:{gesture}", n.0, p.id);
        let key = (!unlink).then_some(key.as_str());
        if let Err(e) = apply(h, cmd, key) {
            error = Some(e);
        }
    }
    error
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Pos2, Rect};

    fn add(h: &mut History, kind: &str) -> NodeId {
        h.apply(Command::AddNode { kind: kind.into(), position: [0.0, 0.0], name: None }).unwrap().created.unwrap()
    }

    fn bindable_param(h: &History, n: NodeId) -> String {
        let kind = &h.graph().node(n).unwrap().kind;
        registry().get(kind).unwrap().params.iter().find(|p| is_bindable(p)).unwrap().id.clone()
    }

    fn row(node: NodeId, param: &str) -> DropRow {
        DropRow { node, param: param.into(), rect: Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(10.0, 10.0)) }
    }

    fn names(c: &[&str]) -> Vec<String> {
        c.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn learn_midi_is_offered_on_scalars_and_components_only() {
        assert!(is_learnable(ParamKind::Float, "gain"));
        assert!(is_learnable(ParamKind::Int, "count"));
        assert!(is_learnable(ParamKind::Color, "c1.g"));
        assert!(!is_learnable(ParamKind::Color, "c1"));
        assert!(!is_learnable(ParamKind::Vec2, "center"));
        assert!(!is_learnable(ParamKind::Vec3, "position"));
        assert!(!is_learnable(ParamKind::Bool, "enabled"));
    }

    #[test]
    fn the_row_under_the_pointer_is_found() {
        let a = row(NodeId(1), "x");
        let mut b = row(NodeId(1), "y");
        b.rect = Rect::from_min_max(Pos2::new(0.0, 10.0), Pos2::new(10.0, 20.0));
        let rows = [a.clone(), b.clone()];
        assert_eq!(row_at(&rows, Pos2::new(5.0, 5.0)), Some(&a));
        assert_eq!(row_at(&rows, Pos2::new(5.0, 15.0)), Some(&b));
        assert_eq!(row_at(&rows, Pos2::new(50.0, 5.0)), None);
        assert_eq!(row_at(&[], Pos2::new(5.0, 5.0)), None);
    }

    #[test]
    fn one_channel_is_bound_directly_with_default_settings() {
        let mut h = History::new(Graph::new());
        let (lfo, f) = (add(&mut h, "value.lfo"), add(&mut h, "texture.noise"));
        let param = bindable_param(&h, f);
        let plan = plan_drop(h.graph(), lfo, &names(&["out"]), &row(f, &param)).unwrap();
        assert_eq!(plan, Plan::Bind(Command::BindParam { node: f, param: param.clone(), binding: Binding::new(lfo, "out") }));
        let Plan::Bind(cmd) = plan else { unreachable!() };
        h.apply(cmd).unwrap();
        assert!(is_bound(&h.graph().node(f).unwrap().bindings, &param));
        h.undo().unwrap();
        assert!(!is_bound(&h.graph().node(f).unwrap().bindings, &param));
    }

    #[test]
    fn several_channels_ask_which_one() {
        let mut h = History::new(Graph::new());
        let (lfo, f) = (add(&mut h, "value.lfo"), add(&mut h, "texture.noise"));
        let param = bindable_param(&h, f);
        let plan = plan_drop(h.graph(), lfo, &names(&["a", "b"]), &row(f, &param)).unwrap();
        assert_eq!(plan, Plan::Choose { channels: names(&["a", "b"]) });
    }

    #[test]
    fn a_colour_component_key_is_accepted() {
        let mut h = History::new(Graph::new());
        let (lfo, f) = (add(&mut h, "value.lfo"), add(&mut h, "texture.color"));
        let color = registry().get("texture.color").unwrap().params.iter().find(|p| p.type_ == ParamKind::Color).unwrap().id.clone();
        let key = projekt_graph::color_component_key(&color, 1);
        assert!(plan_drop(h.graph(), lfo, &names(&["out"]), &row(f, &key)).is_ok());
    }

    #[test]
    fn the_source_cannot_be_the_target() {
        let mut h = History::new(Graph::new());
        let lfo = add(&mut h, "value.lfo");
        let param = bindable_param(&h, lfo);
        let e = plan_drop(h.graph(), lfo, &names(&["out"]), &row(lfo, &param)).unwrap_err();
        assert_eq!(e, projekt_i18n::t!("binding.drop.same_node"));
    }

    #[test]
    fn a_parameter_that_cannot_be_bound_is_refused() {
        let mut h = History::new(Graph::new());
        let (lfo, f) = (add(&mut h, "value.lfo"), add(&mut h, "texture.noise"));
        let e = plan_drop(h.graph(), lfo, &names(&["out"]), &row(f, "does_not_exist")).unwrap_err();
        assert_eq!(e, projekt_i18n::t!("binding.drop.not_bindable"));
    }

    #[test]
    fn a_source_at_another_level_is_refused() {
        let mut h = History::new(Graph::new());
        let (lfo, f) = (add(&mut h, "value.lfo"), add(&mut h, "texture.noise"));
        let param = bindable_param(&h, f);
        h.apply(Command::Group { nodes: vec![f], name: None }).unwrap();
        let e = plan_drop(h.graph(), lfo, &names(&["out"]), &row(f, &param)).unwrap_err();
        assert_eq!(e, projekt_i18n::t!("binding.drop.other_level"));
    }

    #[test]
    fn a_source_without_channel_binds_nothing() {
        let mut h = History::new(Graph::new());
        let (lfo, f) = (add(&mut h, "value.lfo"), add(&mut h, "texture.noise"));
        let param = bindable_param(&h, f);
        assert!(plan_drop(h.graph(), lfo, &[], &row(f, &param)).is_err());
    }
}
