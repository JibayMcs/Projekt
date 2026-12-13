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
        // How to add a node (drag or double click) is said in the tooltip of the field and of
        // every row: no help line squeezed under the field.
        let field = ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .margin(theme::FIELD_MARGIN)
                .hint_text(t!("catalog.search.hint"))
                .desired_width(f32::INFINITY),
        );
        field.clone().on_hover_text(format!("{}\n{}", t!("catalog.search.tooltip"), t!("catalog.drag_hint")));
        if self.focus_search {
            self.focus_search = false;
            field.request_focus();
        }
        ui.add_space(theme::SPACE_XS);
        let search = !self.search.trim().is_empty();
        let groups = groups(&self.search, registry().list(), in_component);
        theme::scroll_list(ui, "catalog", |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if groups.is_empty() {
                ui.add_space(theme::SPACE_M);
                ui.add(egui::Label::new(RichText::new(t!("catalog.no_match")).color(theme::TEXT_SOFT)).wrap());
            }
            for (i, (category, defs)) in groups.iter().enumerate() {
                if i > 0 {
                    ui.add_space(theme::SPACE_XS);
                }
                let color = theme::color_category(category);
                let open = search || !self.collapsed.contains(category);
                let rep = header(ui, category, defs.len(), color, open);
                if rep
                    .on_hover_text(if open { t!("catalog.category.collapse") } else { t!("catalog.category.expand") })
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
            }
            ui.add_space(theme::SPACE_M);
        });
        request
    }
}

/// Left edge of the text of a library row and of a category name: after the stripe or the dot
/// and the arrow column.
fn text_x(rect: egui::Rect) -> f32 {
    rect.left() + theme::SPACE_2XL + theme::SPACE_XS
}

/// Category header: colour stripe, arrow, name, count (right-aligned, in the counter style).
fn header(ui: &mut egui::Ui, category: &str, count: usize, color: Color32, open: bool) -> egui::Response {
    let (response, rect) = theme::list_row(ui, false, Sense::click());
    let p = ui.painter();
    {
        let stripe = egui::Rect::from_center_size(
            egui::pos2(rect.left() + theme::SPACE_XS, rect.center().y),
            vec2(theme::LIST_STRIPE, theme::TEXT_BODY),
        );
        p.rect_filled(stripe, theme::RADIUS_SMALL / 2, color);
        theme::paint_arrow(p, egui::pos2(rect.left() + theme::SPACE_XL, rect.center().y), if open { 1.0 } else { 0.0 }, theme::TEXT_SOFT);
        p.text(
            egui::pos2(text_x(rect), rect.center().y),
            egui::Align2::LEFT_CENTER,
            category,
            egui::FontId::proportional(theme::TEXT_BODY),
            theme::TEXT,
        );
        p.text(
            rect.right_center() - vec2(theme::SPACE_M, 0.0),
            egui::Align2::RIGHT_CENTER,
            count.to_string(),
            egui::FontId::monospace(theme::TEXT_MONO),
            theme::TEXT_SOFT,
        );
    }
    response
}

/// One library row: draggable, tooltip with the description and the ports.
fn line(ui: &mut egui::Ui, def: &NodeKindDef, color: Color32) -> Option<Request> {
    let (rep, rect) = theme::list_row(ui, false, Sense::click_and_drag());
    ui.painter().circle_filled(egui::pos2(rect.left() + theme::SPACE_XL, rect.center().y), theme::LIST_DOT / 2.0, color);
    // A shortened label is whole in the tooltip (first line).
    theme::list_text(ui, rect, text_x(rect), &def.label, theme::TEXT);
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
            ui.set_max_width(theme::SPACE_2XL * 12.0);
            ui.label(RichText::new(&def.label).strong());
            ui.label(RichText::new(&def.id).monospace().color(theme::TEXT_SOFT));
            ui.add_space(theme::SPACE_2XS);
            ui.label(description(def));
            let ports = |v: &[projekt_graph::PortDef]| {
                v.iter().map(|p| format!("{} ({})", p.name, theme::name_type(p.type_))).collect::<Vec<_>>().join(", ")
            };
            if !def.inputs.is_empty() {
                ui.label(RichText::new(t!("catalog.tooltip.inputs", ports = ports(&def.inputs))).small().color(theme::TEXT_SOFT));
            }
            if !def.outputs.is_empty() {
                ui.label(RichText::new(t!("catalog.tooltip.outputs", ports = ports(&def.outputs))).small().color(theme::TEXT_SOFT));
            }
            ui.add_space(theme::SPACE_2XS);
            ui.label(RichText::new(t!("catalog.drag_hint")).small().color(theme::TEXT_SOFT));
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
        .fixed_pos(pos + vec2(theme::SPACE_XL, theme::SPACE_M))
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(color)
                .corner_radius(egui::CornerRadius::same(theme::RADIUS))
                .inner_margin(theme::margin_xy(theme::SPACE_M, theme::SPACE_XS))
                .shadow(theme::POPUP_SHADOW)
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
