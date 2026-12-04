//! "Library" panel: all node types, sorted by category (same colors as the editor
//! headers), with search, description on hover and drag to the editor
//! (or double-click to add at the center of the view).

use std::collections::BTreeSet;

use egui::{Color32, RichText, Sense, vec2};
use projekt_graph::{NodeKindDef, component, registry};

use projekt_i18n::t;

use crate::theme;

/// Payload carried by a drag from the library: the node type identifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DragNode(pub String);

/// What the user asked for in the panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// Double-click: add this type at the center of the editor.
    Add(String),
}

/// Panel state: search and collapsed categories.
#[derive(Default)]
pub struct Catalog {
    pub search: String,
    collapsed: BTreeSet<&'static str>,
    /// Request to focus the search field (Ctrl+B).
    pub focus_search: bool,
}

/// Readable description of a node type: hand-written text for known nodes, otherwise
/// derived from its ports.
pub fn description(def: &NodeKindDef) -> String {
    let key = format!("node.{}.description", def.id);
    let known = if projekt_i18n::has(&key) { projekt_i18n::translate(&key, &[]) } else { String::new() };
    if !known.is_empty() {
        return known;
    }
    let ports = |v: &[projekt_graph::PortDef]| {
        v.iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    match (def.inputs.is_empty(), def.outputs.is_empty()) {
        (true, false) => t!("catalog.description.source", outputs = ports(&def.outputs)),
        (false, true) => t!("catalog.description.sink", inputs = ports(&def.inputs)),
        (false, false) => t!(
            "catalog.description.through",
            inputs = ports(&def.inputs),
            outputs = ports(&def.outputs)
        ),
        (true, true) => def.label.clone(),
    }
}

/// Offered types, grouped by display category (order of `theme::categories()`), filtered by
/// the search (label, identifier, category and description). An empty category is omitted.
pub fn groups<'a>(
    search: &str,
    defs: impl Iterator<Item = &'a NodeKindDef>,
    in_component: bool,
) -> Vec<(&'static str, Vec<&'a NodeKindDef>)> {
    let defs: Vec<&NodeKindDef> = defs
        .filter(|k| in_component || !component::is_port_kind(&k.id))
        .collect();
    let q = search.trim();
    let found: Vec<&NodeKindDef> = if q.is_empty() {
        defs
    } else {
        let mut v = crate::search::search(q, defs.iter().copied());
        // The description counts too (a word of the description finds the node).
        let folded = q.to_lowercase();
        for d in &defs {
            if !v.iter().any(|x| x.id == d.id) && description(d).to_lowercase().contains(&folded) {
                v.push(d);
            }
        }
        v
    };
    let mut groups: Vec<(&'static str, Vec<&NodeKindDef>)> = Vec::new();
    for category in theme::categories() {
        let mut v: Vec<&NodeKindDef> = found
            .iter()
            .copied()
            .filter(|k| theme::category(&k.id, &k.category) == category)
            .collect();
        if q.is_empty() {
            v.sort_by_key(|k| k.label.to_lowercase());
        }
        if !v.is_empty() {
            groups.push((category, v));
        }
    }
    groups
}

impl Catalog {
    /// Shows the panel. `in_component`: also offer the component inputs and outputs.
    pub fn show(&mut self, ui: &mut egui::Ui, in_component: bool) -> Option<Request> {
        let mut request = None;
        let field = ui.add(
            egui::TextEdit::singleline(&mut self.search).margin(crate::theme::FIELD_MARGIN)
                .hint_text(t!("catalog.search.hint"))
                .desired_width(f32::INFINITY),
        );
        field.clone().on_hover_text(t!("catalog.search.tooltip"));
        if self.focus_search {
            self.focus_search = false;
            field.request_focus();
        }
        ui.add_space(2.0);
        ui.label(
            RichText::new(t!("catalog.drag_hint"))
                .small()
                .color(theme::TEXT_SOFT),
        );
        ui.add_space(4.0);
        let search = !self.search.trim().is_empty();
        let groups = groups(&self.search, registry().list(), in_component);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if groups.is_empty() {
                    ui.add_space(8.0);
                    ui.weak(t!("catalog.no_match"));
                }
                for (category, defs) in &groups {
                    let color = theme::color_category(category);
                    let open = search || !self.collapsed.contains(category);
                    // Category header: dot in the header color, name, count.
                    let (rect, rep) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
                    if rep.hovered() {
                        ui.painter()
                            .rect_filled(rect, 4.0, Color32::from_white_alpha(10));
                    }
                    let p = ui.painter();
                    p.rect_filled(
                        egui::Rect::from_min_size(
                            rect.left_center() + vec2(2.0, -7.0),
                            vec2(5.0, 14.0),
                        ),
                        2.0,
                        color,
                    );
                    // Drawn collapse arrow (no dependency on a symbol font).
                    let c = rect.left_center() + vec2(18.0, 0.0);
                    let arrow = if open {
                        vec![
                            c + vec2(-4.0, -2.5),
                            c + vec2(4.0, -2.5),
                            c + vec2(0.0, 3.0),
                        ]
                    } else {
                        vec![
                            c + vec2(-2.5, -4.0),
                            c + vec2(-2.5, 4.0),
                            c + vec2(3.0, 0.0),
                        ]
                    };
                    p.add(egui::Shape::convex_polygon(
                        arrow,
                        theme::TEXT_SOFT,
                        egui::Stroke::NONE,
                    ));
                    p.text(
                        rect.left_center() + vec2(30.0, 0.0),
                        egui::Align2::LEFT_CENTER,
                        category,
                        egui::FontId::proportional(13.5),
                        theme::TEXT,
                    );
                    p.text(
                        rect.right_center() - vec2(6.0, 0.0),
                        egui::Align2::RIGHT_CENTER,
                        defs.len().to_string(),
                        egui::FontId::proportional(12.0),
                        theme::TEXT_SOFT,
                    );
                    if rep
                        .on_hover_text(if open {
                            t!("catalog.category.collapse")
                        } else {
                            t!("catalog.category.expand")
                        })
                        .clicked()
                        && !search
                        && !self.collapsed.remove(category)
                    {
                        self.collapsed.insert(category);
                    }
                    if !open {
                        continue;
                    }
                    for def in defs {
                        if let Some(d) = line(ui, def, color) {
                            request = Some(d);
                        }
                    }
                    ui.add_space(4.0);
                }
            });
        request
    }
}

/// One library row: draggable, tooltip with the description and the ports.
fn line(ui: &mut egui::Ui, def: &NodeKindDef, color: Color32) -> Option<Request> {
    let (rect, rep) =
        ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click_and_drag());
    let p = ui.painter();
    if rep.hovered() || rep.dragged() {
        p.rect_filled(rect, 4.0, color.gamma_multiply(0.22));
    }
    p.circle_filled(rect.left_center() + vec2(14.0, 0.0), 3.5, color);
    p.text(
        rect.left_center() + vec2(26.0, 0.0),
        egui::Align2::LEFT_CENTER,
        &def.label,
        egui::FontId::proportional(13.5),
        theme::TEXT,
    );
    let mut request = None;
    if rep.drag_started() {
        egui::DragAndDrop::set_payload(ui.ctx(), DragNode(def.id.clone()));
    }
    if rep.double_clicked() {
        request = Some(Request::Add(def.id.clone()));
    }
    if rep.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        ghost(ui.ctx(), &def.label, color);
    } else {
        rep.on_hover_ui(|ui| {
            ui.set_max_width(300.0);
            ui.label(RichText::new(&def.label).strong());
            ui.label(
                RichText::new(&def.id)
                    .small()
                    .monospace()
                    .color(theme::TEXT_SOFT),
            );
            ui.add_space(2.0);
            ui.label(description(def));
            let ports = |v: &[projekt_graph::PortDef]| {
                v.iter()
                    .map(|p| format!("{} ({})", p.name, theme::name_type(p.type_)))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            if !def.inputs.is_empty() {
                ui.label(
                    RichText::new(t!("catalog.tooltip.inputs", ports = ports(&def.inputs)))
                        .small()
                        .color(theme::TEXT_SOFT),
                );
            }
            if !def.outputs.is_empty() {
                ui.label(
                    RichText::new(t!("catalog.tooltip.outputs", ports = ports(&def.outputs)))
                        .small()
                        .color(theme::TEXT_SOFT),
                );
            }
        });
    }
    request
}

/// Label following the pointer during a drag (preview of what will be created).
fn ghost(ctx: &egui::Context, label: &str, color: Color32) {
    let Some(pos) = ctx.pointer_latest_pos() else {
        return;
    };
    egui::Area::new(egui::Id::unique("projekt-node-ghost"))
        .order(egui::Order::Tooltip)
        .fixed_pos(pos + vec2(14.0, 10.0))
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(color)
                .corner_radius(egui::CornerRadius::same(5))
                .inner_margin(egui::Margin::symmetric(10, 5))
                .shadow(egui::Shadow {
                    offset: [0, 3],
                    blur: 10,
                    spread: 0,
                    color: Color32::from_black_alpha(130),
                })
                .show(ui, |ui| {
                    ui.label(RichText::new(label).color(theme::TEXT_HEADER));
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_type_has_a_description_and_a_colored_category() {
        for def in registry().list() {
            assert!(!description(def).is_empty(), "{}", def.id);
            let c = theme::category(&def.id, &def.category);
            assert!(theme::categories().contains(&c), "{} : {c}", def.id);
        }
    }

    #[test]
    fn groups_follow_the_category_order_and_omit_empty_ones() {
        let g = groups("", registry().list(), false);
        let names: Vec<&str> = g.iter().map(|(c, _)| *c).collect();
        let mut expected: Vec<&str> = theme::categories().to_vec();
        expected.retain(|c| names.contains(c));
        assert_eq!(names, expected);
        assert!(names.contains(&"3D") && names.contains(&"Audio") && names.contains(&"Texture"));
        // Without an open component, the component ports are not offered.
        let all: Vec<&str> = g
            .iter()
            .flat_map(|(_, v)| v.iter().map(|k| k.id.as_str()))
            .collect();
        assert!(all.iter().all(|k| !component::is_port_kind(k)));
        assert!(all.contains(&"geometry.cube") && all.contains(&"audio.player"));
    }

    #[test]
    fn search_finds_by_name_and_by_description() {
        let by_name: Vec<&str> = groups("flou", registry().list(), false)
            .iter()
            .flat_map(|(_, v)| v.iter().map(|k| k.id.as_str()))
            .collect();
        assert!(by_name.contains(&"texture.blur"));
        let by_desc: Vec<&str> = groups("glTF", registry().list(), false)
            .iter()
            .flat_map(|(_, v)| v.iter().map(|k| k.id.as_str()))
            .collect();
        assert!(by_desc.contains(&"geometry.import_gltf"));
        assert!(groups("zzzzqqq", registry().list(), false).is_empty());
    }

    /// The import, point cloud and CRT nodes: offered in the add menu under their category, and
    /// found by the node search (Tab) through their keywords.
    #[test]
    fn point_cloud_splat_and_crt_nodes_are_offered_and_found_by_keyword() {
        let cases = [
            ("geometry.import_point_cloud", "3D", "photogrammétrie"),
            ("geometry.import_obj", "3D", "meshroom"),
            ("geometry.import_splats", "3D", "3dgs"),
            ("geometry.points_decimate", "3D", "alléger"),
            ("geometry.points_crop", "3D", "recadrer"),
            ("geometry.points_noise", "3D", "turbulence"),
            ("geometry.points_scatter", "3D", "explosion"),
            ("geometry.points_color", "3D", "teinte"),
            ("geometry.mesh_to_points", "3D", "échantillonner"),
            ("geometry.points_sweep", "3D", "balayage"),
            ("texture.crt", "Texture", "scanline"),
        ];
        let menu = groups("", registry().list(), false);
        for (id, category, keyword) in cases {
            assert!(menu.iter().any(|(c, v)| *c == category && v.iter().any(|k| k.id == id)), "{id} not in {category}");
            let found = crate::search::search(keyword, registry().list());
            assert!(found.iter().any(|k| k.id == id), "{id} not found by {keyword}");
        }
    }
}
