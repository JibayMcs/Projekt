//! Node display in egui-snarl. Every user action is translated into a `Command` applied by the
//! `History`: the viewer never touches the graph directly (nor the `Snarl`, which is resynchronized
//! from the graph on the next frame).

use std::time::Instant;

use egui::{Color32, Rect, Stroke, emath::TSTransform, vec2};
use egui_snarl::ui::{AnyPins, PinInfo, SnarlViewer};
use egui_snarl::{InPin, NodeId as SNode, OutPin, Snarl};
use projekt_engine::Engine;
use projekt_graph::{Command, History, Node, NodeId, ParamValue, PortRef, PortType, component, registry};

use crate::previews::Previews;
use crate::curves::{self, ChannelHistory};
use crate::sync::{self, SCALE_EDITOR, apply};
use crate::theme;

pub use crate::theme::color_port;

pub const THUMBNAIL: egui::Vec2 = egui::vec2(168.0, 94.5);
/// Side of the resize handle at the bottom right of a node, in graph units.
const RESIZE_HANDLE: f32 = 12.0;

/// Computed node shown by a component: the source of its first Texture output.
pub fn component_preview(g: &projekt_graph::Graph, c: NodeId) -> Option<NodeId> {
    let p = g.outputs_of(c).into_iter().find(|p| p.type_ == PortType::Texture)?;
    let s = g.component_port(c, &p.name, false)?;
    g.effective_source(&PortRef { node: s, port: component::PORT_INNER_OUTPUT.into() })
}

/// Editor zoom range (screen pixels per graph unit).
pub const ZOOM_MIN: f32 = 0.2;
pub const ZOOM_MAX: f32 = 3.0;
/// Mouse wheel zoom sensitivity (egui: 1/200 by default).
pub const SPEED_WHEEL: f32 = 1.0 / 350.0;
/// Animated zoom speed: share of the path covered per second (exponential).
const SPEED_ZOOM: f32 = 16.0;

/// Editor style: crisp text at every zoom (the style is drawn at the maximum scale then the scene
/// is scaled down: see [`SCALE_EDITOR`]), zoom range, and look (cards with rounded corners and
/// shadow, ports on the edge, curved wires, discreet grid). Values are given at scale 1:
/// egui-snarl scales them up itself.
pub fn style_editor() -> egui_snarl::ui::SnarlStyle {
    use egui::{CornerRadius, Margin, Shadow};
    use egui_snarl::ui::{BackgroundPattern, Grid, NodeLayout, PinPlacement, SelectionStyle, WireStyle};
    let mut style = egui_snarl::ui::SnarlStyle::new();
    style.crisp_magnified_text = Some(true);
    style.min_scale = Some(ZOOM_MIN);
    style.max_scale = Some(ZOOM_MAX);
    // Stacked: header, inputs, body (preview) then outputs. Narrow: the node width is that of its
    // content, and nodes no longer overlap.
    style.node_layout = Some(NodeLayout::sandwich());
    style.pin_placement = Some(PinPlacement::Edge);
    style.pin_size = Some(11.0);
    style.pin_stroke = Some(Stroke::new(1.5, theme::BACKGROUND_NODE));
    style.wire_width = Some(2.4);
    style.wire_style = Some(WireStyle::Bezier3);
    style.wire_smoothness = Some(1.0);
    style.header_drag_space = Some(vec2(0.0, 0.0));
    style.collapsible = Some(false);
    style.node_frame = Some(
        egui::Frame::new()
            .inner_margin(Margin::symmetric(7, 6))
            .fill(theme::BACKGROUND_NODE)
            .stroke(Stroke::new(1.0, theme::BORDER_NODE))
            .corner_radius(CornerRadius::same(9))
            .shadow(Shadow { offset: [0, 4], blur: 10, spread: 0, color: Color32::from_black_alpha(120) }),
    );
    style.header_frame = Some(
        egui::Frame::new().inner_margin(Margin::symmetric(8, 3)).corner_radius(CornerRadius::same(6)).fill(theme::color_category(theme::category("texture", ""))),
    );
    style.select_style = Some(SelectionStyle {
        margin: Margin::same(3),
        rounding: CornerRadius::same(12),
        fill: Color32::from_rgba_unmultiplied(96, 156, 245, 22),
        stroke: Stroke::new(2.0, theme::ACCENT),
    });
    style.bg_frame = Some(egui::Frame::new().fill(theme::BACKGROUND_EDITOR));
    style.bg_pattern = Some(BackgroundPattern::Grid(Grid::new(vec2(40.0, 40.0), 0.0)));
    style.bg_pattern_stroke = Some(Stroke::new(1.0, theme::GRID));
    style
}

/// Memory id (egui) of the hovered node: the previous frame's one, read to draw the hover
/// outline, and the current frame's one.
fn key_hover(previous: bool) -> egui::Id {
    egui::Id::unique(if previous { "projekt-hover-previous" } else { "projekt-hover-current" })
}

/// Animated zoom: the view requested by the wheel, the touchpad or framing is reached smoothly.
/// All transforms are in the graph frame (graph to screen).
#[derive(Default)]
pub struct AnimationView {
    /// View to reach during an animation.
    target: Option<TSTransform>,
    /// View given to the editor on the previous frame.
    last: Option<TSTransform>,
}

impl AnimationView {
    /// Starts an animation: the displayed view leaves `start` and reaches `target` (zoom transition
    /// when entering or leaving a component).
    pub fn start(&mut self, start: TSTransform, target: TSTransform) {
        self.last = Some(clamp(start));
        self.target = Some(clamp(target));
    }

    /// True while an animation is running.
    pub fn in_progress(&self) -> bool {
        self.target.is_some()
    }

    /// View to display this frame. `wanted`: view computed by the editor (drag, wheel),
    /// `forced`: framing requested by the application, `input_zoom`: zoom or scroll received
    /// this frame, `dt`: frame duration (seconds).
    pub fn advance(&mut self, wanted: TSTransform, forced: Option<TSTransform>, input_zoom: bool, dt: f32) -> TSTransform {
        let Some(prev) = self.last else {
            let v = forced.map_or(wanted, clamp);
            self.last = Some(v);
            self.target = None;
            return v;
        };
        let mut current = wanted;
        if let Some(i) = forced {
            self.target = Some(clamp(i));
            current = prev;
        } else if (wanted.scaling / prev.scaling - 1.0).abs() > 1e-4 {
            if input_zoom {
                // The requested zoom (on the displayed view) applies to the target: several wheel
                // notches add up instead of getting lost in the animation.
                let z = wanted * prev.inverse();
                let mut target = z * self.target.unwrap_or(prev);
                if target.scaling < ZOOM_MIN || target.scaling > ZOOM_MAX {
                    let k = target.scaling.clamp(ZOOM_MIN, ZOOM_MAX) / target.scaling;
                    let pivot = z.translation / (1.0 - z.scaling);
                    target = TSTransform::new(pivot + (target.translation - pivot) * k, target.scaling * k);
                }
                self.target = Some(target);
                current = prev;
            } else {
                // View change without a gesture (new level): no animation.
                self.target = None;
            }
        } else if let Some(c) = self.target.as_mut() {
            // Drag during the animation: the target follows.
            c.translation += wanted.translation - prev.translation;
        }
        if let Some(c) = self.target {
            let alpha = 1.0 - (-SPEED_ZOOM * dt.clamp(0.001, 0.1)).exp();
            current = to(current, c, alpha);
            let near = (current.scaling / c.scaling).ln().abs() < 0.002 && (current.translation - c.translation).length() < 0.25;
            if near {
                current = c;
                self.target = None;
            }
        }
        self.last = Some(current);
        current
    }
}

/// `t` zoomed by factor `k` around screen point `center` (that graph point does not move).
pub fn zoom_around(t: TSTransform, center: egui::Pos2, k: f32) -> TSTransform {
    TSTransform::new(center.to_vec2() - (center.to_vec2() - t.translation) * k, t.scaling * k)
}

fn clamp(t: TSTransform) -> TSTransform {
    TSTransform::new(t.translation, t.scaling.clamp(ZOOM_MIN, ZOOM_MAX))
}

/// Moves `a` towards `b` by fraction `alpha`: the scale geometrically, around the screen point
/// that stays fixed (the cursor during a zoom), otherwise by translation.
fn to(a: TSTransform, b: TSTransform, alpha: f32) -> TSTransform {
    let r = b.scaling / a.scaling;
    let k = r.powf(alpha);
    if (1.0 - r).abs() > 1e-4 {
        let pivot = (b.translation - a.translation * r) / (1.0 - r);
        TSTransform::new(pivot + (a.translation - pivot) * k, a.scaling * k)
    } else {
        TSTransform::new(a.translation + (b.translation - a.translation) * alpha, a.scaling)
    }
}

/// State of a node search: typed text and row chosen with the keyboard.
#[derive(Default)]
pub struct Search {
    pub text: String,
    pub index: usize,
}

/// Add menu with fuzzy search (label, identifier, category) and keyboard navigation (arrows,
/// Enter). Returns the chosen node kind. Component inputs and outputs are only offered inside
/// a component (`in_component`).
pub fn menu_add(ui: &mut egui::Ui, search: &mut Search, focus: bool, in_component: bool) -> Option<String> {
    let r = ui.add(egui::TextEdit::singleline(&mut search.text).margin(crate::theme::FIELD_MARGIN).hint_text(projekt_i18n::t!("editor.search.hint")).desired_width(240.0));
    if focus {
        r.request_focus();
    }
    if r.changed() {
        search.index = 0;
    }
    let found = crate::search::search(&search.text, registry().list().filter(|k| in_component || !component::is_port_kind(&k.id)));
    let (bottom, top, input) = ui.input_mut(|i| {
        (
            i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
            i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
            i.key_pressed(egui::Key::Enter),
        )
    });
    let n = found.len();
    if n > 0 {
        if bottom {
            search.index = (search.index + 1) % n;
        }
        if top {
            search.index = (search.index + n - 1) % n;
        }
    }
    search.index = search.index.min(n.saturating_sub(1));
    let keyboard = bottom || top;
    let by_category = search.text.trim().is_empty();
    let mut choice = None;
    egui::ScrollArea::vertical()
        .max_height(300.0)
        .show(ui, |ui| {
            let mut category_current = "";
            for (i, def) in found.iter().enumerate() {
                let color = theme::color_category(theme::category(&def.id, &def.category));
                if by_category && def.category != category_current {
                    category_current = &def.category;
                    ui.label(
                        egui::RichText::new(&def.category)
                            .small()
                            .strong()
                            .color(color),
                    );
                }
                let chosen = i == search.index;
                let rep = ui.horizontal(|ui| {
                    let (badge, _) =
                        ui.allocate_exact_size(vec2(8.0, 8.0), egui::Sense::hover());
                    ui.painter().circle_filled(badge.center(), 3.5, color);
                    let rep = ui.selectable_label(chosen, &def.label);
                    if !by_category {
                        ui.label(
                            egui::RichText::new(&def.category)
                                .small()
                                .color(theme::TEXT_SOFT),
                        );
                    }
                    rep
                });
                if chosen && keyboard {
                    rep.inner.scroll_to_me(None);
                }
                if rep.inner.clicked() {
                    choice = Some(def.id.clone());
                }
            }
            if found.is_empty() {
                ui.weak(projekt_i18n::t!("editor.search.no_match"));
            }
        });
    if choice.is_none() && input {
        choice = found.get(search.index).map(|d| d.id.clone());
    }
    choice
}

/// Action requested by an editor context menu, run by the application (only it knows the
/// selection, the clipboard and the windows).
#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    /// The menu's node becomes the selection if it was not part of it (before copy, cut...).
    Select(NodeId),
    Copy,
    Cut,
    Duplicate,
    Group,
    Pin(NodeId),
    Frame(NodeId),
    ToggleOutput(NodeId),
    FullscreenOutput(NodeId),
    PlayerPlayback(NodeId),
    PlayerStart(NodeId),
    /// Right click on a wire: wire menu, opened at point `pos` (screen).
    Fil {
        of: (NodeId, String),
        to: (NodeId, String),
        pos: egui::Pos2,
    },
}

/// Data and outputs of one editor frame display.
pub struct View<'a> {
    pub history: &'a mut History,
    pub engine: &'a Engine,
    pub previews: &'a Previews,
    pub gesture: u64,
    pub message: &'a mut Option<String>,
    pub search: &'a mut Search,
    /// Editor view, from the graph frame to the screen (scale = displayed zoom).
    pub transform: &'a mut TSTransform,
    pub animation: &'a mut AnimationView,
    pub ctx: egui::Context,
    /// View to force this frame (frame the selection, frame all).
    pub target: &'a mut Option<TSTransform>,
    pub curves: &'a ChannelHistory,
    /// Engine time, to scroll the curves.
    pub time: f32,
    /// Nodes selected outside the editor (Ctrl+A, paste), to highlight.
    pub highlighted: &'a [NodeId],
    /// Displayed component (`None`: root): added nodes are created in it.
    pub level: Option<NodeId>,
    /// Component to enter (double-click on its title, node menu).
    pub enter: &'a mut Option<NodeId>,
    /// Test helper (`PROJEKT_GUI_TEST=1`): headers displayed this frame, to collect. `None` outside tests.
    pub titles: Option<&'a mut Vec<(NodeId, String, Rect)>>,
    /// Node on which a click just happened (anywhere: header, body, preview).
    pub clicked_node: &'a mut Option<NodeId>,
    /// Test helper: full frames of the nodes displayed this frame (screen frame).
    pub frames: Option<&'a mut Vec<(NodeId, String, Rect)>>,
    /// Actions requested by the context menus (node, wire).
    pub requests: &'a mut Vec<Request>,
    /// Lasso gesture on the empty graph: the nodes displayed are recorded in it.
    pub lasso: &'a mut Lasso,
    /// Nodes whose preview is pinned (for the menu label).
    pub pinned: &'a std::collections::BTreeSet<NodeId>,
    /// GPU cost badge on each node (View menu).
    pub show_costs: bool,
    /// Since when each `audio.analysis` node has been capturing an open device without sound.
    pub silences: &'a crate::audio_diagnostics::Silences,
}

/// How a lasso changes the selection, read from the keys held on release.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LassoMode {
    /// The nodes touched replace the selection.
    Replace,
    /// Shift: the nodes touched join the selection.
    Add,
    /// Ctrl: the nodes touched leave the selection.
    Remove,
}

impl LassoMode {
    /// Mode of a release: Ctrl removes, Shift adds, no key replaces.
    pub fn from_keys(shift: bool, command: bool) -> Self {
        if command {
            Self::Remove
        } else if shift {
            Self::Add
        } else {
            Self::Replace
        }
    }

    /// Selection after a lasso touching `hit`, from the selection `base` held before it.
    pub fn apply(self, base: &[NodeId], hit: &[NodeId]) -> Vec<NodeId> {
        match self {
            Self::Replace => hit.to_vec(),
            Self::Add => base.iter().copied().chain(hit.iter().copied().filter(|n| !base.contains(n))).collect(),
            Self::Remove => base.iter().copied().filter(|n| !hit.contains(n)).collect(),
        }
    }
}

/// Pointer travel (screen pixels) that turns a right press into a lasso rather than a click.
const LASSO_DRAG: f32 = 4.0;
/// Minimal distance between two points of the lasso outline (screen pixels).
const LASSO_STEP: f32 = 3.0;

/// Lasso on the empty graph: a right drag draws a free-form polygon (screen frame) and, on release,
/// the nodes it touches are selected. A plain right click does nothing. While the gesture lasts the
/// view is held still, so the drag does not pan the graph.
#[derive(Default)]
pub struct Lasso {
    /// Where the right button went down on the graph, while the gesture is pending.
    press: Option<egui::Pos2>,
    /// Outline of the polygon, once the drag has started (empty before).
    path: Vec<egui::Pos2>,
    /// View at the start of the gesture, kept until the release.
    view: Option<TSTransform>,
    /// Rectangles (screen frame) of the nodes displayed this frame.
    nodes: Vec<(NodeId, Rect)>,
}

impl Lasso {
    /// Starts a frame: the nodes displayed are recorded again.
    pub fn begin_frame(&mut self) {
        self.nodes.clear();
    }

    /// Records a node displayed this frame, at its screen rectangle `rect`.
    pub fn add_node(&mut self, id: NodeId, rect: Rect) {
        self.nodes.push((id, rect));
    }

    /// View to keep while a gesture lasts (`None` outside a gesture).
    pub fn held_view(&self) -> Option<TSTransform> {
        self.view
    }

    /// Follows the secondary button over the editor `area` (screen), `view` being the current view.
    /// Returns the selection change when the lasso is released: `None` for a click, a cancelled
    /// gesture or a drag that started on a node. Call it once the nodes of the frame are recorded.
    pub fn track(&mut self, ctx: &egui::Context, area: Rect, view: TSTransform) -> Option<(LassoMode, Vec<NodeId>)> {
        let (pressed, down, pointer, origin, shift, command) = ctx.input(|i| {
            (
                i.pointer.button_pressed(egui::PointerButton::Secondary),
                i.pointer.button_down(egui::PointerButton::Secondary),
                i.pointer.latest_pos(),
                i.pointer.press_origin(),
                i.modifiers.shift,
                i.modifiers.command,
            )
        });
        if let Some(origin) = origin.filter(|o| pressed && area.contains(*o)) {
            self.press = Some(origin);
            self.path.clear();
            self.view = Some(view);
        }
        let origin = self.press?;
        if !down {
            let result = (self.path.len() > 1).then(|| {
                let hit = touched(&self.nodes, &self.path);
                (LassoMode::from_keys(shift, command), hit)
            });
            self.reset();
            return result;
        }
        let p = pointer?;
        if self.path.is_empty() {
            if p.distance(origin) >= LASSO_DRAG {
                // A drag that starts on a node belongs to the node, not to the lasso.
                if self.nodes.iter().any(|(_, r)| r.contains(origin)) {
                    self.reset();
                } else {
                    self.path = vec![origin, p];
                }
            }
        } else if self.path.last().is_some_and(|last| last.distance(p) >= LASSO_STEP) {
            self.path.push(p);
        }
        None
    }

    fn reset(&mut self) {
        self.press = None;
        self.path.clear();
        self.view = None;
    }

    /// Draws the lasso: a translucent fill and an outline in the accent colour.
    pub fn paint(&self, painter: &egui::Painter) {
        if self.path.len() < 2 {
            return;
        }
        let c = theme::ACCENT;
        let fill = Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 48);
        let mut mesh = egui::Mesh::default();
        for p in &self.path {
            mesh.colored_vertex(*p, fill);
        }
        for [i, j, k] in triangulate(&self.path) {
            mesh.add_triangle(i as u32, j as u32, k as u32);
        }
        painter.add(egui::Shape::mesh(mesh));
        let mut outline = self.path.clone();
        outline.push(self.path[0]);
        painter.add(egui::Shape::line(outline, Stroke::new(1.5, theme::ACCENT)));
    }
}

/// Nodes whose rectangle is inside the lasso or crossed by it.
pub fn touched(nodes: &[(NodeId, Rect)], polygon: &[egui::Pos2]) -> Vec<NodeId> {
    nodes.iter().filter(|(_, r)| rect_touches_polygon(*r, polygon)).map(|(n, _)| *n).collect()
}

/// Signed doubled area of the triangle `a`, `b`, `c` (positive when turning counter-clockwise).
fn orient(a: egui::Pos2, b: egui::Pos2, c: egui::Pos2) -> f32 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

/// Even-odd rule: true when `p` is inside `polygon` (closed by its last edge).
pub fn point_in_polygon(p: egui::Pos2, polygon: &[egui::Pos2]) -> bool {
    let n = polygon.len();
    if n < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (polygon[i], polygon[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// True when the segments `ab` and `cd` cross each other.
fn segments_cross(a: egui::Pos2, b: egui::Pos2, c: egui::Pos2, d: egui::Pos2) -> bool {
    orient(c, d, a) * orient(c, d, b) < 0.0 && orient(a, b, c) * orient(a, b, d) < 0.0
}

/// True when `rect` and the closed `polygon` share a point: a corner or a vertex of one is in
/// the other, or an edge of one crosses an edge of the other.
pub fn rect_touches_polygon(rect: Rect, polygon: &[egui::Pos2]) -> bool {
    if polygon.iter().any(|p| rect.contains(*p)) {
        return true;
    }
    let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()];
    if corners.iter().any(|c| point_in_polygon(*c, polygon)) {
        return true;
    }
    let n = polygon.len();
    (0..n).any(|i| {
        let (a, b) = (polygon[i], polygon[(i + 1) % n]);
        (0..4).any(|k| segments_cross(a, b, corners[k], corners[(k + 1) % 4]))
    })
}

/// True when `p` is inside the triangle `a`, `b`, `c` (boundary included, any orientation).
fn point_in_triangle(p: egui::Pos2, a: egui::Pos2, b: egui::Pos2, c: egui::Pos2) -> bool {
    let (d1, d2, d3) = (orient(a, b, p), orient(b, c, p), orient(c, a, p));
    let negative = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let positive = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(negative && positive)
}

/// Triangles covering the polygon, as indices into `polygon` (ear clipping), so that a concave
/// lasso can be filled. Stops early on a self-intersecting outline.
pub fn triangulate(polygon: &[egui::Pos2]) -> Vec<[usize; 3]> {
    let n = polygon.len();
    if n < 3 {
        return vec![];
    }
    // Shoelace sum: ears must turn the same way as the whole outline.
    let turn = (0..n).map(|i| polygon[i].x * polygon[(i + 1) % n].y - polygon[(i + 1) % n].x * polygon[i].y).sum::<f32>().signum();
    let mut order: Vec<usize> = (0..n).collect();
    let mut out = Vec::with_capacity(n - 2);
    while order.len() > 3 {
        let m = order.len();
        let ear = (0..m).find(|&i| {
            let (a, b, c) = (order[(i + m - 1) % m], order[i], order[(i + 1) % m]);
            orient(polygon[a], polygon[b], polygon[c]) * turn > 0.0
                && order.iter().all(|&j| [a, b, c].contains(&j) || !point_in_triangle(polygon[j], polygon[a], polygon[b], polygon[c]))
        });
        let Some(i) = ear else { break };
        out.push([order[(i + m - 1) % m], order[i], order[(i + 1) % m]]);
        order.remove(i);
    }
    if order.len() == 3 {
        out.push([order[0], order[1], order[2]]);
    }
    out
}

/// Port label: colored by type, with the type in a tooltip.
fn port_label(ui: &mut egui::Ui, name: &str, type_: PortType, input: bool) {
    let text = egui::RichText::new(name).color(theme::TEXT);
    let _ = input;
    ui.add(egui::Label::new(text).sense(egui::Sense::hover())).on_hover_text(format!("{} ({})", name, theme::name_type(type_)));
}

/// Port look: filled disc of the type color, wire of the same color.
fn info_port(type_: PortType) -> PinInfo {
    let c = theme::color_port(type_);
    PinInfo::circle().with_fill(c).with_wire_color(c).with_stroke(Stroke::new(1.5 * SCALE_EDITOR, theme::BACKGROUND_NODE))
}

/// Text at width `width`, wrapped if needed.
fn text_fixed(ui: &mut egui::Ui, width: f32, text: egui::RichText) {
    ui.allocate_ui_with_layout(vec2(width, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
        ui.set_width(width);
        ui.add(egui::Label::new(text).wrap());
    });
}

/// Progress bar and time of an audio player: "0:12 / 3:45", the state in color.
fn bar_player(ui: &mut egui::Ui, width: f32, position: f32, duration: f32, plays: bool, k: f32) {
    let (area, _) = ui.allocate_exact_size(vec2(width, 16.0 * k), egui::Sense::hover());
    let p = ui.painter();
    let color = theme::color_category(theme::category("audio.player", ""));
    let track = egui::Rect::from_min_size(
        area.left_center() + vec2(0.0, -2.0 * k),
        vec2(width, 4.0 * k),
    );
    p.rect_filled(track, 2.0 * k, theme::BACKGROUND_HOLLOW);
    let part = if duration > 0.0 {
        (position / duration).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let filled = egui::Rect::from_min_size(track.min, vec2(width * part, track.height()));
    p.rect_filled(
        filled,
        2.0 * k,
        if plays {
            color
        } else {
            color.gamma_multiply(0.55)
        },
    );
    p.circle_filled(
        egui::pos2(track.min.x + width * part, track.center().y),
        4.0 * k,
        if plays {
            theme::TEXT_HEADER
        } else {
            theme::TEXT_SOFT
        },
    );
}

/// Texture preview in a frame the size of the thumbnail: the image keeps its proportions
/// (`aspect` = height / width) and the rest of the frame is dark.
fn frame_preview(ui: &mut egui::Ui, texture: Option<egui::TextureId>, aspect: Option<f32>, size: egui::Vec2, k: f32) {
    let (frame, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(frame, 4.0 * k, theme::BACKGROUND_HOLLOW);
    if let Some(t) = texture {
        let inside = frame.shrink(2.0 * k);
        let aspect = aspect.filter(|a| a.is_finite() && *a > 0.0).unwrap_or(inside.height() / inside.width());
        let (mut l, mut h) = (inside.width(), inside.width() * aspect);
        if h > inside.height() {
            h = inside.height();
            l = h / aspect;
        }
        let image = Rect::from_center_size(inside.center(), vec2(l, h));
        p.image(t, image, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
    }
    p.rect_stroke(frame, 4.0 * k, Stroke::new(k, theme::BORDER_NODE), egui::StrokeKind::Inside);
}

/// Badge of a parameter bound to a channel: the source and the current value.
fn badge_modulation(ui: &mut egui::Ui, width: f32, text: &str, value: &str, k: f32) {
    egui::Frame::new()
        .fill(theme::MODULATION.gamma_multiply(0.14))
        .stroke(Stroke::new(k, theme::MODULATION.gamma_multiply(0.55)))
        .corner_radius(egui::CornerRadius::same((4.0 * k) as u8))
        .inner_margin(egui::Margin::symmetric((5.0 * k) as i8, (2.0 * k) as i8))
        .show(ui, |ui| {
            let inside = width - 10.0 * k - 2.0 * k;
            ui.set_width(inside);
            ui.horizontal(|ui| {
                theme::icon_modulation(ui, theme::MODULATION);
                let font = egui::TextStyle::Monospace.resolve(ui.style());
                let l_value = if value.is_empty() {
                    0.0
                } else {
                    ui.fonts_mut(|f| f.layout_no_wrap(value.to_string(), font, theme::TEXT).size().x) + ui.spacing().item_spacing.x
                };
                // A single line: the source (truncated if needed, whole in a tooltip) then the value.
                let l_text = (ui.available_width() - l_value).max(10.0);
                ui.allocate_ui_with_layout(vec2(l_text, 0.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_width(l_text);
                    ui.add(egui::Label::new(egui::RichText::new(text).small().color(theme::MODULATION)).truncate()).on_hover_text(text);
                });
                if !value.is_empty() {
                    ui.label(egui::RichText::new(value).monospace().color(theme::TEXT));
                }
            });
        });
}

/// Red banner of a node in error: start of the message (details in a tooltip).
fn banner_error(ui: &mut egui::Ui, width: f32, error: &str, k: f32) {
    let short: String = error.lines().take(3).collect::<Vec<_>>().join("\n");
    egui::Frame::new()
        .fill(theme::ERROR.gamma_multiply(0.22))
        .stroke(Stroke::new(k, theme::ERROR))
        .corner_radius(egui::CornerRadius::same((4.0 * k) as u8))
        .inner_margin(egui::Margin::symmetric((5.0 * k) as i8, (3.0 * k) as i8))
        .show(ui, |ui| {
            ui.set_width(width - 10.0 * k - 2.0 * k);
            ui.label(egui::RichText::new(projekt_i18n::t!("node.badge.error")).strong().small().color(theme::ERROR_TEXT));
            ui.add(egui::Label::new(egui::RichText::new(short).small().color(theme::ERROR_TEXT)).wrap());
        });
}

impl View<'_> {
    fn attempt(&mut self, cmd: Command) {
        if let Err(e) = apply(self.history, cmd, None) {
            *self.message = Some(e);
        }
    }

    fn kind_of(&self, n: NodeId) -> Option<&'static projekt_graph::NodeKindDef> {
        let kind = &self.history.graph().node(n)?.kind;
        registry().get(kind)
    }

    /// Handle at the bottom right of a node: a drag resizes its body (one history entry per
    /// drag), a double-click restores the automatic size. `rect` is in the node layer frame.
    fn resize_handle(&mut self, id: NodeId, rect: Rect, ui: &mut egui::Ui) {
        let side = RESIZE_HANDLE * SCALE_EDITOR;
        let handle = Rect::from_min_size(rect.max - vec2(side, side), vec2(side, side));
        let response = ui
            .interact(handle, egui::Id::NULL.with(("node_resize", id.0)), egui::Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::ResizeNwSe)
            .on_hover_text(projekt_i18n::t!("node.resize.tooltip"));
        // Grip: two short diagonal lines in the corner.
        let grip = handle.shrink(side * 0.25);
        let stroke = Stroke::new(SCALE_EDITOR, theme::TEXT_SOFT);
        ui.painter().line_segment([grip.right_top(), grip.left_bottom()], stroke);
        ui.painter().line_segment([grip.right_center() + vec2(0.0, 2.0), grip.center_bottom()], stroke);
        if response.double_clicked() {
            self.attempt(Command::ResizeNode { node: id, size: None });
        } else if response.dragged() {
            // Screen points to graph units: the layer is drawn at the view scale, and the editor
            // works at SCALE_EDITOR times the graph.
            let zoom = ui.ctx().layer_transform_to_global(ui.layer_id()).map_or(1.0, |t| t.scaling);
            let d = response.drag_delta() / (zoom * SCALE_EDITOR);
            if let Some(cmd) = sync::command_resize(self.history.graph(), id, [d.x, d.y]) {
                let key = format!("resize:{}:{}", id.0, self.gesture);
                if let Err(e) = apply(self.history, cmd, Some(&key)) {
                    *self.message = Some(e);
                }
            }
        }
    }

    /// Content of a node body (preview, curves, modulations, error), stacked.
    fn body(&mut self, id: NodeId, ui: &mut egui::Ui) {
        let k = SCALE_EDITOR;
        // Body size: the node's own size if it was resized, the thumbnail size otherwise.
        let body = self.history.graph().node(id).map_or(Node::SIZE_DEFAULT, |n| n.body_size());
        let body = egui::vec2(body[0], body[1]) * k;
        // Fixed-width content: the node no longer depends on the length of a text.
        ui.set_width(body.x);
        if self.history.graph().is_component(id) {
            let g = self.history.graph();
            let inner_count = g.children(Some(id)).filter(|n| !component::is_port_kind(&n.kind)).count();
            let exposes = g.exposed_params(id).len();
            text_fixed(ui, body.x, egui::RichText::new(projekt_i18n::t!("node.badge.component_summary", nodes = inner_count, exposed = exposes)).small().color(theme::TEXT_SOFT));
            let tex = self.preview_component(id).and_then(|s| self.previews.thumbnail_id(s));
            let aspect = self.preview_component(id).and_then(|s| self.engine.size(s)).map(|(l, h)| h as f32 / l.max(1) as f32);
            frame_preview(ui, tex, aspect, body, k);
            return;
        }
        let curves = self.curves.series(id);
        if curves.is_empty() {
            if let Some(v) = self.engine.value(id) {
                ui.monospace(theme::format_value(v));
            }
        } else {
            curves::draw(ui, vec2(body.x, 46.0 * k), curves, self.time, k);
        }
        let wants_image = self
            .kind_of(id)
            .is_some_and(|k| k.outputs.iter().any(|p| p.type_ == PortType::Texture) || k.id == "output.screen");
        if wants_image {
            let aspect = self.engine.size(id).map(|(l, h)| h as f32 / l.max(1) as f32);
            frame_preview(ui, self.previews.thumbnail_id(id), aspect, body, k);
        }
        let kind = self.kind_of(id);
        if kind.is_some_and(|d| d.id == "audio.player") {
            let channel = |name: &str| {
                self.engine
                    .channels(id)
                    .iter()
                    .find(|(n, _)| n == name)
                    .map_or(0.0, |(_, v)| *v)
            };
            bar_player(
                ui,
                body.x,
                channel("position"),
                channel("duration"),
                channel("playing") > 0.5,
                k,
            );
            let (pos, dur) = (channel("position"), channel("duration"));
            let time = |s: f32| format!("{}:{:02}", (s as u32) / 60, (s as u32) % 60);
            text_fixed(
                ui,
                body.x,
                egui::RichText::new(format!(
                    "{} {} / {}",
                    if channel("playing") > 0.5 {
                        projekt_i18n::t!("node.badge.playing")
                    } else {
                        projekt_i18n::t!("node.badge.paused")
                    },
                    time(pos),
                    time(dur)
                ))
                .small()
                .color(theme::TEXT_SOFT),
            );
        }
        if let Some(i) = self.engine.info(id) {
            text_fixed(ui, body.x, egui::RichText::new(i).small().color(theme::TEXT_SOFT));
        }
        // Device source of an audio analysis: meter of the captured level, silence alert.
        if kind.is_some_and(|d| d.id == "audio.analysis")
            && self.history.graph().node(id).is_some_and(|n| !crate::audio_diagnostics::mode_file(n.params.get("source")))
            && !self.engine.channels(id).is_empty()
        {
            let level = self.engine.channels(id).iter().find(|(n, _)| n == "level").map_or(0.0, |(_, v)| *v);
            crate::audio_diagnostics::level_meter(ui, body.x, level, 6.0 * k);
            if self.silences.alert(id, Instant::now()) {
                let device = match self.history.graph().node(id).and_then(|n| n.params.get("device")) {
                    Some(ParamValue::Text(t)) => t.clone(),
                    _ => String::new(),
                };
                let message = crate::audio_diagnostics::message_alert(&device, crate::audio_diagnostics::ableton_detected(self.engine.ableton()));
                text_fixed(ui, body.x, egui::RichText::new(message).small().color(theme::WARNING));
            }
        }
        // Modulation badge: "param <- Source.channel" and animated current value.
        if let Some(n) = self.history.graph().node(id) {
            for (param, l) in &n.bindings {
                let value = self.engine.bound_value(id, param).map(crate::binding::text_value).unwrap_or_default();
                let text = crate::binding::summary(self.history.graph(), param, l);
                badge_modulation(ui, body.x, &text, &value, k);
            }
        }
        if let Some(e) = self.engine.warning(id) {
            text_fixed(ui, body.x, egui::RichText::new(projekt_i18n::t!("node.badge.warning", e = e)).small().color(theme::WARNING));
        }
        if let Some(e) = self.engine.error(id) {
            banner_error(ui, body.x, e, k);
        }
        if self.show_costs
            && let Some(d) = self.engine.gpu_cost(id)
        {
            let ms = d.as_secs_f32() * 1000.0;
            let part = crate::performance::part_budget(ms);
            ui.label(
                egui::RichText::new(projekt_i18n::t!("node.badge.gpu.label", time = crate::performance::text_ms(ms)))
                    .small()
                    .monospace()
                    .color(crate::performance::color_part(part)),
            )
            .on_hover_text(projekt_i18n::t!("node.badge.gpu.tooltip", percent = format!("{:.0}", part * 100.0)));
        }
    }

    /// Computed node shown by a component: the source of its first Texture output.
    fn preview_component(&self, c: NodeId) -> Option<NodeId> {
        component_preview(self.history.graph(), c)
    }
}

impl SnarlViewer<NodeId> for View<'_> {
    fn title(&mut self, node: &NodeId) -> String {
        self.history.graph().node(*node).map(|n| n.name.clone()).unwrap_or_else(|| "?".into())
    }

    fn show_header(&mut self, node: SNode, _inputs: &[InPin], _outputs: &[OutPin], ui: &mut egui::Ui, snarl: &mut Snarl<NodeId>) {
        let id = snarl[node];
        let is_component = self.history.graph().is_component(id);
        let title = self.title(&id);
        let name_test = self.titles.is_some().then(|| title.clone());
        // The header spans the whole node width (width known from the previous frame).
        let width = ui.available_width();
        if width.is_finite() && width > 0.0 && width < 4000.0 {
            ui.set_min_width(width);
        }
        if is_component {
            theme::icon_component(ui, theme::TEXT_HEADER);
        }
        let text = if is_component {
            egui::RichText::new(title).strong().color(theme::TEXT_HEADER)
        } else {
            egui::RichText::new(title).color(theme::TEXT_HEADER)
        };
        // Single-line title; a very long title is truncated rather than widening the node.
        let maximum = THUMBNAIL.x * SCALE_EDITOR * 1.4;
        let r = ui.scope(|ui| {
            ui.set_max_width(maximum);
            ui.add(egui::Label::new(text).sense(egui::Sense::hover()).truncate())
        });
        let r = r.inner;
        if let (Some(titles), Some(name)) = (self.titles.as_mut(), name_test) {
            // The response rectangle is in the node layer frame (editor zoom and framing): bring it
            // back to the screen frame, like the mouse positions.
            let screen = ui.ctx().layer_transform_to_global(r.layer_id).map_or(r.rect, |t| t * r.rect);
            titles.push((id, name, screen));
        }
        let r = match self.engine.error(id) {
            Some(e) => r.on_hover_text(egui::RichText::new(projekt_i18n::t!("node.badge.error_detail", e = e)).color(theme::ERROR_TEXT)),
            None => r,
        };
        if is_component {
            // The title does not capture clicks (otherwise Shift+click would not select the node):
            // the double-click is read from the mouse.
            let r = r.on_hover_text(projekt_i18n::t!("node.badge.enter_tooltip"));
            if r.hovered() && ui.ctx().input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary)) {
                *self.enter = Some(id);
            }
        }
    }

    fn node_frame(
        &mut self,
        default: egui::Frame,
        node: SNode,
        _inputs: &[InPin],
        _outputs: &[OutPin],
        snarl: &Snarl<NodeId>,
    ) -> egui::Frame {
        let id = snarl[node];
        let k = SCALE_EDITOR;
        let hovered = self.ctx.data(|d| d.get_temp::<Option<u64>>(key_hover(true))).flatten() == Some(id.0);
        if self.engine.error(id).is_some() {
            default.stroke(Stroke::new(2.0 * k, theme::ERROR)).fill(theme::ERROR_BACKGROUND)
        } else if self.highlighted.contains(&id) {
            default.stroke(Stroke::new(2.0 * k, theme::ACCENT))
        } else if hovered {
            default.stroke(Stroke::new(1.5 * k, theme::ACCENT.gamma_multiply(0.75)))
        } else {
            default
        }
    }

    fn header_frame(
        &mut self,
        default: egui::Frame,
        node: SNode,
        _inputs: &[InPin],
        _outputs: &[OutPin],
        snarl: &Snarl<NodeId>,
    ) -> egui::Frame {
        let id = snarl[node];
        if self.engine.error(id).is_some() {
            return default.fill(theme::ERROR);
        }
        let category = self.kind_of(id).map_or(theme::category("texture", ""), |d| theme::category(&d.id, &d.category));
        default.fill(theme::color_category(category))
    }

    fn has_on_hover_popup(&mut self, node: &NodeId) -> bool {
        self.engine.error(*node).is_some()
    }

    fn show_on_hover_popup(&mut self, node: SNode, _i: &[InPin], _o: &[OutPin], ui: &mut egui::Ui, snarl: &mut Snarl<NodeId>) {
        if let Some(e) = self.engine.error(snarl[node]) {
            ui.set_max_width(420.0);
            ui.label(egui::RichText::new(projekt_i18n::t!("node.badge.error_tooltip")).strong().color(theme::ERROR_TEXT));
            ui.add(egui::Label::new(egui::RichText::new(e).monospace()).wrap());
        }
    }

    fn final_node_rect(&mut self, node: SNode, rect: Rect, ui: &mut egui::Ui, snarl: &mut Snarl<NodeId>) {
        // Hover: the cursor is in the screen frame, the rectangle in the layer frame.
        let global = ui.ctx().layer_transform_to_global(ui.layer_id()).map_or(rect, |t| t * rect);
        let id = snarl[node];
        let cursor = ui.ctx().input(|i| i.pointer.hover_pos());
        if cursor.is_some_and(|p| global.contains(p)) {
            ui.ctx().data_mut(|d| d.insert_temp(key_hover(false), Some(id.0)));
            // A click anywhere on the node (and not on a window, menu or floating panel above it).
            let above = cursor.and_then(|p| ui.ctx().layer_id_at(p)).is_some_and(|l| l.order == egui::Order::Background);
            if above && ui.ctx().input(|i| i.pointer.primary_clicked()) {
                *self.clicked_node = Some(id);
            }
        }
        self.lasso.add_node(id, global);
        if self.has_body(&id) {
            self.resize_handle(id, rect, ui);
        }
        if let Some(frames) = self.frames.as_mut() {
            let name = self.history.graph().node(id).map(|n| n.name.clone()).unwrap_or_default();
            frames.push((id, name, global));
        }
    }

    fn inputs(&mut self, node: &NodeId) -> usize {
        self.history.graph().inputs_of(*node).len()
    }

    fn outputs(&mut self, node: &NodeId) -> usize {
        self.history.graph().outputs_of(*node).len()
    }

    fn show_input(&mut self, pin: &InPin, ui: &mut egui::Ui, snarl: &mut Snarl<NodeId>) -> impl egui_snarl::ui::SnarlPin + 'static {
        let def = self.history.graph().inputs_of(snarl[pin.id.node]).into_iter().nth(pin.id.input);
        match def {
            Some(p) => {
                let name = if p.optional { projekt_i18n::t!("editor.port.optional", name = p.name) } else { p.name.clone() };
                port_label(ui, &name, p.type_, true);
                info_port(p.type_)
            }
            None => PinInfo::circle(),
        }
    }

    fn show_output(&mut self, pin: &OutPin, ui: &mut egui::Ui, snarl: &mut Snarl<NodeId>) -> impl egui_snarl::ui::SnarlPin + 'static {
        let def = self.history.graph().outputs_of(snarl[pin.id.node]).into_iter().nth(pin.id.output);
        match def {
            Some(p) => {
                port_label(ui, &p.name, p.type_, false);
                info_port(p.type_)
            }
            None => PinInfo::circle(),
        }
    }

    fn has_body(&mut self, node: &NodeId) -> bool {
        self.kind_of(*node).is_some_and(|k| {
            k.outputs.iter().any(|p| p.type_ == PortType::Texture) || k.id == "output.screen" || k.outputs.iter().any(|p| p.type_ == PortType::Channels)
        }) || self.history.graph().is_component(*node)
            || self.engine.error(*node).is_some()
            || self.history.graph().node(*node).is_some_and(|n| !n.bindings.is_empty())
    }

    fn show_body(&mut self, node: SNode, _inputs: &[InPin], _outputs: &[OutPin], ui: &mut egui::Ui, snarl: &mut Snarl<NodeId>) {
        // The body is laid out left to right by egui-snarl: stack its content.
        let id = snarl[node];
        ui.vertical(|ui| self.body(id, ui));
    }

    fn has_node_menu(&mut self, _node: &NodeId) -> bool {
        true
    }

    fn show_node_menu(&mut self, node: SNode, _i: &[InPin], _o: &[OutPin], ui: &mut egui::Ui, snarl: &mut Snarl<NodeId>) {
        theme::menu_padding(ui);
        let id = snarl[node];
        let kind = self
            .history
            .graph()
            .node(id)
            .map(|n| n.kind.clone())
            .unwrap_or_default();
        let a_texture = registry()
            .get(&kind)
            .is_some_and(|k| k.outputs.iter().any(|p| p.type_ == PortType::Texture));
        let item = |ui: &mut egui::Ui,
                    text: String,
                    help: String,
                    requests: &mut Vec<Request>,
                    d: Vec<Request>| {
            if ui.button(text).on_hover_text(help).clicked() {
                requests.extend(d);
                ui.close();
            }
        };
        if self.history.graph().is_component(id) {
            if ui
                .button(projekt_i18n::t!("node.menu.enter.label"))
                .on_hover_text(projekt_i18n::t!("node.menu.enter.tooltip"))
                .clicked()
            {
                *self.enter = Some(id);
                ui.close();
            }
            if ui
                .button(projekt_i18n::t!("node.menu.ungroup.label"))
                .on_hover_text(projekt_i18n::t!("node.menu.ungroup.tooltip"))
                .clicked()
            {
                self.attempt(Command::Ungroup { component: id });
                ui.close();
            }
            ui.separator();
        }
        if kind == "output.screen" {
            item(
                ui,
                projekt_i18n::t!("node.menu.output_toggle.label"),
                projekt_i18n::t!("node.menu.output_toggle.tooltip"),
                self.requests,
                vec![Request::ToggleOutput(id)],
            );
            item(
                ui,
                projekt_i18n::t!("node.menu.fullscreen.label"),
                projekt_i18n::t!("node.menu.fullscreen.tooltip"),
                self.requests,
                vec![Request::FullscreenOutput(id)],
            );
            ui.separator();
        }
        if kind == "audio.player" {
            item(
                ui,
                projekt_i18n::t!("node.menu.play_pause.label"),
                projekt_i18n::t!("node.menu.play_pause.tooltip"),
                self.requests,
                vec![Request::PlayerPlayback(id)],
            );
            item(
                ui,
                projekt_i18n::t!("node.menu.restart.label"),
                projekt_i18n::t!("node.menu.restart.tooltip"),
                self.requests,
                vec![Request::PlayerStart(id)],
            );
            ui.separator();
        }
        item(
            ui,
            projekt_i18n::t!("menu.edit.copy"),
            projekt_i18n::t!("node.menu.copy.tooltip"),
            self.requests,
            vec![Request::Select(id), Request::Copy],
        );
        item(
            ui,
            projekt_i18n::t!("menu.edit.cut"),
            projekt_i18n::t!("node.menu.cut.tooltip"),
            self.requests,
            vec![Request::Select(id), Request::Cut],
        );
        item(
            ui,
            projekt_i18n::t!("node.menu.duplicate.label"),
            projekt_i18n::t!("node.menu.duplicate.tooltip"),
            self.requests,
            vec![Request::Select(id), Request::Duplicate],
        );
        item(
            ui,
            projekt_i18n::t!("node.menu.group.label"),
            projekt_i18n::t!("node.menu.group.tooltip"),
            self.requests,
            vec![Request::Select(id), Request::Group],
        );
        ui.separator();
        if a_texture {
            let pinned = self.pinned.contains(&id);
            item(
                ui,
                if pinned { projekt_i18n::t!("node.menu.unpin_preview") } else { projekt_i18n::t!("node.menu.pin_preview.label") },
                projekt_i18n::t!("node.menu.pin_preview.tooltip"),
                self.requests,
                vec![Request::Pin(id)],
            );
        }
        item(
            ui,
            projekt_i18n::t!("node.menu.frame_node.label"),
            projekt_i18n::t!("node.menu.frame_node.tooltip"),
            self.requests,
            vec![Request::Frame(id)],
        );
        if ui
            .button(projekt_i18n::t!("node.menu.unlink_all.label"))
            .on_hover_text(projekt_i18n::t!("node.menu.unlink_all.tooltip"))
            .clicked()
        {
            let links: Vec<_> = self
                .history
                .graph()
                .links()
                .filter(|l| l.to.node == id)
                .cloned()
                .collect();
            self.attempt(Command::Batch(
                links.iter().map(sync::command_unlink).collect(),
            ));
            ui.close();
        }
        ui.separator();
        if ui
            .button(egui::RichText::new(projekt_i18n::t!("node.menu.delete.label")).color(theme::ERROR_TEXT))
            .on_hover_text(projekt_i18n::t!("node.menu.delete.tooltip"))
            .clicked()
        {
            self.attempt(Command::RemoveNode { node: id });
            ui.close();
        }
    }

    fn connect(&mut self, from: &OutPin, to: &InPin, snarl: &mut Snarl<NodeId>) {
        let (a, b) = (snarl[from.id.node], snarl[to.id.node]);
        let g = self.history.graph();
        let (Some(po), Some(pi)) = (sync::name_output(g, a, from.id.output), sync::name_input(g, b, to.id.input)) else {
            return;
        };
        // A wire picked up from a connected pin is removed by the editor: the drop deletes it too.
        let dropped = sync::command_dropped(g, snarl, &[from.id], &[to.id]);
        let cmd = sync::command_connect(g, (a, &po), (b, &pi));
        let cmd = match dropped {
            Some(d) => Command::Batch(vec![d, cmd]),
            None => cmd,
        };
        self.attempt(cmd);
    }

    fn disconnect(&mut self, from: &OutPin, to: &InPin, snarl: &mut Snarl<NodeId>) {
        let (a, b) = (snarl[from.id.node], snarl[to.id.node]);
        let g = self.history.graph();
        let (Some(po), Some(pi)) = (sync::name_output(g, a, from.id.output), sync::name_input(g, b, to.id.input)) else {
            return;
        };
        // Right click on a wire: egui-snarl unlinks it right away; open the wire menu instead.
        let (right_click, pos) = self.ctx.input(|i| {
            (
                i.pointer.button_clicked(egui::PointerButton::Secondary),
                i.pointer.interact_pos(),
            )
        });
        if right_click && let Some(pos) = pos {
            self.requests.push(Request::Fil {
                of: (a, po),
                to: (b, pi),
                pos,
            });
            return;
        }
        self.attempt(Command::Disconnect {
            from: (a, po),
            to: (b, pi),
        });
    }

    fn drop_inputs(&mut self, pin: &InPin, snarl: &mut Snarl<NodeId>) {
        let n = snarl[pin.id.node];
        if let Some(port) = sync::name_input(self.history.graph(), n, pin.id.input) {
            let cmd = sync::command_clear_input(self.history.graph(), n, &port);
            self.attempt(cmd);
        }
    }

    fn drop_outputs(&mut self, pin: &OutPin, snarl: &mut Snarl<NodeId>) {
        let n = snarl[pin.id.node];
        if let Some(port) = sync::name_output(self.history.graph(), n, pin.id.output) {
            let cmd = sync::command_clear_output(self.history.graph(), n, &port);
            self.attempt(cmd);
        }
    }

    /// A dragged wire is released in empty space: the wires the editor picked up are deleted.
    fn has_dropped_wire_menu(&mut self, src_pins: AnyPins, snarl: &mut Snarl<NodeId>) -> bool {
        let g = self.history.graph();
        let dropped = match src_pins {
            AnyPins::Out(outs) => sync::command_dropped(g, snarl, outs, &[]),
            AnyPins::In(ins) => sync::command_dropped(g, snarl, &[], ins),
        };
        if let Some(cmd) = dropped {
            self.attempt(cmd);
        }
        false
    }

    fn current_transform(&mut self, to_global: &mut TSTransform, snarl: &mut Snarl<NodeId>) {
        // Editor wires back in line with the graph, once per frame. While a pointer gesture is in
        // flight (or released this frame, before the drop is read), the wires it picked up stay out:
        // the drop deletes them from the graph, a cancelled gesture brings them back.
        let gesture = self.ctx.input(|i| i.pointer.primary_down() || i.pointer.primary_released());
        if !gesture {
            let ids = sync::snarl_ids(snarl);
            sync::sync_wires(self.history.graph(), snarl, &ids);
        }
        // The editor works at scale SCALE_EDITOR: talk to it in its frame and expose to the
        // application the view in the graph frame.
        let k = SCALE_EDITOR;
        // A lasso holds the view still: the drag selects nodes instead of panning.
        if let Some(held) = self.lasso.held_view() {
            *to_global = TSTransform::new(held.translation, held.scaling / k);
        }
        // Hover: the frame that ends becomes "previous" (read for the outline), the next one
        // restarts from zero; hovered nodes fill it in `final_node_rect`.
        self.ctx.data_mut(|d| {
            let current = d.get_temp::<Option<u64>>(key_hover(false)).flatten();
            d.insert_temp(key_hover(true), current);
            d.insert_temp::<Option<u64>>(key_hover(false), None);
        });
        let wanted = TSTransform::new(to_global.translation, to_global.scaling * k);
        let (input_zoom, dt) = self.ctx.input(|i| (i.zoom_delta() != 1.0 || i.smooth_scroll_delta != vec2(0.0, 0.0), i.stable_dt));
        let view = self.animation.advance(wanted, self.target.take(), input_zoom, dt);
        *self.transform = view;
        *to_global = TSTransform::new(view.translation, view.scaling / k);
    }
}

#[cfg(test)]
mod tests_animation {
    use super::*;

    fn pos(t: TSTransform, p: egui::Pos2) -> egui::Pos2 {
        t * p
    }

    #[test]
    fn first_view_is_accepted_as_is() {
        let mut a = AnimationView::default();
        let v = TSTransform::new(vec2(10.0, 20.0), 1.0);
        assert_eq!(a.advance(v, None, false, 0.016), v);
        assert!(!a.in_progress());
    }

    #[test]
    fn wheel_zoom_is_animated_and_keeps_the_point_under_the_cursor() {
        let mut a = AnimationView::default();
        let start = TSTransform::new(vec2(100.0, 50.0), 1.0);
        a.advance(start, None, false, 0.016);
        // Zoom x2 around the cursor (400, 300), as the egui scene does.
        let cursor = egui::pos2(400.0, 300.0);
        let under = start.inverse() * cursor;
        let wanted = start * TSTransform::from_translation(under.to_vec2()) * TSTransform::from_scaling(2.0) * TSTransform::from_translation(-under.to_vec2());
        let first = a.advance(wanted, None, true, 0.016);
        assert!(a.in_progress(), "the zoom is animated");
        assert!(first.scaling > 1.0 && first.scaling < 2.0, "the displayed view is on its way: {}", first.scaling);
        // The graph point under the cursor stays under the cursor during the whole animation.
        assert!((pos(first, under) - cursor).length() < 0.05);
        let mut current = first;
        for _ in 0..200 {
            current = a.advance(current, None, false, 0.016);
            assert!((pos(current, under) - cursor).length() < 0.05);
        }
        assert!(!a.in_progress());
        assert!((current.scaling - 2.0).abs() < 1e-3);
    }

    #[test]
    fn successive_notches_add_up_and_zoom_stays_bounded() {
        let mut a = AnimationView::default();
        let mut view = TSTransform::new(vec2(0.0, 0.0), 1.0);
        a.advance(view, None, false, 0.016);
        let cursor = egui::pos2(300.0, 200.0);
        for _ in 0..30 {
            let under = view.inverse() * cursor;
            let wanted = view * TSTransform::from_translation(under.to_vec2()) * TSTransform::from_scaling(1.5) * TSTransform::from_translation(-under.to_vec2());
            view = a.advance(wanted, None, true, 0.016);
            assert!(view.scaling <= ZOOM_MAX + 1e-3);
        }
        for _ in 0..300 {
            view = a.advance(view, None, false, 0.016);
        }
        assert!((view.scaling - ZOOM_MAX).abs() < 1e-3, "{}", view.scaling);
    }

    #[test]
    fn forced_framing_is_animated_to_the_clamped_target() {
        let mut a = AnimationView::default();
        let start = TSTransform::new(vec2(0.0, 0.0), 1.0);
        a.advance(start, None, false, 0.016);
        let target = TSTransform::new(vec2(200.0, 100.0), 0.01);
        let mut current = a.advance(start, Some(target), false, 0.016);
        assert!(a.in_progress());
        for _ in 0..400 {
            current = a.advance(current, None, false, 0.016);
        }
        assert!((current.scaling - ZOOM_MIN).abs() < 1e-3);
        assert!(!a.in_progress());
    }

    #[test]
    fn dragging_is_not_delayed() {
        let mut a = AnimationView::default();
        let start = TSTransform::new(vec2(0.0, 0.0), 1.0);
        a.advance(start, None, false, 0.016);
        let drag = TSTransform::new(vec2(30.0, -10.0), 1.0);
        assert_eq!(a.advance(drag, None, false, 0.016), drag);
    }
}

#[cfg(test)]
mod tests_lasso {
    use super::*;
    use egui::{Pos2, pos2};

    fn square(x0: f32, y0: f32, x1: f32, y1: f32) -> Rect {
        Rect::from_min_max(pos2(x0, y0), pos2(x1, y1))
    }

    /// A "U" opened at the top: its notch (x in 4..6, y < 6) is outside.
    fn u_shape() -> Vec<Pos2> {
        vec![pos2(0.0, 0.0), pos2(4.0, 0.0), pos2(4.0, 6.0), pos2(6.0, 6.0), pos2(6.0, 0.0), pos2(10.0, 0.0), pos2(10.0, 10.0), pos2(0.0, 10.0)]
    }

    #[test]
    fn point_inside_and_outside_a_square() {
        let sq = [pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(10.0, 10.0), pos2(0.0, 10.0)];
        assert!(point_in_polygon(pos2(5.0, 5.0), &sq));
        assert!(!point_in_polygon(pos2(12.0, 5.0), &sq));
        assert!(!point_in_polygon(pos2(-1.0, -1.0), &sq));
    }

    #[test]
    fn concave_notch_is_outside() {
        let u = u_shape();
        assert!(point_in_polygon(pos2(2.0, 8.0), &u));
        assert!(!point_in_polygon(pos2(5.0, 3.0), &u), "inside the notch of the U");
    }

    #[test]
    fn degenerate_polygon_contains_nothing() {
        assert!(!point_in_polygon(pos2(0.0, 0.0), &[pos2(0.0, 0.0), pos2(1.0, 1.0)]));
    }

    #[test]
    fn node_inside_the_lasso_is_touched() {
        let sq = [pos2(0.0, 0.0), pos2(100.0, 0.0), pos2(100.0, 100.0), pos2(0.0, 100.0)];
        assert!(rect_touches_polygon(square(10.0, 10.0, 20.0, 20.0), &sq));
    }

    #[test]
    fn lasso_inside_a_node_touches_it() {
        let sq = [pos2(12.0, 12.0), pos2(14.0, 12.0), pos2(14.0, 14.0), pos2(12.0, 14.0)];
        assert!(rect_touches_polygon(square(10.0, 10.0, 20.0, 20.0), &sq));
    }

    #[test]
    fn node_crossed_by_an_edge_is_touched() {
        // Long thin lasso crossing the rectangle: no vertex and no corner lies inside the other.
        let thin = [pos2(-5.0, 4.0), pos2(20.0, 4.0), pos2(20.0, 6.0), pos2(-5.0, 6.0)];
        assert!(rect_touches_polygon(square(0.0, 0.0, 10.0, 10.0), &thin));
    }

    #[test]
    fn node_out_of_reach_is_not_touched() {
        let sq = [pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(10.0, 10.0), pos2(0.0, 10.0)];
        assert!(!rect_touches_polygon(square(20.0, 20.0, 30.0, 30.0), &sq));
        // Inside the bounding box of the U, but in its notch.
        assert!(!rect_touches_polygon(square(4.5, 1.0, 5.5, 2.0), &u_shape()));
    }

    #[test]
    fn touched_nodes_are_those_of_the_lasso() {
        let a = NodeId(1);
        let b = NodeId(2);
        let nodes = [(a, square(0.0, 0.0, 10.0, 10.0)), (b, square(50.0, 50.0, 60.0, 60.0))];
        let lasso = [pos2(-1.0, -1.0), pos2(20.0, -1.0), pos2(20.0, 20.0), pos2(-1.0, 20.0)];
        assert_eq!(touched(&nodes, &lasso), vec![a]);
    }

    #[test]
    fn modes_replace_add_and_remove() {
        let (a, b, c) = (NodeId(1), NodeId(2), NodeId(3));
        assert_eq!(LassoMode::from_keys(false, false), LassoMode::Replace);
        assert_eq!(LassoMode::from_keys(true, false), LassoMode::Add);
        assert_eq!(LassoMode::from_keys(false, true), LassoMode::Remove);
        assert_eq!(LassoMode::Replace.apply(&[a], &[b]), vec![b]);
        assert_eq!(LassoMode::Add.apply(&[a, b], &[b, c]), vec![a, b, c]);
        assert_eq!(LassoMode::Remove.apply(&[a, b], &[b, c]), vec![a]);
    }

    #[test]
    fn triangulation_covers_the_concave_outline() {
        let u = u_shape();
        let triangles = triangulate(&u);
        assert_eq!(triangles.len(), u.len() - 2);
        let area = |[a, b, c]: [usize; 3]| orient(u[a], u[b], u[c]).abs() / 2.0;
        let covered: f32 = triangles.iter().map(|t| area(*t)).sum();
        // Area of the U: 10 * 10 - 2 * 6 (the notch) = 88.
        assert!((covered - 88.0).abs() < 1e-3, "covered {covered}");
    }
}
