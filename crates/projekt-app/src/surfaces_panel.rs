//! Surfaces of `texture.surfaces` in the parameters panel: the list (search, order, name, shown,
//! locked, add, copy, remove), the settings of the chosen surface (input, source region, opacity,
//! feather, blend, grid, points in output pixels) and the starting layout (a grid of quads).
//!
//! The chosen surface is the one of the mapping mode (see [`Mapping::chosen_surface`]). Every
//! change goes through the history, a whole gesture being one undo step. The panel is not shown in
//! the performance view (F10), whose lock therefore covers it.

use std::collections::BTreeSet;

use egui::{Align2, Color32, FontId, Key, Pos2, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};
use egui_phosphor::regular as icons;
use projekt_engine::Engine;
use projekt_graph::surfaces::{self as list, Blend, GRID_POINTS, MAX_FEATHER, MAX_SURFACES, POINT_MAX, POINT_MIN, Region, SOURCES, Shape, Surface};
use projekt_graph::{History, NodeId, registry};
use projekt_i18n::t;

use crate::mapping::Mapping;
use crate::mapping::surfaces::{Action, edit, edit_surface, free_name, read};
use crate::previews::Previews;
use crate::theme;

/// Rows of the list shown before it scrolls: a part of the window, within these limits, so that
/// the settings of the chosen surface stay near.
const LIST_PART: f32 = 0.3;
const LIST_ROWS: (f32, f32) = (5.0, 12.0);
/// Rows of the point table shown before it scrolls.
const POINT_ROWS: f32 = 8.0;
/// Tallest thumbnail of the source region.
const THUMB_HEIGHT: f32 = 200.0;
/// Margin around the thumbnail, so that the handles on the edges of the image stay whole.
const THUMB_INSET: f32 = theme::SPACE_L;
/// Radius of a handle of the source region.
const HANDLE: f32 = theme::SPACE_M;
/// Smallest side of a source rectangle (part of the image).
const MIN_REGION: f32 = 0.01;
/// Margin of the starting layout around the output (part of the output).
const LAYOUT_MARGIN: f32 = 0.05;

const SHAPES: [Shape; 5] = [Shape::Quad, Shape::Triangle, Shape::Ellipse, Shape::Polygon, Shape::Grid];
const BLENDS: [Blend; 9] = [Blend::Normal, Blend::Add, Blend::Subtract, Blend::Multiply, Blend::Screen, Blend::Overlay, Blend::Difference, Blend::Lighten, Blend::Darken];

/// What the panel reads from the application.
pub struct Env<'a> {
    pub history: &'a mut History,
    pub mapping: &'a mut Mapping,
    pub engine: &'a Engine,
    pub previews: &'a Previews,
    /// Pixels of the output the points are given in.
    pub size: (u32, u32),
    /// Counter of the gestures of the application (the same while a button is held).
    pub gesture: u64,
}

/// Starting layout: a grid of quads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    pub cols: usize,
    pub rows: usize,
    /// Space between two quads, as a part of a cell.
    pub gap: f32,
    /// Each quad shows its own part of the source, instead of all of it.
    pub split: bool,
}

impl Default for Layout {
    fn default() -> Self {
        Self { cols: 5, rows: 3, gap: 0.2, split: true }
    }
}

impl Layout {
    fn count(&self) -> usize {
        self.cols * self.rows
    }
}

/// Name being typed.
struct Rename {
    node: NodeId,
    id: u32,
    text: String,
    /// Pass in which its field was last drawn.
    seen: u64,
}

/// What of the source region is dragged.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RegionGrip {
    Corner(usize),
    Body,
}

struct RegionDrag {
    node: NodeId,
    id: u32,
    grip: RegionGrip,
    base: Region,
    start: Pos2,
    key: String,
}

/// One field of a surface changed in the settings, applied to the surface as it is when written.
#[derive(Clone, Copy)]
enum Change {
    Source(u32),
    Opacity(f32),
    Feather(f32),
    Blend(Blend),
    /// Columns and rows of the points of a grid.
    Grid(usize, usize),
    Smooth(bool),
    /// Index of a point, axis and coordinate.
    Point(usize, usize, f32),
}

impl Change {
    /// Name of the field, for the undo step of a gesture.
    fn field(self) -> &'static str {
        match self {
            Self::Source(_) => "source",
            Self::Opacity(_) => "opacity",
            Self::Feather(_) => "feather",
            Self::Blend(_) => "blend",
            Self::Grid(..) => "grid",
            Self::Smooth(_) => "smooth",
            Self::Point(..) => "points",
        }
    }

    fn apply(self, s: &mut Surface) {
        match self {
            Self::Source(v) => s.source = v,
            Self::Opacity(v) => s.opacity = v,
            Self::Feather(v) => s.feather = v,
            Self::Blend(v) => s.blend = v,
            Self::Grid(cols, rows) if !s.locked => resize_grid(s, cols, rows),
            Self::Smooth(v) => s.smooth = v,
            Self::Point(i, axis, v) if !s.locked => {
                if let Some(p) = s.points.get_mut(i) {
                    p[axis] = v;
                }
            }
            Self::Grid(..) | Self::Point(..) => {}
        }
    }
}

/// State of the panel.
#[derive(Default)]
pub struct SurfacesPanel {
    search: String,
    layout: Layout,
    rename: Option<Rename>,
    region_drag: Option<RegionDrag>,
    /// Surface chosen at the previous frame: the list scrolls to a new one.
    followed: Option<(NodeId, Option<u32>)>,
}

/// Surface of the list dragged to another place.
#[derive(Clone, Copy)]
struct DragSurface(NodeId, u32);

impl SurfacesPanel {
    /// The panel of `node`. Returns the errors to report.
    pub fn show(&mut self, ui: &mut Ui, env: &mut Env<'_>, node: NodeId) -> Vec<String> {
        let mut errors = Vec::new();
        let surfaces = match read(env.history.graph(), node) {
            Ok(s) => s,
            Err(e) => {
                ui.add(egui::Label::new(RichText::new(e).color(theme::ERROR_TEXT)).wrap());
                return errors;
            }
        };
        let chosen = env.mapping.chosen_surface(node, &surfaces);
        let moved = self.followed != Some((node, chosen));
        self.followed = Some((node, chosen));
        ui.push_id(("surfaces", node.0), |ui| {
            let title = t!("surfaces_panel.title", count = surfaces.len());
            theme::section(ui, ui.make_persistent_id("list"), &title, true, |ui| {
                self.list(ui, env, node, &surfaces, chosen, moved, &mut errors);
            });
            if let Some(i) = chosen.and_then(|id| list::find_surface(&surfaces, id)) {
                theme::section(ui, ui.make_persistent_id("settings"), &t!("surfaces_panel.settings"), true, |ui| {
                    ui.push_id(surfaces[i].id, |ui| self.settings(ui, env, node, &surfaces[i], &mut errors));
                });
            }
            theme::section(ui, ui.make_persistent_id(("layout", node.0)), &t!("surfaces_panel.layout.title"), surfaces.is_empty(), |ui| {
                self.layout_form(ui, env, node, &surfaces, &mut errors);
            });
        });
        errors
    }

    /// Ends the typing of a name whose field left the screen. Called every frame.
    pub fn settle(&mut self, h: &mut History, pass: u64) -> Option<String> {
        if self.rename.as_ref().is_some_and(|r| r.seen < pass) { self.commit(h) } else { None }
    }

    /// Writes the name being typed, if it changed.
    pub fn commit(&mut self, h: &mut History) -> Option<String> {
        let r = self.rename.take()?;
        edit(h, r.node, None, |surfaces| {
            let Some(i) = list::find_surface(surfaces, r.id) else { return false };
            let name = r.text.trim();
            if surfaces[i].name == name {
                return false;
            }
            // Two surfaces of the same name would follow the same channel.
            surfaces[i].name.clear();
            surfaces[i].name = free_name(surfaces, name);
            true
        })
        .err()
    }

    #[allow(clippy::too_many_arguments)]
    fn list(&mut self, ui: &mut Ui, env: &mut Env<'_>, node: NodeId, surfaces: &[Surface], chosen: Option<u32>, moved: bool, errors: &mut Vec<String>) {
        let index = chosen.and_then(|id| list::find_surface(surfaces, id));
        let mut action = None;
        ui.horizontal_wrapped(|ui| {
            let add = ui
                .add_enabled(surfaces.len() < MAX_SURFACES, egui::Button::new(format!("{} {}", icons::PLUS, t!("surfaces_panel.add"))))
                .on_hover_text(t!("mapping.surfaces.add_tooltip"));
            egui::Popup::menu(&add).show(|ui| {
                for shape in SHAPES {
                    if ui.button(format!("{} {}", shape_icon(shape), shape_name(shape))).clicked() {
                        action = Some(Action::Add(shape, None));
                    }
                }
            });
            let copy = egui::Button::new(format!("{} {}", icons::COPY, t!("mapping.surfaces.duplicate")));
            if ui.add_enabled(index.is_some() && surfaces.len() < MAX_SURFACES, copy).clicked() {
                action = Some(Action::Duplicate);
            }
            let locked = index.is_some_and(|i| surfaces[i].locked);
            let remove = egui::Button::new(format!("{} {}", icons::TRASH, t!("surfaces_panel.remove")));
            if ui.add_enabled(index.is_some() && !locked, remove).on_disabled_hover_text(t!("mapping.surfaces.locked_tooltip")).clicked() {
                action = Some(Action::Remove);
            }
        });
        if let Some(a) = action {
            // The rows are not drawn on this pass: the name being typed goes first (a copy has it).
            errors.extend(self.commit(env.history));
            errors.extend(env.mapping.run_on_surface(env.history, node, surfaces, a).err());
            return;
        }
        if surfaces.is_empty() {
            ui.add(egui::Label::new(RichText::new(t!("mapping.surfaces.empty")).color(theme::TEXT_SOFT)).wrap());
            return;
        }
        ui.add(egui::TextEdit::singleline(&mut self.search).hint_text(t!("surfaces_panel.search")).margin(theme::FIELD_MARGIN).desired_width(f32::INFINITY));
        // From the top of the stack to the bottom, like layers.
        let shown: Vec<usize> = (0..surfaces.len()).rev().filter(|&i| matches(&self.search, i, &surfaces[i])).collect();
        if shown.is_empty() {
            ui.add(egui::Label::new(RichText::new(t!("surfaces_panel.no_match")).color(theme::TEXT_SOFT)).wrap());
            return;
        }
        let row = theme::LIST_ROW + ui.spacing().item_spacing.y;
        let mut dropped = None;
        let height = (ui.ctx().content_rect().height() * LIST_PART).clamp(row * LIST_ROWS.0, row * LIST_ROWS.1);
        egui::ScrollArea::vertical().id_salt("surface-rows").max_height(height).auto_shrink([false, true]).show(ui, |ui| {
            // A drag held past the edge of the list scrolls it.
            if egui::DragAndDrop::has_payload_of_type::<DragSurface>(ui.ctx())
                && let Some(p) = ui.input(|i| i.pointer.latest_pos())
            {
                let view = ui.clip_rect();
                let step = if p.y < view.top() + row / 2.0 { 1.0 } else if p.y > view.bottom() - row / 2.0 { -1.0 } else { 0.0 };
                if step != 0.0 && view.x_range().contains(p.x) {
                    ui.scroll_with_delta(vec2(0.0, step * theme::SPACE_M));
                    ui.ctx().request_repaint();
                }
            }
            for &i in &shown {
                let selected = chosen == Some(surfaces[i].id);
                let r = self.row(ui, env, node, surfaces, i, selected, errors);
                if selected && moved {
                    ui.scroll_to_rect(r.rect, None);
                }
                // Above the middle of a row, the dragged surface goes above it (on top of it).
                if let Some(drag) = r.dnd_hover_payload::<DragSurface>().filter(|d| d.0 == node)
                    && let Some(p) = ui.input(|i| i.pointer.latest_pos())
                {
                    let above = p.y < r.rect.center().y;
                    let y = if above { r.rect.top() } else { r.rect.bottom() };
                    ui.painter().hline(r.rect.x_range(), y, Stroke::new(theme::STROKE_STRONG, theme::ACCENT));
                    if r.dnd_release_payload::<DragSurface>().is_some() {
                        dropped = Some((drag.1, surfaces[i].id, above));
                    }
                }
            }
        });
        if let Some((id, onto, above)) = dropped {
            let mut done = false;
            let written = edit(env.history, node, None, |v| {
                done = list::find_surface(v, onto).is_some_and(|onto| move_next_to(v, id, onto, above));
                done
            });
            errors.extend(written.err());
            if done {
                env.mapping.choose_surface(node, Some(id));
            }
        }
    }

    /// One row of the list: grip, shown, locked, number and shape, name.
    #[allow(clippy::too_many_arguments)]
    fn row(&mut self, ui: &mut Ui, env: &mut Env<'_>, node: NodeId, surfaces: &[Surface], i: usize, selected: bool, errors: &mut Vec<String>) -> egui::Response {
        let s = &surfaces[i];
        let width = ui.available_width();
        let (rect, response) = ui.allocate_exact_size(vec2(width, theme::LIST_ROW), Sense::click());
        if selected {
            ui.painter().rect_filled(rect, egui::CornerRadius::same(theme::RADIUS_SMALL), theme::ACCENT.gamma_multiply(0.25));
        } else if response.hovered() {
            ui.painter().rect_filled(rect, egui::CornerRadius::same(theme::RADIUS_SMALL), Color32::from_white_alpha(10));
        }
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center)).id_salt(("row", s.id)));
        let ui_row = &mut child;
        ui_row.spacing_mut().item_spacing.x = theme::SPACE_2XS;
        let grip = ui_row
            .add(egui::Label::new(RichText::new(icons::DOTS_SIX_VERTICAL).color(theme::TEXT_SOFT)).selectable(false).sense(Sense::drag()))
            .on_hover_cursor(egui::CursorIcon::Grab)
            .on_hover_text(t!("surfaces_panel.drag_tooltip"));
        grip.dnd_set_drag_payload(DragSurface(node, s.id));
        let toggle = |ui: &mut Ui, on: bool, glyph: &str, color: Color32, tip: String| theme::param_action(ui, glyph, on, color, &tip).clicked();
        let (eye, tip) = if s.visible { (icons::EYE, t!("surfaces_panel.hide")) } else { (icons::EYE_SLASH, t!("surfaces_panel.show")) };
        let shown = toggle(ui_row, !s.visible, eye, theme::WARNING, tip);
        let (lock, tip) = if s.locked { (icons::LOCK_SIMPLE, t!("mapping.surfaces.unlock")) } else { (icons::LOCK_SIMPLE_OPEN, t!("mapping.surfaces.lock")) };
        let locked = toggle(ui_row, s.locked, lock, theme::WARNING, tip);
        let kind = RichText::new(format!("{} {}", i + 1, shape_icon(s.shape))).color(theme::TEXT_SOFT);
        ui_row.add(egui::Label::new(kind).selectable(false)).on_hover_text(shape_name(s.shape));
        ui_row.add_space(theme::SPACE_XS);
        let mut clicked = response.clicked();
        if selected {
            self.name_field(ui_row, env.history, node, s, errors);
        } else {
            let color = if s.visible { theme::TEXT } else { theme::TEXT_SOFT };
            let text = if s.name.is_empty() { t!("mapping.surfaces.unnamed", n = i + 1) } else { s.name.clone() };
            clicked |= ui_row.add(egui::Label::new(RichText::new(text).color(color)).truncate().selectable(false).sense(Sense::click())).clicked();
        }
        if shown || locked {
            let toggled = edit_surface(env.history, node, s.id, None, |s| {
                s.visible ^= shown;
                s.locked ^= locked;
            });
            errors.extend(toggled.err());
        }
        if clicked || shown || locked {
            env.mapping.choose_surface(node, Some(s.id));
        }
        response
    }

    fn name_field(&mut self, ui: &mut Ui, h: &mut History, node: NodeId, s: &Surface, errors: &mut Vec<String>) {
        let typed = self.rename.as_ref().is_some_and(|r| r.node == node && r.id == s.id);
        if !typed {
            // Another surface was being renamed: its name is kept.
            errors.extend(self.commit(h));
        }
        let mut text = self.rename.as_ref().map_or_else(|| s.name.clone(), |r| r.text.clone());
        let field = egui::TextEdit::singleline(&mut text).id_salt(("surface-name", s.id)).margin(theme::FIELD_MARGIN).desired_width(f32::INFINITY);
        let r = ui.add(field);
        let pass = ui.ctx().cumulative_pass_nr();
        if r.has_focus() || r.changed() {
            self.rename = Some(Rename { node, id: s.id, text, seen: pass });
        }
        if r.lost_focus() {
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                self.rename = None;
            } else {
                errors.extend(self.commit(h));
            }
        }
    }

    fn layout_form(&mut self, ui: &mut Ui, env: &mut Env<'_>, node: NodeId, surfaces: &[Surface], errors: &mut Vec<String>) {
        ui.add(egui::Label::new(RichText::new(t!("surfaces_panel.layout.help")).small().color(theme::TEXT_SOFT)).wrap());
        let l = &mut self.layout;
        line(ui, &t!("surfaces_panel.layout.columns"), |ui| number(ui, egui::DragValue::new(&mut l.cols).range(1..=32).speed(0.05)));
        line(ui, &t!("surfaces_panel.layout.rows"), |ui| number(ui, egui::DragValue::new(&mut l.rows).range(1..=32).speed(0.05)));
        let mut gap = l.gap * 100.0;
        if line(ui, &t!("surfaces_panel.layout.gap"), |ui| number(ui, egui::DragValue::new(&mut gap).range(0.0..=80.0).suffix(" %").max_decimals(0))).changed() {
            l.gap = gap / 100.0;
        }
        ui.checkbox(&mut l.split, t!("surfaces_panel.layout.split"));
        let fits = surfaces.len() + l.count() <= MAX_SURFACES;
        let label = format!("{} {}", icons::GRID_FOUR, t!("surfaces_panel.layout.add", count = l.count()));
        let button = ui.add_enabled(fits, egui::Button::new(label)).on_disabled_hover_text(t!("engine.texture.surfaces.too_many", max = MAX_SURFACES));
        if button.clicked() {
            let mut top = None;
            let added = edit(env.history, node, None, |v| {
                top = add_layout(v, *l, |row, col| t!("surfaces_panel.layout.name", row = row, col = col));
                top.is_some()
            });
            errors.extend(added.err());
            if let Some(top) = top {
                env.mapping.choose_surface(node, Some(top));
                self.search.clear();
            }
        }
    }

    fn settings(&mut self, ui: &mut Ui, env: &mut Env<'_>, node: NodeId, s: &Surface, errors: &mut Vec<String>) {
        // The values the widgets show and change; only the changed field is written.
        let mut new = s.clone();
        let mut change = None;
        let inputs = inputs(env, node);

        ui.label(t!("surfaces_panel.source"));
        let source_name = |n: u32| match &inputs[n as usize - 1] {
            Some(input) => t!("surfaces_panel.input_linked", n = n, name = input.name),
            None => t!("surfaces_panel.input_free", n = n),
        };
        ui.scope(|ui| {
            egui::ComboBox::from_id_salt("source").selected_text(source_name(s.source)).width(ui.available_width()).truncate().show_ui(ui, |ui| {
                for n in 1..=SOURCES {
                    if ui.selectable_value(&mut new.source, n, source_name(n)).changed() {
                        change = Some(Change::Source(n));
                    }
                }
            });
        });
        ui.add_space(theme::PARAM_ROW_GAP);
        self.region(ui, env, node, s, inputs[s.source as usize - 1].as_ref(), errors);

        let mut percent = new.opacity * 100.0;
        if slider(ui, &t!("surfaces_panel.opacity"), &mut percent, 100.0) {
            change = Some(Change::Opacity((percent / 100.0).clamp(0.0, 1.0)));
        }
        let mut percent = new.feather * 100.0;
        if slider(ui, &t!("surfaces_panel.feather"), &mut percent, MAX_FEATHER * 100.0) {
            change = Some(Change::Feather((percent / 100.0).clamp(0.0, MAX_FEATHER)));
        }
        // The same blend modes, in the same order, as the composite node.
        let names = registry().get("texture.composite").and_then(|d| d.param("mode")).map(|p| p.choices.clone()).unwrap_or_default();
        let blend_name = |b: Blend| names.get(b as usize).cloned().unwrap_or_default();
        ui.label(t!("surfaces_panel.blend"));
        ui.scope(|ui| {
            egui::ComboBox::from_id_salt("blend").selected_text(blend_name(s.blend)).width(ui.available_width()).truncate().show_ui(ui, |ui| {
                for b in BLENDS {
                    if ui.selectable_value(&mut new.blend, b, blend_name(b)).changed() {
                        change = Some(Change::Blend(b));
                    }
                }
            });
        });
        ui.add_space(theme::PARAM_ROW_GAP);

        if s.shape == Shape::Grid {
            let (mut cols, mut rows) = (s.cols, s.rows);
            ui.add_enabled_ui(!s.locked, |ui| {
                line(ui, &t!("surfaces_panel.grid_columns"), |ui| number(ui, egui::DragValue::new(&mut cols).range(GRID_POINTS).speed(0.05).update_while_editing(false)));
                line(ui, &t!("surfaces_panel.grid_rows"), |ui| number(ui, egui::DragValue::new(&mut rows).range(GRID_POINTS).speed(0.05).update_while_editing(false)));
            });
            if (cols, rows) != (s.cols, s.rows) {
                change = Some(Change::Grid(cols, rows));
            }
            if ui.checkbox(&mut new.smooth, t!("surfaces_panel.smooth")).changed() {
                change = Some(Change::Smooth(new.smooth));
            }
            ui.add_space(theme::PARAM_ROW_GAP);
        }

        change = self.points(ui, env, node, s).or(change);

        if let Some(change) = change {
            let key = format!("surfaces-panel:{}:{}:{}:{}", node.0, s.id, change.field(), env.gesture);
            errors.extend(edit_surface(env.history, node, s.id, Some(&key), |s| change.apply(s)).err());
        }
    }

    /// Coordinates of the points in output pixels, numbered like the handles. The one that changed.
    fn points(&mut self, ui: &mut Ui, env: &mut Env<'_>, node: NodeId, s: &Surface) -> Option<Change> {
        ui.label(t!("surfaces_panel.points", width = env.size.0, height = env.size.1));
        if s.locked {
            ui.add(egui::Label::new(RichText::new(t!("mapping.surfaces.locked_tooltip")).small().color(theme::WARNING)).wrap());
        }
        let selected = env.mapping.surface_points(node);
        let size = [env.size.0.max(1) as f32, env.size.1.max(1) as f32];
        let row = theme::CONTROL_HEIGHT + ui.spacing().item_spacing.y;
        let mut changed = None;
        let mut pick = None;
        egui::ScrollArea::vertical().id_salt("surface-points").max_height(row * POINT_ROWS).auto_shrink([false, true]).show_rows(ui, row - ui.spacing().item_spacing.y, s.points.len(), |ui, rows| {
            for i in rows {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = theme::PARAM_GAP;
                    let number = egui::Button::selectable(selected.contains(&i), (i + 1).to_string()).min_size(vec2(theme::CONTROL_HEIGHT * 1.5, theme::CONTROL_HEIGHT));
                    if ui.add(number).on_hover_text(t!("surfaces_panel.point_tooltip")).clicked() {
                        pick = Some(i);
                    }
                    // Two columns, "X" and "Y" being in the fields.
                    let width = ((ui.available_width() - theme::PARAM_GAP) / 2.0).max(theme::SPACE_2XL);
                    for (axis, prefix) in ["X ", "Y "].into_iter().enumerate() {
                        let mut px = s.points[i][axis] * size[axis];
                        let value = egui::DragValue::new(&mut px)
                            .prefix(prefix)
                            .range(POINT_MIN * size[axis]..=POINT_MAX * size[axis])
                            .speed(1.0)
                            .max_decimals(1)
                            .clamp_existing_to_range(false)
                            .update_while_editing(false)
                            .clip_text(true);
                        let r = ui.add_enabled_ui(!s.locked, |ui| ui.add_sized([width, theme::CONTROL_HEIGHT], value)).inner;
                        if r.changed() {
                            changed = Some(Change::Point(i, axis, (px / size[axis]).clamp(POINT_MIN, POINT_MAX)));
                        }
                        if r.gained_focus() || r.drag_started() {
                            pick = Some(i);
                        }
                    }
                });
            }
        });
        if let Some(i) = pick {
            env.mapping.choose_points(node, s.id, BTreeSet::from([i]));
        }
        ui.add_space(theme::PARAM_ROW_GAP);
        changed
    }

    /// The source region, edited on a thumbnail of the input.
    fn region(&mut self, ui: &mut Ui, env: &mut Env<'_>, node: NodeId, s: &Surface, input: Option<&Input>, errors: &mut Vec<String>) {
        ui.label(t!("surfaces_panel.region"));
        let width = ui.available_width();
        let aspect = input.and_then(|x| x.size).unwrap_or(env.size);
        let height = (width * aspect.1.max(1) as f32 / aspect.0.max(1) as f32).min(THUMB_HEIGHT);
        let (area, response) = ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
        let texture = input.and_then(|x| x.texture);
        let image = theme::paint_image_fit(ui.painter(), area, THUMB_INSET, aspect.0.max(1) as f32 / aspect.1.max(1) as f32, texture, "");
        let corners = corners(&s.region, s.shape);
        let screen: Vec<Pos2> = corners.iter().map(|p| pos2(image.left() + p[0] * image.width(), image.top() + p[1] * image.height())).collect();

        if response.drag_started()
            && let Some(p) = ui.input(|i| i.pointer.press_origin())
        {
            let grip = screen
                .iter()
                .enumerate()
                .map(|(k, q)| (k, q.distance(p)))
                .filter(|(_, d)| *d <= HANDLE * 1.5)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(k, _)| RegionGrip::Corner(k))
                .or_else(|| Rect::from_points(&screen).contains(p).then_some(RegionGrip::Body));
            if let Some(grip) = grip {
                let key = format!("surfaces-panel:{}:{}:region:{}", node.0, s.id, env.gesture);
                self.region_drag = Some(RegionDrag { node, id: s.id, grip, base: s.region.clone(), start: p, key });
            }
        }
        if let Some(d) = self.region_drag.as_ref().filter(|d| d.node == node && d.id == s.id) {
            if let Some(p) = response.interact_pointer_pos().filter(|_| response.dragged() || response.drag_stopped()) {
                let delta = [(p.x - d.start.x) / image.width().max(1.0), (p.y - d.start.y) / image.height().max(1.0)];
                let region = drag_region(&d.base, s.shape, d.grip, delta);
                if region != s.region {
                    errors.extend(edit_surface(env.history, node, s.id, Some(&d.key), |s| s.region = region).err());
                }
            }
            if !response.dragged() {
                self.region_drag = None;
            }
        }

        let p = ui.painter().with_clip_rect(area);
        p.add(egui::Shape::closed_line(screen.clone(), Stroke::new(theme::STROKE_STRONG + theme::STROKE, Color32::from_black_alpha(200))));
        p.add(egui::Shape::closed_line(screen.clone(), Stroke::new(theme::STROKE_STRONG, theme::ACCENT)));
        for (k, q) in screen.iter().enumerate() {
            p.circle(*q, HANDLE, theme::BACKGROUND_PANEL, Stroke::new(theme::STROKE_ACCENT, theme::ACCENT));
            p.text(*q, Align2::CENTER_CENTER, (k + 1).to_string(), FontId::proportional(theme::TEXT_MIN), Color32::WHITE);
        }
        if texture.is_none() {
            let text = if input.is_none() { t!("surfaces_panel.no_input") } else { t!("panel.viewer.no_texture") };
            ui.add(egui::Label::new(RichText::new(text).small().color(theme::TEXT_SOFT)).wrap());
        }

        let mut region = None;
        ui.horizontal_wrapped(|ui| {
            let mut free = matches!(s.region, Region::Points(_));
            if ui.checkbox(&mut free, t!("surfaces_panel.free_corners")).on_hover_text(t!("surfaces_panel.free_corners_tooltip")).changed() {
                region = Some(if free { Region::Points(corners.clone()) } else { Region::Rect(bounding(&corners)) });
            }
            let whole = Region::default();
            if ui.add_enabled(s.region != whole, egui::Button::new(t!("surfaces_panel.whole_image"))).clicked() {
                region = Some(whole);
            }
        });
        if let Some(region) = region {
            errors.extend(edit_surface(env.history, node, s.id, None, |s| s.region = region).err());
        }
        ui.add_space(theme::PARAM_ROW_GAP);
    }
}

/// What feeds an input of the node.
struct Input {
    name: String,
    texture: Option<egui::TextureId>,
    size: Option<(u32, u32)>,
}

fn inputs(env: &Env<'_>, node: NodeId) -> Vec<Option<Input>> {
    let g = env.history.graph();
    // What the engine evaluates: a component is replaced by the node that gives its image.
    let flat = g.expanded();
    (1..=SOURCES)
        .map(|n| {
            let port = format!("input_{n}");
            let link = g.links().find(|l| l.to.node == node && l.to.port == port)?;
            let from = flat.links().find(|l| l.to.node == node && l.to.port == port).map_or(link.from.node, |l| l.from.node);
            let name = g.node(link.from.node).map(|x| x.name.clone()).unwrap_or_default();
            Some(Input { name, texture: env.previews.id(from), size: env.engine.size(from) })
        })
        .collect()
}

/// A label and, at the end of the line, its field.
fn line<R>(ui: &mut Ui, label: &str, field: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        // The line must not be wider than the panel, which would then grow on every frame.
        ui.spacing_mut().item_spacing.x = theme::PARAM_GAP;
        let text = (ui.available_width() - theme::PARAM_VALUE_WIDTH - theme::PARAM_GAP).max(0.0);
        ui.allocate_ui_with_layout(vec2(text, theme::CONTROL_HEIGHT), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_width(text);
            ui.add(egui::Label::new(label).truncate());
        });
        field(ui)
    })
    .inner
}

fn number(ui: &mut Ui, value: egui::DragValue<'_>) -> egui::Response {
    ui.add_sized([theme::PARAM_VALUE_WIDTH, theme::CONTROL_HEIGHT], value.clip_text(true))
}

/// A percentage: its label, then the slider and the value. True if changed.
fn slider(ui: &mut Ui, label: &str, value: &mut f32, max: f32) -> bool {
    ui.label(label);
    let changed = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = theme::PARAM_GAP;
            ui.spacing_mut().slider_width = (ui.available_width() - theme::PARAM_VALUE_WIDTH - theme::PARAM_GAP).max(theme::SPACE_2XL);
            let slider = ui.add(egui::Slider::new(value, 0.0..=max).show_value(false)).changed();
            let field = number(ui, egui::DragValue::new(value).range(0.0..=max).suffix(" %").max_decimals(1).update_while_editing(false)).changed();
            slider || field
        })
        .inner;
    ui.add_space(theme::PARAM_ROW_GAP);
    changed
}

fn shape_icon(shape: Shape) -> &'static str {
    match shape {
        Shape::Quad => icons::SQUARE,
        Shape::Triangle => icons::TRIANGLE,
        Shape::Ellipse => icons::CIRCLE,
        Shape::Polygon => icons::POLYGON,
        Shape::Grid => icons::GRID_NINE,
    }
}

fn shape_name(shape: Shape) -> String {
    match shape {
        Shape::Quad => t!("surfaces_panel.shape.quad"),
        Shape::Triangle => t!("surfaces_panel.shape.triangle"),
        Shape::Ellipse => t!("surfaces_panel.shape.ellipse"),
        Shape::Polygon => t!("surfaces_panel.shape.polygon"),
        Shape::Grid => t!("surfaces_panel.shape.grid"),
    }
}

/// The search finds a name (whatever its case) or a number.
fn matches(search: &str, index: usize, s: &Surface) -> bool {
    let search = search.trim().to_lowercase();
    search.is_empty() || s.name.to_lowercase().contains(&search) || (index + 1).to_string() == search
}

/// Moves the surface `id` just above (or below) the one at `onto` in the stack.
fn move_next_to(surfaces: &mut Vec<Surface>, id: u32, onto: usize, above: bool) -> bool {
    let Some(from) = list::find_surface(surfaces, id) else { return false };
    if from == onto || onto >= surfaces.len() {
        return false;
    }
    // Index of the target once the dragged one is out.
    let target = if from < onto { onto - 1 } else { onto };
    let to = target + usize::from(above);
    to != from && list::reorder_surface(surfaces, from, to)
}

/// Adds the quads of a starting layout, row by row from the top left, over the output but for a
/// margin. Returns the identifier of the last one, on top of the stack; `None` if they do not all fit in the list.
pub fn add_layout(surfaces: &mut Vec<Surface>, layout: Layout, name: impl Fn(usize, usize) -> String) -> Option<u32> {
    let Layout { cols, rows, gap, split } = layout;
    if cols == 0 || rows == 0 || surfaces.len() + layout.count() > MAX_SURFACES {
        return None;
    }
    let span = 1.0 - 2.0 * LAYOUT_MARGIN;
    // As many cells as quads, less the gap after the last one.
    let cell = [span / (cols as f32 - gap), span / (rows as f32 - gap)];
    let side = [cell[0] * (1.0 - gap), cell[1] * (1.0 - gap)];
    // A second layout numbers its rows after those of the first: no name is taken twice.
    let taken = |first: usize| (0..rows).any(|row| (0..cols).any(|col| surfaces.iter().any(|s| s.name == name(first + row + 1, col + 1))));
    let first_row = (0..=surfaces.len()).find(|first| !taken(*first)).unwrap_or(0);
    let mut top = None;
    for row in 0..rows {
        for col in 0..cols {
            let new_name = free_name(surfaces, &name(first_row + row + 1, col + 1));
            let i = list::add_surface(surfaces, Shape::Quad, &new_name)?;
            let (x, y) = (LAYOUT_MARGIN + col as f32 * cell[0], LAYOUT_MARGIN + row as f32 * cell[1]);
            surfaces[i].points = vec![[x, y], [x + side[0], y], [x + side[0], y + side[1]], [x, y + side[1]]];
            if split {
                // The part of the image in front of the quad.
                let at = |v: f32| (v - LAYOUT_MARGIN) / span;
                let part = [side[0] / span, side[1] / span];
                surfaces[i].region = Region::Rect([at(x), at(y), part[0].min(1.0 - at(x)), part[1].min(1.0 - at(y))]);
            }
            top = Some(surfaces[i].id);
        }
    }
    top
}

/// Changes the number of points of a grid, keeping its shape.
fn resize_grid(s: &mut Surface, cols: usize, rows: usize) {
    s.points = projekt_graph::resample_grid(&s.points, s.cols, s.rows, cols, rows).into_iter().map(|p| p.map(|v| v.clamp(POINT_MIN, POINT_MAX))).collect();
    (s.cols, s.rows) = (cols, rows);
}

/// Corners of a source region, in the order of the corners of the shape.
fn corners(region: &Region, shape: Shape) -> Vec<[f32; 2]> {
    match region {
        Region::Points(p) => p.clone(),
        // The same triangle as the one the engine takes in a rectangle.
        Region::Rect([x, y, w, h]) if shape == Shape::Triangle => vec![[x + w / 2.0, *y], [x + w, y + h], [*x, y + h]],
        Region::Rect([x, y, w, h]) => vec![[*x, *y], [x + w, *y], [x + w, y + h], [*x, y + h]],
    }
}

/// `[x, y, width, height]` around the points, never flat.
fn bounding(points: &[[f32; 2]]) -> [f32; 4] {
    let [x0, y0, x1, y1] = crate::mapping::surfaces::bounds(points).map(|v| v.clamp(0.0, 1.0));
    let (x0, y0) = (x0.min(1.0 - MIN_REGION), y0.min(1.0 - MIN_REGION));
    [x0, y0, (x1 - x0).max(MIN_REGION), (y1 - y0).max(MIN_REGION)]
}

/// The region dragged by `delta` (parts of the source image), kept inside the image. A rectangle
/// stays a rectangle: the sides of the dragged corner follow it.
pub fn drag_region(base: &Region, shape: Shape, grip: RegionGrip, delta: [f32; 2]) -> Region {
    let points = corners(base, shape);
    if let RegionGrip::Body = grip {
        let [x0, y0, x1, y1] = crate::mapping::surfaces::bounds(&points);
        let d = [delta[0].min(1.0 - x1).max(-x0), delta[1].min(1.0 - y1).max(-y0)];
        return match base {
            Region::Rect([x, y, w, h]) => Region::Rect([x + d[0], y + d[1], *w, *h]),
            Region::Points(p) => Region::Points(p.iter().map(|q| [(q[0] + d[0]).clamp(0.0, 1.0), (q[1] + d[1]).clamp(0.0, 1.0)]).collect()),
        };
    }
    let RegionGrip::Corner(k) = grip else { return base.clone() };
    let Some(&corner) = points.get(k) else { return base.clone() };
    let at = [(corner[0] + delta[0]).clamp(0.0, 1.0), (corner[1] + delta[1]).clamp(0.0, 1.0)];
    match base {
        Region::Points(p) => {
            let mut p = p.clone();
            p[k] = at;
            Region::Points(p)
        }
        Region::Rect([x, y, w, h]) => {
            let (mut left, mut top, mut right, mut bottom) = (*x, *y, x + w, y + h);
            // The corners of the rectangle, or of the triangle in it (top, bottom right, bottom left).
            let (moves_left, moves_right, moves_top) = if shape == Shape::Triangle { (k == 2, k == 1, k == 0) } else { (k == 0 || k == 3, k == 1 || k == 2, k < 2) };
            if moves_left {
                left = at[0].min(right - MIN_REGION).max(0.0);
            }
            if moves_right {
                right = at[0].max(left + MIN_REGION).min(1.0);
            }
            if moves_top {
                top = at[1].min(bottom - MIN_REGION).max(0.0);
            } else {
                bottom = at[1].max(top + MIN_REGION).min(1.0);
            }
            Region::Rect([left, top, right - left, bottom - top])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mapping::surfaces::write;
    use projekt_graph::surfaces::{parse_surfaces, write_surfaces};

    fn name(row: usize, col: usize) -> String {
        format!("{row}-{col}")
    }

    #[test]
    fn a_layout_makes_a_facade_of_quads_that_can_be_read_back() {
        let mut v = Vec::new();
        assert_eq!(add_layout(&mut v, Layout::default(), name), Some(15));
        assert_eq!(v.len(), 15);
        assert_eq!((v[0].name.as_str(), v[14].name.as_str()), ("1-1", "3-5"));
        // From one margin to the other, without overlap.
        assert!((v[0].points[0][0] - LAYOUT_MARGIN).abs() < 1e-6 && (v[14].points[2][0] - (1.0 - LAYOUT_MARGIN)).abs() < 1e-5);
        assert!(v[0].points[1][0] < v[1].points[0][0]);
        assert!(matches!(&v[14].region, Region::Rect([x, _, w, _]) if (x + w - 1.0).abs() < 1e-5));
        assert_eq!(parse_surfaces(&write_surfaces(&v)).unwrap().len(), 15);
        // A second one: the rows go on; past the limit: nothing at all.
        add_layout(&mut v, Layout { cols: 1, rows: 1, gap: 0.0, split: false }, name).unwrap();
        assert_eq!(v[15].name, "4-1");
        assert_eq!(v[15].region, Region::default());
        assert_eq!(add_layout(&mut v, Layout { cols: 32, rows: 4, ..Layout::default() }, name), None);
        assert_eq!(v.len(), 16);
    }

    #[test]
    fn a_dragged_surface_takes_the_place_next_to_the_target() {
        let base: Vec<Surface> = (1..=4).map(|id| Surface { id, ..Default::default() }).collect();
        let ids = |v: &[Surface]| v.iter().map(|s| s.id).collect::<Vec<_>>();
        for (id, onto, above, expected) in [(1, 2, true, [2, 3, 1, 4]), (1, 2, false, [2, 1, 3, 4]), (4, 0, false, [4, 1, 2, 3]), (4, 1, true, [1, 2, 4, 3])] {
            let mut v = base.clone();
            assert!(move_next_to(&mut v, id, onto, above));
            assert_eq!(ids(&v), expected, "{id} next to {onto} {above}");
        }
        let mut v = base.clone();
        assert!(!move_next_to(&mut v, 2, 1, true));
        assert!(!move_next_to(&mut v, 2, 0, true), "already just above");
        assert_eq!(v, base);
    }

    #[test]
    fn a_region_stays_in_the_image_and_a_rectangle_stays_one() {
        let rect = Region::Rect([0.2, 0.2, 0.4, 0.4]);
        let close = |r: Region, e: [f32; 4]| matches!(r, Region::Rect(v) if v.iter().zip(e).all(|(a, b)| (a - b).abs() < 1e-6));
        assert!(close(drag_region(&rect, Shape::Quad, RegionGrip::Body, [1.0, -1.0]), [0.6, 0.0, 0.4, 0.4]));
        assert!(close(drag_region(&rect, Shape::Quad, RegionGrip::Corner(0), [0.1, 0.1]), [0.3, 0.3, 0.3, 0.3]));
        assert!(close(drag_region(&rect, Shape::Quad, RegionGrip::Corner(2), [-1.0, 1.0]), [0.2, 0.2, MIN_REGION, 0.8]));
        assert!(close(drag_region(&rect, Shape::Triangle, RegionGrip::Corner(0), [0.3, -0.1]), [0.2, 0.1, 0.4, 0.5]));
        let points = Region::Points(vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
        let Region::Points(p) = drag_region(&points, Shape::Quad, RegionGrip::Corner(1), [-0.5, -0.5]) else { panic!() };
        assert_eq!(p[1], [0.5, 0.0]);
        assert_eq!(drag_region(&points, Shape::Quad, RegionGrip::Body, [0.5, 0.5]), points);
    }

    #[test]
    fn the_search_finds_names_and_numbers() {
        let s = Surface { name: "Fenêtre 2-1".into(), ..Default::default() };
        assert!(matches("", 0, &s) && matches("FENÊ", 0, &s) && matches("7", 6, &s));
        assert!(!matches("porte", 0, &s) && !matches("7", 0, &s));
    }

    #[test]
    fn a_resized_grid_keeps_its_outline() {
        let mut s = Surface { shape: Shape::Grid, points: projekt_graph::regular_grid(3, 3), ..Default::default() };
        resize_grid(&mut s, 5, 4);
        assert_eq!((s.cols, s.rows, s.points.len()), (5, 4, 20));
        assert_eq!((s.points[0], s.points[19]), ([0.0, 0.0], [1.0, 1.0]));
        assert!(parse_surfaces(&write_surfaces(&[s])).is_ok());
    }

    /// The panel alone, played with real pointer and key events.
    struct Bench {
        ctx: egui::Context,
        panel: SurfacesPanel,
        h: History,
        mapping: Mapping,
        engine: Engine,
        previews: Previews,
        node: NodeId,
        time: f64,
        /// Texts painted by the last frame, with their centres.
        texts: Vec<(String, Pos2)>,
    }

    impl Bench {
        /// `None` without a graphics adapter.
        fn new(names: &[&str]) -> Option<Self> {
            let engine = Engine::new_headless().ok()?;
            let mut h = History::new(projekt_graph::Graph::new());
            let node = crate::sync::apply(&mut h, projekt_graph::Command::AddNode { kind: "texture.surfaces".into(), position: [0.0, 0.0], name: None }, None).unwrap().unwrap();
            let surfaces: Vec<Surface> = names.iter().zip(1..).map(|(n, id)| Surface { id, name: (*n).into(), ..Default::default() }).collect();
            write(&mut h, node, &surfaces, None).unwrap();
            let mut b = Self { ctx: egui::Context::default(), panel: SurfacesPanel::default(), h, mapping: Mapping::default(), engine, previews: Previews::default(), node, time: 0.0, texts: Vec::new() };
            b.frame(vec![]);
            b.frame(vec![]);
            Some(b)
        }

        fn frame(&mut self, events: Vec<egui::Event>) {
            self.time += 0.1;
            let area = Rect::from_min_size(Pos2::ZERO, vec2(360.0, 1200.0));
            let input = egui::RawInput { screen_rect: Some(area), time: Some(self.time), events, ..Default::default() };
            let mut out = self.ctx.run_ui(input, |ui| {
                let mut env = Env { history: &mut self.h, mapping: &mut self.mapping, engine: &self.engine, previews: &self.previews, size: (1280, 720), gesture: 0 };
                assert_eq!(self.panel.show(ui, &mut env, self.node), Vec::<String>::new());
                assert_eq!(self.panel.settle(env.history, ui.ctx().cumulative_pass_nr()), None);
            });
            self.texts = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some((t.galley.text().to_string(), t.visual_bounding_rect().center())),
                    _ => None,
                })
                .collect();
            out.textures_delta.clear();
        }

        /// Centre of the text `wanted`, on the line of the text `row` if there is one.
        fn find(&self, wanted: &str, row: Option<&str>) -> Pos2 {
            let line = row.map(|r| self.find(r, None).y);
            let found = self.texts.iter().find(|(t, p)| t == wanted && line.is_none_or(|y| (p.y - y).abs() < theme::LIST_ROW / 2.0));
            found.unwrap_or_else(|| panic!("{wanted} {row:?} in {:?}", self.texts)).1
        }

        fn click(&mut self, pos: Pos2) {
            self.time += 1.0;
            let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
            self.frame(vec![egui::Event::PointerMoved(pos)]);
            self.frame(vec![button(true)]);
            self.frame(vec![button(false)]);
            self.frame(vec![]);
        }

        /// Replaces the text of the field of the chosen row, which keeps the focus.
        fn retype(&mut self, name: &str, text: &str) {
            self.click(self.find(name, None));
            let modifiers = egui::Modifiers::COMMAND;
            self.frame(vec![egui::Event::Key { key: Key::A, physical_key: None, pressed: true, repeat: false, modifiers }]);
            self.frame(vec![egui::Event::Text(text.into())]);
        }

        fn list(&self) -> Vec<Surface> {
            read(self.h.graph(), self.node).unwrap()
        }
    }

    #[test]
    fn a_typed_name_survives_a_click_on_another_row() {
        // The rows below the renamed one are drawn after its field, those above before it.
        for (other, k) in [("Alpha", 0), ("Gamma", 2)] {
            for lock in [false, true] {
                let Some(mut b) = Bench::new(&["Alpha", "Beta", "Gamma"]) else { return };
                b.mapping.choose_surface(b.node, Some(2));
                b.frame(vec![]);
                b.retype("Beta", "Porte");
                let icon = if lock { icons::LOCK_SIMPLE_OPEN } else { icons::EYE };
                b.click(b.find(icon, Some(other)));
                let list = b.list();
                assert_eq!(list[1].name, "Porte", "{other} {lock}");
                assert_eq!((list[k].visible, list[k].locked), (lock, lock), "{other} {lock}");
            }
        }
    }

    #[test]
    fn a_change_is_made_to_the_list_of_now() {
        let mut h = History::new(projekt_graph::Graph::new());
        let node = crate::sync::apply(&mut h, projekt_graph::Command::AddNode { kind: "texture.surfaces".into(), position: [0.0, 0.0], name: None }, None).unwrap().unwrap();
        let mut v = Vec::new();
        add_layout(&mut v, Layout { cols: 2, rows: 1, ..Layout::default() }, name).unwrap();
        write(&mut h, node, &v, None).unwrap();
        // Read by the panel, then written by something else.
        edit_surface(&mut h, node, 1, None, |s| s.name = "Porte".into()).unwrap();
        for change in [Change::Opacity(0.5), Change::Point(0, 1, 0.25)] {
            edit_surface(&mut h, node, 1, None, |s| change.apply(s)).unwrap();
        }
        let s = &read(h.graph(), node).unwrap()[0];
        assert_eq!((s.name.as_str(), s.opacity, s.points[0][1]), ("Porte", 0.5, 0.25));
        // Gone or unchanged: nothing is written.
        let revision = h.graph().revision();
        edit_surface(&mut h, node, 9, None, |s| s.visible = false).unwrap();
        edit_surface(&mut h, node, 1, None, |s| s.opacity = 0.5).unwrap();
        assert_eq!(h.graph().revision(), revision);
    }

    #[test]
    fn a_name_is_one_undo_step_and_stays_unique() {
        let mut h = History::new(projekt_graph::Graph::new());
        let node = crate::sync::apply(&mut h, projekt_graph::Command::AddNode { kind: "texture.surfaces".into(), position: [0.0, 0.0], name: None }, None).unwrap().unwrap();
        let mut v = Vec::new();
        add_layout(&mut v, Layout { cols: 2, rows: 1, ..Layout::default() }, name).unwrap();
        write(&mut h, node, &v, None).unwrap();
        let mut panel = SurfacesPanel { rename: Some(Rename { node, id: 2, text: " 1-1 ".into(), seen: 0 }), ..Default::default() };
        assert_eq!(panel.settle(&mut h, 1), None);
        let names: Vec<String> = read(h.graph(), node).unwrap().into_iter().map(|s| s.name).collect();
        assert_eq!(names[0], "1-1");
        assert_ne!(names[1], "1-1");
        h.undo().unwrap();
        assert_eq!(read(h.graph(), node).unwrap(), v);
    }
}
