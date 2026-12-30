//! Node display in egui-snarl. Every user action is translated into a `Command` applied by the
//! `History`: the viewer never touches the graph directly (nor the `Snarl`, which is resynchronized
//! from the graph on the next frame).

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::time::Instant;

use egui::{Color32, Rect, Stroke, Vec2, emath::TSTransform, vec2};
use egui_snarl::ui::{AnyPins, PinInfo, SnarlViewer};
use egui_snarl::{InPin, NodeId as SNode, OutPin, Snarl};
use projekt_engine::Engine;
use projekt_graph::{Command, History, Node, NodeId, ParamValue, PortRef, PortType, component, registry};

use crate::previews::{Previews, fit_preview, preview_height};
use crate::curves::{self, ChannelHistory};
use crate::sync::{self, SCALE_EDITOR, apply};
use crate::theme;

pub use crate::theme::color_port;

pub const THUMBNAIL: egui::Vec2 = egui::vec2(168.0, 94.5);
/// Height of the mini curves of a node with channels, in graph units.
const CURVE_HEIGHT: f32 = 46.0;
/// Smallest height of a preview in a node with a user size, in graph units.
const PREVIEW_MIN: f32 = 24.0;
/// Change of the measured rest of a node body (points) that is taken into account: smaller
/// changes are noise and neither update the preview nor request a repaint.
const REST_TOLERANCE: f32 = 1.0;

/// What a fixed-size node does with the height its rest of body measured on this frame, given
/// the height kept from before (`None` the first time) and whether the previous frame asked for
/// a repaint for this node. Returns the height to keep (`Some` if it changed by more than
/// [`REST_TOLERANCE`]) and whether to request a repaint. A repaint is never asked twice in a row:
/// a change that keeps going waits one frame, so two frames cannot ping-pong. An idle node
/// (unchanged height) asks for nothing.
fn rest_change(previous: Option<f32>, asked: bool, rest: f32) -> (Option<f32>, bool) {
    let changed = previous.is_none_or(|p| (p - rest).abs() > REST_TOLERANCE);
    if !changed {
        return (None, false);
    }
    (Some(rest), !asked)
}

/// Computed node shown by a component: the source of its first Texture output. A replicator
/// shows its merged output, a node of the flattened view (see `Graph::expanded`).
pub fn component_preview(g: &projekt_graph::Graph, c: NodeId) -> Option<NodeId> {
    let g = if g.is_replicator(c) { g.expanded() } else { g };
    let p = g.outputs_of(c).into_iter().find(|p| p.type_ == PortType::Texture)?;
    let s = g.component_port(c, &p.name, false)?;
    g.effective_source(&PortRef { node: s, port: component::PORT_INNER_OUTPUT.into() })
}

/// Margin around the editor area (graph units) within which a node is still built: pins, shadow
/// and selection outline stick out of the node rectangle.
const CULL_MARGIN: f32 = 40.0;

/// Port of a node as the editor shows it.
struct Port {
    label: String,
    type_: PortType,
}

#[derive(Default)]
struct Ports {
    inputs: Vec<Port>,
    outputs: Vec<Port>,
}

/// Sizes a node had the last time it was built: off screen, it takes exactly that room without
/// building its content, so its frame, its pins and its wires do not move.
#[derive(Default)]
struct Measured {
    /// Hash of what decides the sizes (see [`View::content_key`]), taken when the node was last
    /// built off screen (`None`: built on screen).
    key: Option<u64>,
    /// Node frame, relative to the node position. Set once the whole node has been measured.
    frame: Option<Rect>,
    header: Vec2,
    /// Title label: offset in the header and size (test helper).
    title: (Vec2, Vec2),
    inputs: Vec<Vec2>,
    outputs: Vec<Vec2>,
    body: Vec2,
}

/// Badge of a driven parameter: what drives it under its name.
struct Badge {
    /// Key of the parameter, or of its component.
    key: String,
    /// "Source.channel", or the text of the expression.
    source: String,
    expression: bool,
}

/// What the editor keeps from one frame to the next, to not redo it for each node.
#[derive(Default)]
pub struct NodeCache {
    /// Graph revision and language the ports and binding texts were built with.
    built_for: Option<(u64, &'static str)>,
    ports: HashMap<NodeId, Rc<Ports>>,
    /// Badge of each binding and each expression of a node.
    drivers: HashMap<NodeId, Rc<[Badge]>>,
    measured: HashMap<NodeId, Measured>,
    /// Editor area in the frame of the node layer, this frame.
    area: Option<Rect>,
    /// The node being built is off screen: only its room is taken.
    culled: bool,
    /// A pointer gesture may have removed wires from the editor.
    wires_dirty: bool,
}

impl NodeCache {
    /// Forgets what was built from another state of the graph. The measures stay: each one is
    /// checked against its own content.
    fn begin_frame(&mut self, graph: &projekt_graph::Graph) {
        let current = (graph.revision(), projekt_i18n::language());
        if self.built_for != Some(current) {
            self.built_for = Some(current);
            self.ports.clear();
            self.drivers.clear();
            self.measured.retain(|n, _| graph.node(*n).is_some());
            self.wires_dirty = true;
        }
    }

    fn ports(&mut self, graph: &projekt_graph::Graph, id: NodeId) -> Rc<Ports> {
        let ports = self.ports.entry(id).or_insert_with(|| {
            let inputs = graph.inputs_of(id).into_iter().map(|p| Port {
                label: if p.optional { projekt_i18n::t!("editor.port.optional", name = p.name) } else { p.name },
                type_: p.type_,
            });
            let outputs = graph.outputs_of(id).into_iter().map(|p| Port { label: p.name, type_: p.type_ });
            Rc::new(Ports { inputs: inputs.collect(), outputs: outputs.collect() })
        });
        ports.clone()
    }

    fn drivers(&mut self, graph: &projekt_graph::Graph, id: NodeId) -> Rc<[Badge]> {
        let badges = self.drivers.entry(id).or_insert_with(|| {
            let Some(n) = graph.node(id) else { return Rc::new([]) };
            let bindings = n.bindings.iter().map(|(key, l)| Badge { key: key.clone(), source: crate::binding::source_channel(graph, l), expression: false });
            // On one line, whatever the line breaks of the formula.
            let expressions = n.expressions.iter().map(|(key, e)| Badge {
                key: key.clone(),
                source: e.text.split_whitespace().collect::<Vec<_>>().join(" "),
                expression: true,
            });
            bindings.chain(expressions).collect()
        });
        badges.clone()
    }

    /// Measures being taken for a node built this frame (`None` for a culled one).
    fn measuring(&mut self, id: NodeId) -> Option<&mut Measured> {
        if self.culled { None } else { self.measured.get_mut(&id) }
    }
}

/// egui-snarl starts the header and each input row with an empty room (drag space, pin spacing,
/// both nil here), followed by the item spacing: taken back, so that the title and the input
/// labels start at the card margin, aligned with the body (preview, costs).
fn cancel_lead_spacing(ui: &mut egui::Ui) {
    ui.add_space(-ui.spacing().item_spacing.x);
}

/// Takes the room `size` in a node part, from the side its layout starts on.
fn take_room(ui: &mut egui::Ui, size: Vec2) {
    let used = ui.min_rect();
    let left = if ui.layout().prefer_right_to_left() { used.right() - size.x } else { used.left() };
    ui.expand_to_include_rect(Rect::from_min_size(egui::pos2(left, used.top()), size));
}

fn record(sizes: &mut Vec<Vec2>, index: usize, size: Vec2) {
    if sizes.len() <= index {
        sizes.resize(index + 1, Vec2::ZERO);
    }
    sizes[index] = size;
}

/// Editor zoom range (screen pixels per graph unit).
pub const ZOOM_MIN: f32 = 0.2;
pub const ZOOM_MAX: f32 = 3.0;
/// Step of the background grid (graph units): a multiple of the spacing scale.
const GRID_STEP: f32 = 5.0 * theme::SPACE_M;
/// Width of a wire (graph units).
const WIRE_WIDTH: f32 = theme::STROKE_STRONG;
/// Mouse wheel zoom sensitivity (egui: 1/200 by default).
pub const SPEED_WHEEL: f32 = 1.0 / 350.0;
/// Animated zoom speed: share of the path covered per second (exponential).
const SPEED_ZOOM: f32 = 16.0;

/// Editor style: crisp text at every zoom (the style is drawn at the maximum scale then the scene
/// is scaled down: see [`SCALE_EDITOR`]), zoom range, and look (cards with rounded corners and
/// shadow, ports on the edge, curved wires, discreet grid). Values are given at scale 1:
/// egui-snarl scales them up itself.
pub fn style_editor() -> egui_snarl::ui::SnarlStyle {
    use egui::CornerRadius;
    use egui_snarl::ui::{BackgroundPattern, Grid, NodeLayout, PinPlacement, SelectionStyle, WireStyle};
    let mut style = egui_snarl::ui::SnarlStyle::new();
    style.crisp_magnified_text = Some(true);
    style.min_scale = Some(ZOOM_MIN);
    style.max_scale = Some(ZOOM_MAX);
    // Stacked: header, inputs, body (preview) then outputs. Narrow: the node width is that of its
    // content, and nodes no longer overlap.
    style.node_layout = Some(NodeLayout::sandwich());
    style.pin_placement = Some(PinPlacement::Edge);
    style.pin_size = Some(theme::NODE_PIN);
    style.pin_stroke = Some(Stroke::new(theme::STROKE_ACCENT, theme::BACKGROUND_NODE));
    style.wire_width = Some(WIRE_WIDTH);
    style.wire_style = Some(WireStyle::Bezier3);
    style.wire_smoothness = Some(1.0);
    style.header_drag_space = Some(vec2(0.0, 0.0));
    style.collapsible = Some(false);
    style.node_frame = Some(
        egui::Frame::new()
            .inner_margin(theme::NODE_MARGIN)
            .fill(theme::BACKGROUND_NODE)
            .stroke(Stroke::new(theme::STROKE, theme::BORDER_NODE))
            .corner_radius(CornerRadius::same(theme::NODE_RADIUS))
            .shadow(theme::NODE_SHADOW),
    );
    style.header_frame = Some(
        // egui-snarl grows the header around the node content by this margin: the band stays
        // NODE_HEADER_INSET inside the card on the top and the sides, its corners concentric.
        egui::Frame::new()
            .inner_margin(theme::NODE_HEADER_MARGIN)
            .corner_radius(CornerRadius::same(theme::NODE_HEADER_RADIUS))
            .fill(theme::color_category(theme::category("texture", ""))),
    );
    // egui-snarl's own selection (not used by Projekt's, which outlines the card): same look.
    style.select_style = Some(SelectionStyle {
        margin: theme::margin(theme::SPACE_2XS),
        rounding: CornerRadius::same(theme::NODE_RADIUS + theme::SPACE_2XS as u8),
        fill: Color32::TRANSPARENT,
        stroke: Stroke::new(theme::NODE_STROKE_SELECTED, theme::ACCENT),
    });
    style.bg_frame = Some(egui::Frame::new().fill(theme::BACKGROUND_EDITOR));
    style.bg_pattern = Some(BackgroundPattern::Grid(Grid::new(vec2(GRID_STEP, GRID_STEP), 0.0)));
    style.bg_pattern_stroke = Some(Stroke::new(theme::STROKE, theme::GRID));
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

/// Share of the editor area the framed content may fill (the rest is an even margin around it).
const FRAMING_FILL: f32 = 0.9;
/// Highest zoom of a framing: a single small node is not blown up.
const FRAMING_MAX: f32 = 1.5;

/// View (graph to screen) that frames the box `min..max` (graph units) in `area`. Everything fits,
/// at a zoom between [`ZOOM_MIN`] and [`FRAMING_MAX`]. `readable` (opening a project or a
/// component): the zoom never goes below [`theme::ZOOM_READABLE`], so the node texts can be read;
/// along an axis where the content then no longer fits, the view shows its start (left, top)
/// instead of its middle.
pub fn framing(area: Rect, min: [f32; 2], max: [f32; 2], readable: bool) -> TSTransform {
    let size = vec2((max[0] - min[0]).max(1.0), (max[1] - min[1]).max(1.0));
    let fit = (area.width() * FRAMING_FILL / size.x).min(area.height() * FRAMING_FILL / size.y);
    let floor = if readable { theme::ZOOM_READABLE } else { ZOOM_MIN };
    let scale = fit.clamp(floor, FRAMING_MAX);
    let margin = area.size() * (1.0 - FRAMING_FILL) / 2.0;
    let axis = |i: usize| {
        let (lo, hi, a_min, a_size) = (min[i], max[i], area.min[i], area.size()[i]);
        if readable && (hi - lo) * scale > a_size - 2.0 * margin[i] {
            a_min + margin[i] - lo * scale
        } else {
            a_min + a_size / 2.0 - (lo + hi) / 2.0 * scale
        }
    };
    TSTransform::new(vec2(axis(0), axis(1)), scale)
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
    let r = ui.add(egui::TextEdit::singleline(&mut search.text).margin(crate::theme::FIELD_MARGIN).hint_text(projekt_i18n::t!("editor.search.hint")).desired_width(theme::SEARCH_POPUP_WIDTH));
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
        .max_height(theme::SEARCH_LIST_HEIGHT)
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
                // Full-width row, like the tree and the selection list: the chosen entry is
                // highlighted across the whole popup, not only under its label.
                let (rep, rect) = theme::list_row(ui, chosen, egui::Sense::click());
                let dot = rect.left() + theme::SPACE_M + theme::LIST_DOT / 2.0;
                ui.painter().circle_filled(egui::pos2(dot, rect.center().y), theme::LIST_DOT / 2.0, color);
                // Category on the right (results of a query), the label takes the room left.
                let mut text_rect = rect;
                if !by_category {
                    let galley = ui.painter().layout_no_wrap(def.category.clone(), egui::FontId::proportional(theme::TEXT_SMALL), theme::TEXT_SOFT);
                    let x = rect.right() - theme::SPACE_M - galley.size().x;
                    ui.painter().galley(egui::pos2(x, rect.center().y - galley.size().y / 2.0), galley, theme::TEXT_SOFT);
                    // `list_text` stops SPACE_M before the right edge: the label ends SPACE_S
                    // before the category.
                    text_rect.max.x = x - theme::SPACE_S + theme::SPACE_M;
                }
                let x = rect.left() + theme::SPACE_M + theme::LIST_DOT + theme::SPACE_S;
                let rep = if theme::list_text(ui, text_rect, x, &def.label, theme::TEXT) { rep.on_hover_text(&def.label) } else { rep };
                if chosen && keyboard {
                    rep.scroll_to_me(None);
                }
                if rep.clicked() {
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
    /// Multi-projector assistant on a texture node.
    Projectors(NodeId),
    PlayerPlayback(NodeId),
    PlayerStart(NodeId),
    /// Code button of a node header: opens the code window of the node.
    OpenCode(NodeId),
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
    /// Editor area on screen: nodes outside it are not built.
    pub area: Rect,
    /// Kept between frames.
    pub cache: &'a mut NodeCache,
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

/// Pointer travel (screen pixels) that turns a right press into a selection rather than a click.
const SELECT_DRAG: f32 = 4.0;

/// Rectangular selection on the empty graph: a right drag draws an axis-aligned rectangle (screen
/// frame) and, on release, the nodes it intersects are selected. A plain right click does nothing.
/// While the gesture lasts the view is held still, so the drag does not pan the graph.
#[derive(Default)]
pub struct Lasso {
    /// Where the right button went down on the graph, while the gesture is pending.
    press: Option<egui::Pos2>,
    /// Opposite corner of the rectangle to `press`, once the drag has started (none before).
    corner: Option<egui::Pos2>,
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

    /// Nodes recorded on the last frame.
    #[cfg(test)]
    pub(crate) fn nodes(&self) -> &[(NodeId, Rect)] {
        &self.nodes
    }

    /// Records a node displayed this frame, at its screen rectangle `rect`.
    pub fn add_node(&mut self, id: NodeId, rect: Rect) {
        self.nodes.push((id, rect));
    }

    /// Node displayed at the screen point `p`, the one drawn last (on top) if several overlap.
    pub fn node_at(&self, p: egui::Pos2) -> Option<NodeId> {
        self.nodes.iter().rev().find(|(_, r)| r.contains(p)).map(|(id, _)| *id)
    }

    /// View to keep while a gesture lasts (`None` outside a gesture).
    pub fn held_view(&self) -> Option<TSTransform> {
        self.view
    }

    /// Follows the secondary button over the editor `area` (screen), `view` being the current view.
    /// Returns the selection change when the rectangle is released: `None` for a click, a cancelled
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
            self.corner = None;
            self.view = Some(view);
        }
        let origin = self.press?;
        if !down {
            let result = self.corner.map(|corner| {
                let hit = touched(&self.nodes, Rect::from_two_pos(origin, corner));
                (LassoMode::from_keys(shift, command), hit)
            });
            self.reset();
            return result;
        }
        let p = pointer?;
        match self.corner {
            Some(_) => self.corner = Some(p),
            None if p.distance(origin) >= SELECT_DRAG => {
                // A drag that starts on a node belongs to the node, not to the selection.
                if self.nodes.iter().any(|(_, r)| r.contains(origin)) {
                    self.reset();
                } else {
                    self.corner = Some(p);
                }
            }
            None => {}
        }
        None
    }

    fn reset(&mut self) {
        self.press = None;
        self.corner = None;
        self.view = None;
    }

    /// Draws the selection rectangle: a translucent fill and an outline in the accent colour.
    pub fn paint(&self, painter: &egui::Painter) {
        let (Some(origin), Some(corner)) = (self.press, self.corner) else {
            return;
        };
        let rect = Rect::from_two_pos(origin, corner);
        let c = theme::ACCENT;
        let fill = Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 48);
        painter.rect_filled(rect, 0.0, fill);
        painter.rect_stroke(rect, 0.0, Stroke::new(1.5, theme::ACCENT), egui::StrokeKind::Inside);
    }
}

/// Nodes whose rectangle intersects the selection rectangle `selection` (screen frame).
pub fn touched(nodes: &[(NodeId, Rect)], selection: Rect) -> Vec<NodeId> {
    nodes.iter().filter(|(_, r)| r.intersects(selection)).map(|(n, _)| *n).collect()
}

/// Port label: colored by type, with the type in a tooltip.
fn port_label(ui: &mut egui::Ui, name: &str, type_: PortType, is_input: bool) {
    let text = egui::RichText::new(name).color(theme::TEXT);
    let r = ui.add(egui::Label::new(text).sense(egui::Sense::hover()));
    hover_text(r, || {
        let mut lines = vec![format!("{} ({})", name, theme::name_type(type_))];
        lines.extend(crate::convert::converter_lines(type_, is_input));
        lines.join("\n")
    });
}

/// Id and side of the port a wire is being dragged from, with its type: kept in the context
/// because egui-snarl does not publish its drag state.
#[derive(Clone, Copy)]
struct WireOrigin {
    widget: egui::Id,
    /// The wire starts from an output (it looks for an input).
    from_output: bool,
    type_: PortType,
}

fn wire_origin_id() -> egui::Id {
    egui::Id::NULL.with("projekt_wire_origin")
}

/// Channels output a wire is being dragged from, kept so the parameters panel can take the drop
/// (the editor only reports a drop over its own area).
#[derive(Clone, Debug, PartialEq)]
pub struct ChannelDrag {
    pub node: NodeId,
    pub port: String,
}

fn channel_drag_id() -> egui::Id {
    egui::Id::NULL.with("projekt_channel_drag")
}

/// Channels output being dragged (kept until [`end_channel_drag`], also on the release frame).
pub fn channel_drag(ctx: &egui::Context) -> Option<ChannelDrag> {
    ctx.data(|d| d.get_temp::<ChannelDrag>(channel_drag_id()))
}

pub fn end_channel_drag(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<ChannelDrag>(channel_drag_id()));
}

/// Port look while a wire is dragged: the ports that would accept it stay lit, the others fade.
/// `pin` is the id the pin widget will get; `is_output` the side of the port shown.
fn info_port_dragging(ui: &egui::Ui, type_: PortType, is_output: bool) -> PinInfo {
    let ctx = ui.ctx();
    let widget = ui.next_auto_id();
    let dragged = ctx.dragged_id().filter(|_| ctx.input(|i| i.pointer.primary_down() && !i.modifiers.command));
    let Some(dragged) = dragged else { return info_port(type_) };
    if dragged == widget {
        ctx.data_mut(|d| d.insert_temp(wire_origin_id(), WireOrigin { widget, from_output: is_output, type_ }));
        return info_port(type_);
    }
    match ctx.data(|d| d.get_temp::<WireOrigin>(wire_origin_id())) {
        Some(o) if o.widget == dragged => {
            if o.from_output == is_output {
                // Same side as the origin: the wire cannot end here.
                return info_port(type_);
            }
            let (from, to) = if o.from_output { (o.type_, type_) } else { (type_, o.type_) };
            if crate::convert::accepts(from, to) {
                let mut info = info_port(type_);
                info.stroke = Some(Stroke::new(theme::STROKE_STRONG * SCALE_EDITOR, theme::TEXT));
                info
            } else {
                let c = theme::color_port(type_).gamma_multiply(0.25);
                PinInfo::circle().with_fill(c).with_wire_color(c).with_stroke(Stroke::new(theme::STROKE_ACCENT * SCALE_EDITOR, theme::BACKGROUND_NODE.gamma_multiply(0.5)))
            }
        }
        _ => info_port(type_),
    }
}

/// Like `Response::on_hover_text`, the text being built only while the tooltip is shown.
fn hover_text(response: egui::Response, text: impl FnOnce() -> String) -> egui::Response {
    response.on_hover_ui(|ui| {
        ui.set_max_width(ui.spacing().tooltip_width);
        ui.label(text());
    })
}

/// Port look: filled disc of the type color, wire of the same color.
fn info_port(type_: PortType) -> PinInfo {
    let c = theme::color_port(type_);
    PinInfo::circle().with_fill(c).with_wire_color(c).with_stroke(Stroke::new(theme::STROKE_ACCENT * SCALE_EDITOR, theme::BACKGROUND_NODE))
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
    let (area, _) = ui.allocate_exact_size(vec2(width, theme::SPACE_XL * k), egui::Sense::hover());
    let p = ui.painter();
    let color = theme::color_category(theme::category("audio.player", ""));
    let track = egui::Rect::from_min_size(
        area.left_center() + vec2(0.0, -theme::SPACE_2XS * k),
        vec2(width, theme::SPACE_XS * k),
    );
    p.rect_filled(track, theme::SPACE_2XS * k, theme::BACKGROUND_HOLLOW);
    let part = if duration > 0.0 {
        (position / duration).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let filled = egui::Rect::from_min_size(track.min, vec2(width * part, track.height()));
    p.rect_filled(
        filled,
        theme::SPACE_2XS * k,
        if plays {
            color
        } else {
            color.gamma_multiply(0.55)
        },
    );
    p.circle_filled(
        egui::pos2(track.min.x + width * part, track.center().y),
        theme::SPACE_XS * k,
        if plays {
            theme::TEXT_HEADER
        } else {
            theme::TEXT_SOFT
        },
    );
}

/// Texture preview in a frame of `size`: the image keeps its proportions (`aspect` = height /
/// width), centred, and the rest of the frame is dark.
fn frame_preview(ui: &mut egui::Ui, texture: Option<egui::TextureId>, aspect: Option<f32>, size: egui::Vec2, k: f32) {
    let (frame, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter();
    // One surface: the recessed fill, no outline (the node card already draws one).
    let radius = theme::RADIUS_SMALL as f32 * k;
    p.rect_filled(frame, radius, theme::BACKGROUND_HOLLOW);
    if let Some(t) = texture {
        let image = fit_preview(frame, aspect);
        p.add(egui::epaint::RectShape::filled(image, radius, Color32::WHITE).with_texture(t, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0))));
    }
}

/// Most lines of the source of a modulation badge.
const BADGE_ROWS: usize = 2;

/// Badge of a parameter bound to a channel ("param <- Source.channel"): the parameter and its
/// current value on the first line, the source under them on the whole width (at most
/// [`BADGE_ROWS`] lines, then "…" with the whole text in a tooltip). A tinted fill without
/// outline: the node card is the only framed surface.
fn badge_modulation(ui: &mut egui::Ui, width: f32, badge: &Badge, value: &str, k: f32) {
    let padding = theme::margin_xy(theme::SPACE_S * k, theme::SPACE_XS * k);
    let (param, source) = (badge.key.as_str(), badge.source.as_str());
    egui::Frame::new()
        .fill(theme::MODULATION.gamma_multiply(0.14))
        .corner_radius(egui::CornerRadius::same(theme::RADIUS_SMALL * k as u8))
        .inner_margin(padding)
        .show(ui, |ui| {
            let inside = width - padding.sum().x;
            ui.set_width(inside);
            ui.spacing_mut().item_spacing.y = theme::SPACE_2XS * k;
            ui.horizontal(|ui| {
                if badge.expression {
                    ui.label(egui::RichText::new(egui_phosphor::regular::FUNCTION).color(theme::MODULATION));
                } else {
                    theme::icon_modulation(ui, theme::MODULATION);
                }
                // The value keeps its room at the right end; the parameter takes the rest.
                let font = egui::TextStyle::Monospace.resolve(ui.style());
                let l_value = if value.is_empty() { 0.0 } else { ui.fonts_mut(|f| f.layout_no_wrap(value.to_string(), font, theme::TEXT).size().x) };
                let l_param = (ui.available_width() - l_value - ui.spacing().item_spacing.x).max(0.0);
                let row = ui.text_style_height(&egui::TextStyle::Body);
                ui.allocate_ui_with_layout(vec2(l_param, row), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_width(l_param);
                    ui.add(egui::Label::new(egui::RichText::new(param).color(theme::MODULATION)).truncate());
                });
                if !value.is_empty() {
                    ui.label(egui::RichText::new(value).monospace().color(theme::TEXT));
                }
            });
            if !source.is_empty() {
                let small = egui::TextStyle::Small.resolve(ui.style());
                let mut job = egui::text::LayoutJob::single_section(source.to_owned(), egui::TextFormat::simple(small, theme::MODULATION));
                job.wrap = egui::text::TextWrapping { max_width: inside, max_rows: BADGE_ROWS, break_anywhere: false, overflow_character: Some('…') };
                let galley = ui.fonts_mut(|f| f.layout_job(job));
                let elided = galley.elided;
                let (place, response) = ui.allocate_exact_size(vec2(inside, galley.size().y), egui::Sense::hover());
                ui.painter().galley(place.min, galley, theme::MODULATION);
                if elided {
                    response.on_hover_text(source);
                }
            }
        });
}

/// Banner of a node in error: start of the message (details in a tooltip). A tinted fill without
/// outline and without an "Error" title: the red header and outline of the card already say it.
fn banner_error(ui: &mut egui::Ui, width: f32, error: &str, k: f32) {
    let short: String = error.lines().take(3).collect::<Vec<_>>().join("\n");
    let padding = theme::margin_xy(theme::SPACE_S * k, theme::SPACE_XS * k);
    egui::Frame::new()
        .fill(theme::ERROR.gamma_multiply(0.22))
        .corner_radius(egui::CornerRadius::same(theme::RADIUS_SMALL * k as u8))
        .inner_margin(padding)
        .show(ui, |ui| {
            ui.set_width(width - padding.sum().x);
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
        let side = theme::NODE_GRIP * SCALE_EDITOR;
        let handle = Rect::from_min_size(rect.max - vec2(side, side), vec2(side, side));
        let response = ui
            .interact(handle, egui::Id::NULL.with(("node_resize", id.0)), egui::Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::ResizeNwSe);
        let response = hover_text(response, || projekt_i18n::t!("node.resize.tooltip"));
        // Grip: two short diagonal lines in the corner, only while the node is hovered (at rest the
        // corner stays clean and never mixes with the last output pin).
        let hovered = self.ctx.data(|d| d.get_temp::<Option<u64>>(key_hover(false))).flatten() == Some(id.0);
        if hovered || response.hovered() || response.dragged() {
            let grip = handle.shrink(side * 0.25);
            let stroke = Stroke::new(theme::STROKE * SCALE_EDITOR, theme::TEXT_SOFT);
            ui.painter().line_segment([grip.right_top(), grip.left_bottom()], stroke);
            ui.painter().line_segment([grip.right_center(), grip.center_bottom()], stroke);
        }
        if response.double_clicked() {
            self.attempt(Command::ResizeNode { node: id, size: None });
        } else if response.dragged() {
            // Editor units to graph units: egui already gives the drag delta in the node layer
            // frame (the view zoom is undone), and the editor works at SCALE_EDITOR times the graph.
            let d = response.drag_delta() / SCALE_EDITOR;
            if let Err(e) = sync::apply_resize(self.history, id, [d.x, d.y], self.gesture) {
                *self.message = Some(e);
            }
        }
    }

    /// Key of the height the rest of a node body took on the previous frame.
    fn body_rest_key(id: NodeId) -> egui::Id {
        egui::Id::NULL.with(("node_body_rest", id.0))
    }

    /// Content of a node body (preview, curves, modulations, error), stacked. A node with a user
    /// size fills it: its preview takes the height the rest of the body leaves.
    fn body(&mut self, id: NodeId, ui: &mut egui::Ui) {
        let k = SCALE_EDITOR;
        let node = self.history.graph().node(id);
        let fixed = node.is_some_and(|n| n.size.is_some());
        // Body size: the node's own size if it was resized, the thumbnail size otherwise.
        let body = node.map_or(Node::SIZE_DEFAULT, |n| n.body_size());
        let body = egui::vec2(body[0], body[1]) * k;
        // Fixed-width content: the node no longer depends on the length of a text.
        ui.set_width(body.x);
        let component = self.history.graph().is_component(id) || self.history.graph().is_replicator(id);
        if self.history.graph().is_replicator(id) {
            let g = self.history.graph();
            let template = g.replicator_template(id).and_then(|t| g.node(t)).map_or_else(|| projekt_i18n::t!("node.component.replicator.template.none"), |t| t.name.clone());
            text_fixed(ui, body.x, egui::RichText::new(projekt_i18n::t!("node.badge.replicator_summary", copies = g.replicator_copies(id), template = template)).small().color(theme::TEXT_SOFT));
        } else if component {
            let g = self.history.graph();
            let inner_count = g.children(Some(id)).filter(|n| !component::is_port_kind(&n.kind)).count();
            let exposes = g.exposed_params(id).len();
            // Singular and plural forms are separate keys, in every language.
            let nodes = if inner_count == 1 { projekt_i18n::t!("node.badge.nodes_one", count = inner_count) } else { projekt_i18n::t!("node.badge.nodes_other", count = inner_count) };
            let exposed = if exposes == 1 { projekt_i18n::t!("node.badge.exposed_one", count = exposes) } else { projekt_i18n::t!("node.badge.exposed_other", count = exposes) };
            text_fixed(ui, body.x, egui::RichText::new(projekt_i18n::t!("node.badge.component_summary", nodes = nodes, exposed = exposed)).small().color(theme::TEXT_SOFT));
        } else {
            let curves = self.curves.series(id);
            if curves.is_empty() {
                if let Some(v) = self.engine.value(id) {
                    ui.monospace(theme::format_value(v));
                }
            } else {
                curves::draw(ui, vec2(body.x, CURVE_HEIGHT * k), curves, self.time, k);
            }
        }
        // A component shows the preview of its inner node, a texture or an output its own.
        let aspect = |(l, h): (u32, u32)| h as f32 / l.max(1) as f32;
        let preview = if component {
            let source = self.preview_component(id);
            Some((source.and_then(|s| self.previews.thumbnail_id(s)), source.and_then(|s| self.engine.size(s)).map(aspect)))
        } else if self.kind_of(id).is_some_and(|d| d.outputs.iter().any(|p| p.type_ == PortType::Texture) || d.id == "output.screen") {
            Some((self.previews.thumbnail_id(id), self.engine.size(id).map(aspect)))
        } else {
            None
        };
        // Height reserved for the preview: with a user size, what the rest of the body leaves.
        let mut reserved = 0.0;
        if let Some((texture, aspect)) = preview {
            reserved = if fixed {
                let rest = ui.ctx().data(|d| d.get_temp::<f32>(Self::body_rest_key(id))).unwrap_or(0.0);
                // Never below the image fitted to the body width: a node whose height leaves no
                // room (many modulation badges) grows instead of squashing its preview.
                let fitted = body.x * aspect.unwrap_or(9.0 / 16.0);
                preview_height(body.y, rest, PREVIEW_MIN * k).max(fitted)
            } else {
                body.y
            };
            frame_preview(ui, texture, aspect, vec2(body.x, reserved), k);
        }
        if !component {
            self.body_details(id, body.x, ui);
        }
        if fixed {
            // The rest of the body, measured now, sizes the preview of the next frame.
            let rest = (ui.min_rect().height() - reserved).max(0.0);
            let key = Self::body_rest_key(id);
            let asked_key = Self::body_rest_asked_key(id);
            let ctx = ui.ctx().clone();
            let previous = ctx.data(|d| d.get_temp::<f32>(key));
            let asked = ctx.data(|d| d.get_temp::<bool>(asked_key)).unwrap_or(false);
            let (keep, repaint) = rest_change(previous, asked, rest);
            if let Some(rest) = keep {
                ctx.data_mut(|d| d.insert_temp(key, rest));
            }
            if repaint || asked {
                ctx.data_mut(|d| d.insert_temp(asked_key, repaint));
            }
            if repaint {
                ctx.request_repaint();
            }
        }
    }

    /// Key of whether the previous frame asked for a repaint because of the rest of the body.
    fn body_rest_asked_key(id: NodeId) -> egui::Id {
        egui::Id::NULL.with(("node_body_rest_asked", id.0))
    }

    /// Content of a node body below its preview: audio player, info, analysis, modulations,
    /// warning, error and costs, all `width` wide.
    fn body_details(&mut self, id: NodeId, width: f32, ui: &mut egui::Ui) {
        let k = SCALE_EDITOR;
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
                width,
                channel("position"),
                channel("duration"),
                channel("playing") > 0.5,
                k,
            );
            let (pos, dur) = (channel("position"), channel("duration"));
            let time = |s: f32| format!("{}:{:02}", (s as u32) / 60, (s as u32) % 60);
            text_fixed(
                ui,
                width,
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
            text_fixed(ui, width, egui::RichText::new(i).small().color(theme::TEXT_SOFT));
        }
        // Device source of an audio analysis: meter of the captured level, silence alert.
        if kind.is_some_and(|d| d.id == "audio.analysis")
            && self.history.graph().node(id).is_some_and(|n| !crate::audio_diagnostics::mode_file(n.params.get("source")))
            && !self.engine.channels(id).is_empty()
        {
            let level = self.engine.channels(id).iter().find(|(n, _)| n == "level").map_or(0.0, |(_, v)| *v);
            crate::audio_diagnostics::level_meter(ui, width, level, theme::SPACE_S * k);
            if self.silences.alert(id, Instant::now()) {
                let device = match self.history.graph().node(id).and_then(|n| n.params.get("device")) {
                    Some(ParamValue::Text(t)) => t.clone(),
                    _ => String::new(),
                };
                let message = crate::audio_diagnostics::message_alert(&device, crate::audio_diagnostics::ableton_detected(self.engine.ableton()));
                text_fixed(ui, width, egui::RichText::new(message).small().color(theme::WARNING));
            }
        }
        // Modulation badge: parameter, animated current value, and what drives it.
        for badge in self.cache.drivers(self.history.graph(), id).iter() {
            let value = if badge.expression { crate::binding::computed_text(self.engine, id, &badge.key) } else { crate::binding::bound_text(self.engine, id, &badge.key) };
            badge_modulation(ui, width, badge, &value.unwrap_or_default(), k);
        }
        if let Some(e) = self.engine.warning(id) {
            text_fixed(ui, width, egui::RichText::new(projekt_i18n::t!("node.badge.warning", e = e)).small().color(theme::WARNING));
        }
        if let Some(e) = self.engine.error(id) {
            banner_error(ui, width, e, k);
        }
        if self.show_costs
            && let Some(d) = self.engine.gpu_cost(id)
        {
            let ms = d.as_secs_f32() * 1000.0;
            let part = crate::performance::part_budget(ms);
            let r = ui.label(
                egui::RichText::new(projekt_i18n::t!("node.badge.gpu.label", time = crate::performance::text_ms(ms)))
                    .small()
                    .monospace()
                    .color(crate::performance::color_part(part)),
            );
            hover_text(r, || projekt_i18n::t!("node.badge.gpu.tooltip", percent = format!("{:.0}", part * 100.0)));
        }
    }

    /// Hash of everything the sizes of a node depend on. Values that change at every frame
    /// without moving anything (parameters, curves, bound values) are left out.
    fn content_key(&mut self, id: NodeId) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let ports = self.cache.ports(self.history.graph(), id);
        for p in &ports.inputs {
            p.label.hash(&mut h);
        }
        ports.inputs.len().hash(&mut h);
        for p in &ports.outputs {
            p.label.hash(&mut h);
        }
        for badge in self.cache.drivers(self.history.graph(), id).iter() {
            (&badge.key, &badge.source, badge.expression).hash(&mut h);
        }
        if let Some(n) = self.history.graph().node(id) {
            n.name.hash(&mut h);
            n.size.map(|s| s.map(f32::to_bits)).hash(&mut h);
        }
        for text in [self.engine.error(id), self.engine.warning(id)] {
            text.map(str::len).hash(&mut h);
        }
        self.engine.info(id).map(|t| t.len()).hash(&mut h);
        self.engine.value(id).is_some().hash(&mut h);
        self.engine.size(id).hash(&mut h);
        self.engine.channels(id).is_empty().hash(&mut h);
        self.curves.series(id).len().hash(&mut h);
        (self.show_costs && self.engine.gpu_cost(id).is_some()).hash(&mut h);
        self.silences.alert(id, Instant::now()).hash(&mut h);
        self.ctx.pixels_per_point().to_bits().hash(&mut h);
        h.finish()
    }

    /// Decides, before a node is built, whether it is culled. A node leaving the screen is built
    /// once more to take its measures with the hash of its content, then culled as long as that
    /// content stays the same. Nodes on screen are not hashed.
    fn cull(&mut self, id: NodeId, position: egui::Pos2) {
        let frame = self.cache.measured.get(&id).and_then(|m| m.frame);
        let off_screen = self
            .cache
            .area
            .zip(frame)
            .is_some_and(|(a, f)| !a.expand(CULL_MARGIN * SCALE_EDITOR).intersects(f.translate(position.to_vec2())));
        let key = off_screen.then(|| self.content_key(id));
        let measured = self.cache.measured.entry(id).or_default();
        self.cache.culled = key.is_some() && measured.key == key;
        if !self.cache.culled {
            measured.key = key;
            measured.frame = None;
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
        cancel_lead_spacing(ui);
        if self.cache.culled {
            let origin = ui.min_rect().min;
            let (size, (offset, title)) = self.cache.measured.get(&id).map_or_else(Default::default, |m| (m.header, m.title));
            take_room(ui, size);
            if self.titles.is_some() {
                let name = self.title(&id);
                let rect = Rect::from_min_size(origin + offset, title);
                let screen = ui.ctx().layer_transform_to_global(ui.layer_id()).map_or(rect, |t| t * rect);
                if let Some(titles) = self.titles.as_mut() {
                    titles.push((id, name, screen));
                }
            }
            return;
        }
        let is_component = self.history.graph().is_component(id);
        let title = self.title(&id);
        let name_test = self.titles.is_some().then(|| title.clone());
        // The header spans the whole node width. A node with a body takes the width of its body
        // (its own size once resized): the previous frame width would only ever grow, so a node
        // shrunk after being enlarged would keep its widest frame. Other nodes take the width
        // known from the previous frame (their ports rows).
        let width = if self.has_body(&id) {
            let body = self.history.graph().node(id).map_or(Node::SIZE_DEFAULT, |n| n.body_size());
            body[0] * SCALE_EDITOR
        } else {
            ui.available_width()
        };
        if width.is_finite() && width > 0.0 && width < 4000.0 {
            ui.set_min_width(width);
        }
        if is_component {
            theme::icon_component(ui, theme::TEXT_HEADER);
        }
        let has_code = self.history.graph().node(id).is_some_and(|n| crate::code_window::language_of(&n.kind).is_some());
        let text = if is_component {
            egui::RichText::new(title).strong().color(theme::TEXT_HEADER)
        } else {
            egui::RichText::new(title).color(theme::TEXT_HEADER)
        };
        // Single-line title; a very long title is truncated rather than widening the node.
        // A node with a body has the width of its body: the title stops before its end, leaving
        // room for the code icon, so neither the banner nor the icon spill out of the node.
        let icon_room = if has_code { ui.text_style_height(&egui::TextStyle::Body) + ui.spacing().item_spacing.x } else { 0.0 };
        let maximum = if self.has_body(&id) { (width - icon_room).max(10.0) } else { THUMBNAIL.x * SCALE_EDITOR * 1.4 };
        let r = ui.scope(|ui| {
            ui.set_max_width(maximum);
            ui.add(egui::Label::new(text).sense(egui::Sense::hover()).truncate())
        });
        let r = r.inner;
        if has_code {
            // Frameless icon at the title size (the node layer is drawn at SCALE_EDITOR, a fixed
            // icon size would be tiny), at the right end of the header, centred on the title's line.
            // Painted by hand in an exact square: a button widget would impose its minimum height
            // and make this header taller than the others.
            let font = egui::TextStyle::Body.resolve(ui.style());
            let side = r.rect.height();
            let right = ui.min_rect().right().max(r.rect.right() + side);
            let place = Rect::from_center_size(egui::pos2(right - side / 2.0, r.rect.center().y), vec2(side, side));
            let button = ui.interact(place, ui.scope_id().with(("open_code", id.0)), egui::Sense::click());
            let color = if button.hovered() { Color32::WHITE } else { theme::TEXT_HEADER };
            if button.hovered() {
                ui.painter().rect_filled(place.expand(side * 0.1), side * 0.2, Color32::from_black_alpha(40));
            }
            ui.painter().text(place.center(), egui::Align2::CENTER_CENTER, egui_phosphor::regular::CODE, font, color);
            if button.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(projekt_i18n::t!("panel.code.header_tooltip")).clicked() {
                self.requests.push(Request::OpenCode(id));
            }
        }
        if let (Some(titles), Some(name)) = (self.titles.as_mut(), name_test) {
            // The response rectangle is in the node layer frame (editor zoom and framing): bring it
            // back to the screen frame, like the mouse positions.
            let screen = ui.ctx().layer_transform_to_global(r.layer_id).map_or(r.rect, |t| t * r.rect);
            titles.push((id, name, screen));
        }
        let (used, label) = (ui.min_rect(), r.rect);
        if let Some(m) = self.cache.measuring(id) {
            m.header = used.size();
            m.title = (label.min - used.min, label.size());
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
        // First call of egui-snarl for a node it draws.
        let position = snarl.get_node_info(node).map_or(egui::Pos2::ZERO, |n| n.pos);
        self.cull(id, position);
        let hovered = self.ctx.data(|d| d.get_temp::<Option<u64>>(key_hover(true))).flatten() == Some(id.0);
        // A strong outline takes its extra width from the inner margin: the frame keeps its size
        // and the content does not move when the node is selected.
        let strong = |frame: egui::Frame, color: Color32| {
            let extra = (theme::NODE_STROKE_SELECTED * k - frame.stroke.width).round().max(0.0) as i8;
            let m = frame.inner_margin;
            let inner = egui::Margin { left: m.left - extra, right: m.right - extra, top: m.top - extra, bottom: m.bottom - extra };
            frame.inner_margin(inner).stroke(Stroke::new(frame.stroke.width + extra as f32, color))
        };
        let frame = if self.engine.error(id).is_some() {
            strong(default, theme::ERROR).fill(theme::ERROR_BACKGROUND)
        } else if self.highlighted.contains(&id) {
            strong(default, theme::ACCENT)
        } else if hovered {
            default.stroke(Stroke::new(default.stroke.width, theme::ACCENT.gamma_multiply(0.6)))
        } else {
            default
        };
        if self.cache.culled {
            // Same margins (the stroke width counts), nothing painted.
            let width = frame.stroke.width;
            return frame.fill(Color32::TRANSPARENT).stroke(Stroke::new(width, Color32::TRANSPARENT)).shadow(egui::Shadow::NONE);
        }
        frame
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
        if self.cache.culled {
            return default.fill(Color32::TRANSPARENT);
        }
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
        let position = snarl.get_node_info(node).map_or(egui::Pos2::ZERO, |n| n.pos);
        if let Some(m) = self.cache.measuring(id) {
            m.frame = Some(rect.translate(-position.to_vec2()));
        }
        if !self.cache.culled && self.has_body(&id) {
            self.resize_handle(id, rect, ui);
        }
        if let Some(frames) = self.frames.as_mut() {
            let name = self.history.graph().node(id).map(|n| n.name.clone()).unwrap_or_default();
            frames.push((id, name, global));
        }
    }

    fn inputs(&mut self, node: &NodeId) -> usize {
        self.cache.ports(self.history.graph(), *node).inputs.len()
    }

    fn outputs(&mut self, node: &NodeId) -> usize {
        self.cache.ports(self.history.graph(), *node).outputs.len()
    }

    fn show_input(&mut self, pin: &InPin, ui: &mut egui::Ui, snarl: &mut Snarl<NodeId>) -> impl egui_snarl::ui::SnarlPin + 'static {
        let (id, index) = (snarl[pin.id.node], pin.id.input);
        let ports = self.cache.ports(self.history.graph(), id);
        let Some(p) = ports.inputs.get(index) else { return PinInfo::circle() };
        cancel_lead_spacing(ui);
        if self.cache.culled {
            take_room(ui, self.cache.measured.get(&id).and_then(|m| m.inputs.get(index)).copied().unwrap_or_default());
            // The id the label takes: the pin keeps the same one, even during a drag.
            ui.skip_ahead_auto_ids(1);
        } else {
            port_label(ui, &p.label, p.type_, true);
            let size = ui.min_rect().size();
            if let Some(m) = self.cache.measuring(id) {
                record(&mut m.inputs, index, size);
            }
        }
        info_port_dragging(ui, p.type_, false)
    }

    fn show_output(&mut self, pin: &OutPin, ui: &mut egui::Ui, snarl: &mut Snarl<NodeId>) -> impl egui_snarl::ui::SnarlPin + 'static {
        let (id, index) = (snarl[pin.id.node], pin.id.output);
        let ports = self.cache.ports(self.history.graph(), id);
        let Some(p) = ports.outputs.get(index) else { return PinInfo::circle() };
        if self.cache.culled {
            take_room(ui, self.cache.measured.get(&id).and_then(|m| m.outputs.get(index)).copied().unwrap_or_default());
            ui.skip_ahead_auto_ids(1);
        } else {
            port_label(ui, &p.label, p.type_, false);
            let size = ui.min_rect().size();
            if let Some(m) = self.cache.measuring(id) {
                record(&mut m.outputs, index, size);
            }
        }
        if p.type_ == PortType::Channels {
            let ctx = ui.ctx();
            let widget = ui.next_auto_id();
            if ctx.dragged_id() == Some(widget) && ctx.input(|i| i.pointer.primary_down() && !i.modifiers.command) {
                ctx.data_mut(|d| d.insert_temp(channel_drag_id(), ChannelDrag { node: id, port: p.label.clone() }));
            }
        }
        info_port_dragging(ui, p.type_, true)
    }

    fn has_body(&mut self, node: &NodeId) -> bool {
        self.kind_of(*node).is_some_and(|k| {
            k.outputs.iter().any(|p| p.type_ == PortType::Texture) || k.id == "output.screen" || k.outputs.iter().any(|p| p.type_ == PortType::Channels)
        }) || self.history.graph().is_component(*node)
            || self.history.graph().is_replicator(*node)
            || self.engine.error(*node).is_some()
            || self.history.graph().node(*node).is_some_and(|n| !n.bindings.is_empty() || !n.expressions.is_empty())
    }

    fn show_body(&mut self, node: SNode, _inputs: &[InPin], _outputs: &[OutPin], ui: &mut egui::Ui, snarl: &mut Snarl<NodeId>) {
        // The body is laid out left to right by egui-snarl: stack its content.
        let id = snarl[node];
        if self.cache.culled {
            take_room(ui, self.cache.measured.get(&id).map_or(Vec2::ZERO, |m| m.body));
            return;
        }
        ui.vertical(|ui| self.body(id, ui));
        let size = ui.min_rect().size();
        if let Some(m) = self.cache.measuring(id) {
            m.body = size;
        }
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
            item(
                ui,
                projekt_i18n::t!("node.menu.projectors.label"),
                projekt_i18n::t!("node.menu.projectors.tooltip"),
                self.requests,
                vec![Request::Projectors(id)],
            );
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
        // A wire picked up from a connected pin is removed by the editor: the drop deletes it too.
        if let Err(e) = sync::rewire(self.history, snarl, from.id, to.id) {
            *self.message = Some(e);
        }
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
        self.cache.begin_frame(self.history.graph());
        // Editor wires back in line with the graph, after a gesture or a graph change. While a
        // pointer gesture is in flight (or released this frame, before the drop is read), the wires it picked up stay out:
        // the drop deletes them from the graph, a cancelled gesture brings them back.
        let gesture = self.ctx.input(|i| i.pointer.primary_down() || i.pointer.primary_released());
        if gesture {
            self.cache.wires_dirty = true;
        } else if std::mem::take(&mut self.cache.wires_dirty) {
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
        self.cache.area = (self.area.is_positive() && self.area.is_finite()).then(|| to_global.inverse() * self.area);
    }
}

#[cfg(test)]
mod tests_rest {
    use super::*;

    /// Runs the rest measured frame by frame: returns the repaints asked, frame by frame.
    fn run(rests: &[f32]) -> Vec<bool> {
        let mut previous = None;
        let mut asked = false;
        rests
            .iter()
            .map(|&rest| {
                let (keep, repaint) = rest_change(previous, asked, rest);
                if keep.is_some() {
                    previous = keep;
                }
                asked = repaint;
                repaint
            })
            .collect()
    }

    #[test]
    fn the_first_measure_and_a_real_change_ask_for_a_repaint() {
        assert_eq!(rest_change(None, false, 50.0), (Some(50.0), true));
        assert_eq!(rest_change(Some(50.0), false, 52.0), (Some(52.0), true));
    }

    #[test]
    fn a_change_of_a_point_or_less_is_ignored() {
        assert_eq!(rest_change(Some(50.0), false, 50.4), (None, false));
        assert_eq!(rest_change(Some(50.0), false, 51.0), (None, false));
    }

    #[test]
    fn an_idle_node_never_asks_for_a_repaint() {
        let repaints = run(&[50.0; 20]);
        // Only the first measure asks for a repaint.
        assert!(repaints[0]);
        assert!(repaints[1..].iter().all(|&r| !r), "{repaints:?}");
    }

    #[test]
    fn a_fluctuating_measure_never_asks_twice_in_a_row() {
        let repaints = run(&[50.0, 60.0, 50.0, 60.0, 50.0, 60.0, 60.0, 50.0]);
        assert_eq!(repaints, [true, false, true, false, true, false, false, true]);
        assert!(repaints.windows(2).all(|w| !(w[0] && w[1])), "{repaints:?}");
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
    use egui::pos2;

    fn square(x0: f32, y0: f32, x1: f32, y1: f32) -> Rect {
        Rect::from_min_max(pos2(x0, y0), pos2(x1, y1))
    }

    #[test]
    fn node_inside_the_selection_is_touched() {
        assert_eq!(touched(&[(NodeId(1), square(10.0, 10.0, 20.0, 20.0))], square(0.0, 0.0, 100.0, 100.0)), vec![NodeId(1)]);
    }

    #[test]
    fn selection_inside_a_node_selects_it() {
        assert_eq!(touched(&[(NodeId(1), square(10.0, 10.0, 20.0, 20.0))], square(12.0, 12.0, 14.0, 14.0)), vec![NodeId(1)]);
    }

    #[test]
    fn partially_overlapping_node_is_touched() {
        assert_eq!(touched(&[(NodeId(1), square(0.0, 0.0, 10.0, 10.0))], square(8.0, 8.0, 30.0, 30.0)), vec![NodeId(1)]);
    }

    #[test]
    fn node_out_of_reach_is_not_touched() {
        assert!(touched(&[(NodeId(1), square(20.0, 20.0, 30.0, 30.0))], square(0.0, 0.0, 10.0, 10.0)).is_empty());
        assert!(touched(&[(NodeId(1), square(10.5, 0.0, 20.0, 10.0))], square(0.0, 0.0, 10.0, 10.0)).is_empty());
    }

    #[test]
    fn touched_nodes_are_those_of_the_selection() {
        let a = NodeId(1);
        let b = NodeId(2);
        let nodes = [(a, square(0.0, 0.0, 10.0, 10.0)), (b, square(50.0, 50.0, 60.0, 60.0))];
        assert_eq!(touched(&nodes, square(-1.0, -1.0, 20.0, 20.0)), vec![a]);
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
}

#[cfg(test)]
mod tests_framing {
    use super::*;

    fn area() -> Rect {
        Rect::from_min_size(egui::pos2(100.0, 50.0), vec2(1000.0, 600.0))
    }

    /// F and Home: everything fits, centred (the former computation, unchanged).
    #[test]
    fn framing_all_fits_and_centres() {
        let (min, max) = ([0.0, 0.0], [4000.0, 1000.0]);
        let t = framing(area(), min, max, false);
        let k = (1000.0 * FRAMING_FILL / 4000.0).min(600.0 * FRAMING_FILL / 1000.0);
        assert!((t.scaling - k).abs() < 1e-5);
        let centre = t * egui::pos2(2000.0, 500.0);
        assert!((centre - area().center()).length() < 1e-3);
    }

    /// Opening: the zoom stays readable, and a graph that no longer fits shows its start.
    #[test]
    fn opening_keeps_the_text_readable_and_shows_the_start() {
        let (min, max) = ([0.0, 0.0], [4000.0, 1000.0]);
        let t = framing(area(), min, max, true);
        assert!((t.scaling - theme::ZOOM_READABLE).abs() < 1e-5);
        let start = t * egui::pos2(0.0, 0.0);
        let margin = area().size() * (1.0 - FRAMING_FILL) / 2.0;
        assert!((start.x - (area().left() + margin.x)).abs() < 1e-3);
        assert!((start.y - (area().top() + margin.y)).abs() < 1e-3);
    }

    /// Opening a small graph: same framing as F, centred, never blown up beyond the maximum.
    #[test]
    fn opening_a_small_graph_is_centred() {
        let (min, max) = ([0.0, 0.0], [200.0, 100.0]);
        let t = framing(area(), min, max, true);
        assert!((t.scaling - FRAMING_MAX).abs() < 1e-5);
        let centre = t * egui::pos2(100.0, 50.0);
        assert!((centre - area().center()).length() < 1e-3);
        assert_eq!(framing(area(), min, max, false).scaling, t.scaling);
    }

    /// A note on a light colour is written dark, on a dark colour light.
    #[test]
    fn comment_text_contrasts_with_its_colour() {
        assert_eq!(theme::text_on(Color32::from_rgb(250, 220, 90)), theme::BACKGROUND_EDITOR);
        assert_eq!(theme::text_on(Color32::from_rgb(40, 40, 52)), theme::TEXT_HEADER);
    }
}
