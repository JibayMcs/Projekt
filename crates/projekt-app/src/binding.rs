//! Binding of a numeric parameter to a channel, in the parameters panel: the link button at the
//! end of a setting line, its menu (choice of the Channels node and of the channel, scale,
//! offset, range, unbind, MIDI learn) and the bound state shown under the label. Everything goes
//! through `BindParam` / `UnbindParam` applied to the history.

use egui::RichText;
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
    /// A single key and a single channel: bound right away.
    Bind(Command),
    /// Several binding keys (a colour: R, G, B, A or all) or several channels: the user picks
    /// the key first, then the channel. `keys` holds the binding key and its label.
    Choose { keys: Vec<(String, String)>, channels: Vec<String> },
}

/// Binding keys a wire dropped on the row of `p` can bind, with their label: for a colour not
/// bound as a whole, each component (R, G, B, A) then the whole colour ("all"); otherwise the
/// key of the row itself.
pub fn drop_keys(bindings: &std::collections::BTreeMap<String, Binding>, p: &ParamDef, row_key: &str) -> Vec<(String, String)> {
    let whole = row_key == p.id;
    if matches!(p.type_, ParamKind::Color) && whole && !bindings.contains_key(&p.id) {
        let mut keys: Vec<(String, String)> = keys(bindings, p).into_iter().map(|(k, l)| (k, l.unwrap_or_default().to_string())).collect();
        keys.push((p.id.clone(), projekt_i18n::t!("binding.drop.all")));
        keys
    } else {
        vec![(row_key.to_string(), String::new())]
    }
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
    let Some(p) = registry().get(&target.kind).and_then(|k| k.params.iter().find(|p| p.id == base && is_bindable(p))) else {
        return Err(projekt_i18n::t!("binding.drop.not_bindable"));
    };
    let keys = drop_keys(&target.bindings, p, &row.param);
    match (keys.as_slice(), channels) {
        (_, []) => Err(projekt_i18n::t!("binding.no_channel")),
        ([(key, _)], [only]) => Ok(Plan::Bind(bind_command(row.node, key, source, only))),
        _ => Ok(Plan::Choose { keys, channels: channels.to_vec() }),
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

/// MIDI items of a setting (its right-click menu, the end of its link menu): "Learn MIDI"
/// (disabled, with an explanation, when the setting cannot follow a single control) and, when
/// it reads a MIDI node, "Forget MIDI".
fn learn_menu(ui: &mut egui::Ui, learn: &mut MidiLearn, n: NodeId, key: &str, kind: ParamKind, is_midi: bool) {
    crate::theme::menu_padding(ui);
    if !is_learnable(kind, key) {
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

/// Binding keys a setting can carry: the parameter itself, or, for a colour that is not bound as
/// a whole (older projects), one key per component (R, G, B, A) with its letter.
pub fn keys(bindings: &std::collections::BTreeMap<String, Binding>, p: &ParamDef) -> Vec<(String, Option<&'static str>)> {
    if matches!(p.type_, ParamKind::Color) && !bindings.contains_key(&p.id) {
        ["R", "G", "B", "A"]
            .into_iter()
            .enumerate()
            .map(|(i, letter)| (projekt_graph::color_component_key(&p.id, i), Some(letter)))
            .collect()
    } else {
        vec![(p.id.clone(), None)]
    }
}

/// Bound state of a setting, as lines for its label: one per binding ("R <- LFO.value" for a
/// colour component, with its MIDI control when it reads one). Empty when the setting is free.
pub fn status_lines(g: &Graph, n: NodeId, p: &ParamDef) -> Vec<String> {
    let Some(node) = g.node(n) else { return Vec::new() };
    keys(&node.bindings, p)
        .into_iter()
        .filter_map(|(key, letter)| {
            let l = node.bindings.get(&key)?;
            let mut text = format!("<- {}", source_channel(g, l));
            if let Some(letter) = letter {
                text = format!("{letter} {text}");
            }
            if crate::midi_learn::is_midi_binding(g, l) {
                let midi = crate::midi_learn::indicator(l).map_or_else(|| "MIDI".to_string(), |t| format!("MIDI {t}"));
                text = format!("{text}  {midi}");
            }
            Some(text)
        })
        .collect()
}

/// True while "Learn MIDI" waits for a control for one of the keys of `p`.
pub fn waiting(learn: &MidiLearn, bindings: &std::collections::BTreeMap<String, Binding>, n: NodeId, p: &ParamDef) -> bool {
    keys(bindings, p).iter().any(|(key, _)| learn.is_waiting_for(n, key))
}

/// Draws the bound state of a setting under its label (see [`status_lines`]): small text in the
/// modulation colour, shortened with "…" if the panel is narrow (whole on hover), and the
/// blinking "MIDI..." while the setting waits for a control.
pub fn draw_status(ui: &mut egui::Ui, lines: &[String], waiting: bool) {
    for line in lines {
        let label = ui.add(egui::Label::new(RichText::new(line).small().color(crate::theme::MODULATION)).truncate());
        if line.contains("MIDI") {
            label.on_hover_text(format!("{line}\n{}", projekt_i18n::t!("midi_learn.indicator_tooltip")));
        }
    }
    if waiting {
        waiting_label(ui);
    }
}

/// Link action of a setting: the square button at the end of its control line. Unbound, it
/// opens the menu of the Channels nodes and their channels (and "Learn MIDI"); bound, it is lit in
/// the modulation colour and opens the binding settings (source, channel, scale, offset, clamp,
/// unbind). A colour offers its four components. Returns any error message.
pub fn action(ui: &mut egui::Ui, h: &mut History, engine: &Engine, n: NodeId, p: &ParamDef, gesture: u64, learn: &mut MidiLearn) -> Option<String> {
    let node = h.graph().node(n)?;
    let keys = keys(&node.bindings, p);
    let bound: Vec<String> = keys.iter().filter(|(k, _)| node.bindings.contains_key(k)).map(|(k, _)| k.clone()).collect();
    let tooltip = if bound.is_empty() {
        projekt_i18n::t!("binding.action.link")
    } else {
        let g = h.graph();
        let sources: Vec<String> = bound.iter().filter_map(|k| node.bindings.get(k)).map(|l| source_channel(g, l)).collect();
        projekt_i18n::t!("binding.action.bound", source = sources.join(", "))
    };
    let glyph = if bound.is_empty() { egui_phosphor::regular::LINK_SIMPLE } else { egui_phosphor::regular::LINK };
    let response = crate::theme::param_action(ui, glyph, !bound.is_empty(), crate::theme::MODULATION, &tooltip);
    let mut error = None;
    let single = keys.len() == 1;
    egui::Popup::menu(&response).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        crate::theme::menu_padding(ui);
        ui.set_min_width(crate::theme::BINDING_POPUP_WIDTH);
        if single {
            let (key, _) = &keys[0];
            error = key_menu(ui, h, engine, n, p, key, gesture, learn);
        } else {
            for (key, letter) in &keys {
                let label = match h.graph().node(n).and_then(|x| x.bindings.get(key)) {
                    Some(l) => format!("{} <- {}", letter.unwrap_or_default(), source_channel(h.graph(), l)),
                    None => letter.unwrap_or_default().to_string(),
                };
                ui.menu_button(label, |ui| {
                    crate::theme::menu_padding(ui);
                    ui.set_min_width(crate::theme::BINDING_POPUP_WIDTH);
                    if let Some(e) = key_menu(ui, h, engine, n, p, key, gesture, learn) {
                        error = Some(e);
                    }
                });
            }
        }
    });
    if single {
        let is_midi = h.graph().node(n).and_then(|x| x.bindings.get(&p.id)).is_some_and(|l| crate::midi_learn::is_midi_binding(h.graph(), l));
        // Its own popup id: the link menu above shares the response, and a context menu closes
        // the popup of its id on every left click.
        egui::Popup::context_menu(&response).id(response.id.with("learn-midi")).show(|ui| learn_menu(ui, learn, n, &p.id, p.type_, is_midi));
    }
    error
}

/// Menu of one binding key: the sources to bind it, or the settings of its binding; then the
/// MIDI items.
#[allow(clippy::too_many_arguments)]
fn key_menu(ui: &mut egui::Ui, h: &mut History, engine: &Engine, n: NodeId, p: &ParamDef, key: &str, gesture: u64, learn: &mut MidiLearn) -> Option<String> {
    let mut error = None;
    if learn.is_waiting_for(n, key) && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        learn.cancel();
    }
    let existing = h.graph().node(n).and_then(|x| x.bindings.get(key)).cloned();
    let is_midi = existing.as_ref().is_some_and(|l| crate::midi_learn::is_midi_binding(h.graph(), l));
    match existing {
        None => {
            // A node never drives its own setting (see `plan_drop`).
            let sources: Vec<(NodeId, String)> = sources(h.graph(), n).into_iter().filter(|(id, _)| *id != n).collect();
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
                            if let Err(e) = apply(h, bind_command(n, key, src, &c), None) {
                                error = Some(e);
                            }
                            ui.close();
                        }
                    }
                });
            }
        }
        Some(l) => error = editor(ui, h, engine, n, p, key, l, gesture),
    }
    ui.separator();
    learn_menu(ui, learn, n, key, p.type_, is_midi);
    error
}

/// Settings of the binding `l` of `key`: its current value, source node and channel, scale and
/// offset, clamp, and the unbind button.
#[allow(clippy::too_many_arguments)]
fn editor(ui: &mut egui::Ui, h: &mut History, engine: &Engine, n: NodeId, p: &ParamDef, key: &str, mut l: Binding, gesture: u64) -> Option<String> {
    let g = h.graph();
    let source_absent = g.node(l.source).is_none();
    let mut a_change = false;
    let mut unlink = false;
    crate::theme::menu_indented(ui, |ui| {
        crate::theme::icon_modulation(ui, crate::theme::MODULATION);
        ui.label(RichText::new(projekt_i18n::t!("binding.modulated")).strong().color(crate::theme::MODULATION));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(crate::theme::ITEM_PADDING_X);
            match bound_text(engine, n, key) {
                Some(t) => ui.monospace(t),
                None => ui.weak(projekt_i18n::t!("binding.base_value")),
            }
        });
    });
    let sources = sources(g, n);
    let name_source = g.node(l.source).map_or_else(|| "?".to_string(), |x| x.name.clone());
    ui.menu_button(projekt_i18n::t!("binding.source", name = name_source), |ui| {
        crate::theme::menu_padding(ui);
        for (id, name) in &sources {
            if ui.selectable_label(*id == l.source, name).clicked() && *id != l.source {
                l.source = *id;
                a_change = true;
            }
        }
    });
    let channels: Vec<String> = engine.channels(l.source).iter().map(|(c, _)| c.clone()).collect();
    ui.menu_button(projekt_i18n::t!("binding.channel", channel = l.channel.clone()), |ui| {
        crate::theme::menu_padding(ui);
        if channels.is_empty() {
            ui.weak(projekt_i18n::t!("binding.no_channel"));
        }
        for c in &channels {
            if ui.selectable_label(*c == l.channel, c).clicked() && *c != l.channel {
                l.channel = c.clone();
                a_change = true;
            }
        }
    });
    // The fields of the popup are drawn with the panel's look (the menu style hides their frame);
    // the menu entries around keep the menu look.
    ui.scope(|ui| {
        ui.style_mut().visuals = ui.ctx().global_style().visuals.clone();
        crate::theme::menu_indented(ui, |ui| {
            egui::Grid::new(("binding-grid", n.0, key)).num_columns(2).spacing([crate::theme::SPACE_M, crate::theme::SPACE_S]).show(ui, |ui| {
                ui.label(projekt_i18n::t!("binding.scale"));
                a_change |= ui.add_sized([crate::theme::PARAM_VALUE_WIDTH, crate::theme::CONTROL_HEIGHT], egui::DragValue::new(&mut l.scale).speed(0.01)).changed();
                ui.end_row();
                ui.label(projekt_i18n::t!("binding.offset"));
                a_change |= ui.add_sized([crate::theme::PARAM_VALUE_WIDTH, crate::theme::CONTROL_HEIGHT], egui::DragValue::new(&mut l.offset).speed(0.01)).changed();
                ui.end_row();
            });
        });
        crate::theme::menu_indented(ui, |ui| {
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
    });
    if source_absent {
        crate::theme::menu_note(ui, &projekt_i18n::t!("binding.source_not_found"));
    }
    if let Some(a) = engine.warning(n) {
        crate::theme::menu_indented(ui, |ui| ui.add(egui::Label::new(RichText::new(a).color(crate::theme::WARNING)).wrap()));
    }
    ui.separator();
    let unbind = format!("{} {}", egui_phosphor::regular::LINK_BREAK, projekt_i18n::t!("binding.unlink"));
    if ui.button(unbind).clicked() {
        unlink = true;
        ui.close();
    }
    let cmd = if unlink {
        Some(Command::UnbindParam { node: n, param: key.to_string() })
    } else if a_change {
        Some(Command::BindParam { node: n, param: key.to_string(), binding: l })
    } else {
        None
    };
    let cmd = cmd?;
    // A continuous gesture (DragValue) forms a single history entry.
    let gesture_key = format!("binding:{}:{key}:{gesture}", n.0);
    apply(h, cmd, (!unlink).then_some(gesture_key.as_str())).err()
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
        assert_eq!(plan, Plan::Choose { keys: vec![(param, String::new())], channels: names(&["a", "b"]) });
    }

    #[test]
    fn a_colour_component_key_is_accepted() {
        let mut h = History::new(Graph::new());
        let (lfo, f) = (add(&mut h, "value.lfo"), add(&mut h, "texture.color"));
        let color = registry().get("texture.color").unwrap().params.iter().find(|p| p.type_ == ParamKind::Color).unwrap().id.clone();
        let key = projekt_graph::color_component_key(&color, 1);
        let plan = plan_drop(h.graph(), lfo, &names(&["out"]), &row(f, &key)).unwrap();
        assert_eq!(plan, Plan::Bind(bind_command(f, &key, lfo, "out")));
    }

    #[test]
    fn a_wire_dropped_on_a_colour_asks_for_the_component() {
        let mut h = History::new(Graph::new());
        let (lfo, f) = (add(&mut h, "value.lfo"), add(&mut h, "texture.color"));
        let color = registry().get("texture.color").unwrap().params.iter().find(|p| p.type_ == ParamKind::Color).unwrap().id.clone();
        let plan = plan_drop(h.graph(), lfo, &names(&["out"]), &row(f, &color)).unwrap();
        let Plan::Choose { keys, channels } = plan else { panic!("a colour asks for its component") };
        let labels: Vec<&str> = keys.iter().map(|(_, l)| l.as_str()).collect();
        assert_eq!(labels, ["R", "G", "B", "A", projekt_i18n::t!("binding.drop.all").as_str()]);
        let expected: Vec<String> = (0..4).map(|i| projekt_graph::color_component_key(&color, i)).chain([color.clone()]).collect();
        assert_eq!(keys.iter().map(|(k, _)| k.clone()).collect::<Vec<_>>(), expected);
        assert_eq!(channels, names(&["out"]));
        // A colour already bound as a whole is bound again as a whole, without asking.
        h.apply(bind_command(f, &color, lfo, "out")).unwrap();
        let plan = plan_drop(h.graph(), lfo, &names(&["out"]), &row(f, &color)).unwrap();
        assert_eq!(plan, Plan::Bind(bind_command(f, &color, lfo, "out")));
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
