//! Binding of a numeric parameter to a channel, in the parameters panel: "Lier"
//! button, choice of the Channels node and of the channel, scale, offset, range, unbind. Everything goes
//! through `BindParam` / `UnbindParam` applied to the history.

use egui::{Color32, RichText};
use projekt_engine::Engine;
use projekt_graph::{Command, Graph, History, Binding, NodeId, ParamDef, ParamKind, ParamValue, PortType, registry};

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

/// Binding row under a parameter's control. Returns any error message.
pub fn line(ui: &mut egui::Ui, h: &mut History, engine: &Engine, n: NodeId, p: &ParamDef, gesture: u64) -> Option<String> {
    let mut error = None;
    let existing = h.graph().node(n).and_then(|x| x.bindings.get(&p.id)).cloned();
    let Some(mut l) = existing else {
        ui.horizontal(|ui| {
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
        });
        return error;
    };

    let g = h.graph();
    let source_absent = g.node(l.source).is_none();
    let mut a_change = false;
    let mut unlink = false;
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.horizontal(|ui| {
            crate::theme::icon_modulation(ui, crate::theme::MODULATION);
            ui.label(RichText::new(projekt_i18n::t!("binding.modulated")).strong().color(crate::theme::MODULATION));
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
