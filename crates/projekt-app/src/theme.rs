//! Projekt theme: the palette and the visual settings are defined HERE, and nowhere else.
//! Dark, sober, with accents by node category and by port type, in the spirit of
//! node editors (readability first) without copying their identity.

use egui::{Color32, CornerRadius, FontFamily, FontId, Margin, Shadow, Stroke, TextStyle, Visuals};
use projekt_graph::PortType;

// --- Surfaces -----------------------------------------------------------------------------------

/// Node editor background.
pub const BACKGROUND_EDITOR: Color32 = Color32::from_rgb(19, 20, 24);
/// Grid lines (very discreet).
pub const GRID: Color32 = Color32::from_rgb(29, 31, 37);
/// Panel background (parameters, status bar, menus).
pub const BACKGROUND_PANEL: Color32 = Color32::from_rgb(26, 28, 33);
/// Background of recessed areas (fields, previews, curves).
pub const BACKGROUND_HOLLOW: Color32 = Color32::from_rgb(15, 16, 19);
/// Node background.
pub const BACKGROUND_NODE: Color32 = Color32::from_rgb(37, 39, 46);
/// Outline of a node at rest.
pub const BORDER_NODE: Color32 = Color32::from_rgb(60, 63, 73);
/// Outline of frames and separators.
pub const BORDER: Color32 = Color32::from_rgb(48, 51, 59);

// --- Texte --------------------------------------------------------------------------------------

pub const TEXT: Color32 = Color32::from_rgb(222, 225, 232);
pub const TEXT_SOFT: Color32 = Color32::from_rgb(145, 150, 162);
/// Text on a colored header.
pub const TEXT_HEADER: Color32 = Color32::from_rgb(246, 247, 250);

// --- States ------------------------------------------------------------------------------------

/// Selection and hover.
pub const ACCENT: Color32 = Color32::from_rgb(96, 156, 245);
pub const ERROR: Color32 = Color32::from_rgb(232, 76, 76);
pub const ERROR_BACKGROUND: Color32 = Color32::from_rgb(58, 27, 29);
pub const ERROR_TEXT: Color32 = Color32::from_rgb(255, 150, 150);
pub const WARNING: Color32 = Color32::from_rgb(240, 192, 84);
pub const OK: Color32 = Color32::from_rgb(110, 214, 140);
/// Parameter bound to a channel (modulation): the color of the Channels ports.
pub const MODULATION: Color32 = Color32::from_rgb(86, 204, 124);

// --- Tokens: spacing, radii, strokes, text sizes ---------------------------------------------
//
// The only numbers the interface may use for its layout. A zone that needs a gap, a margin, a
// radius, a border width or a font size takes it from here (docs/dev/ui-audit/CHARTE.md); a new
// value is added here first, with its role, never written inline.

/// Spacing scale (points). 2XS: hairline gaps (icon to text inside a control); XS: between the
/// items of a compact group; S: between the rows of a form; M: default gap and inner margin;
/// L: margin of windows and cards; XL: indent and gap between sections; 2XL: between blocks.
pub const SPACE_2XS: f32 = 2.0;
pub const SPACE_XS: f32 = 4.0;
pub const SPACE_S: f32 = 6.0;
pub const SPACE_M: f32 = 8.0;
pub const SPACE_L: f32 = 12.0;
pub const SPACE_XL: f32 = 16.0;
pub const SPACE_2XL: f32 = 24.0;

/// Gutter of a grid of cells (pads, widgets of a panel, thumbnails): the same gap between cells
/// and around them.
pub const GUTTER: f32 = SPACE_M;

/// Height of a control (button, field, combo box, slider): every interactive row lines up on it.
pub const CONTROL_HEIGHT: f32 = 24.0;

/// Corner radius of controls and recessed fields.
pub const RADIUS_SMALL: u8 = 4;
/// Corner radius of cards, cells, menus and popups.
pub const RADIUS: u8 = 6;
/// Corner radius of windows.
pub const RADIUS_LARGE: u8 = 8;

/// Border width of frames, separators and controls at rest.
pub const STROKE: f32 = 1.0;
/// Border width of an emphasized element: hover, focus, selection, active state.
pub const STROKE_ACCENT: f32 = 1.5;
/// Border width of a pressed control or of a current item that must read from afar (performance).
pub const STROKE_STRONG: f32 = 2.0;

/// Text sizes (points). SMALL: captions, units, secondary values; BODY: labels, buttons, fields;
/// SECTION: section titles of a panel (upper case, see [`title_section`]); HEADING: window and
/// panel headings; TITLE: titles of large screens (performance view, home); MONO: code, values.
pub const TEXT_SMALL: f32 = 12.5;
pub const TEXT_BODY: f32 = 13.5;
pub const TEXT_SECTION: f32 = TEXT_SMALL;
pub const TEXT_HEADING: f32 = 17.0;
pub const TEXT_TITLE: f32 = 22.0;
pub const TEXT_MONO: f32 = 12.5;
/// Smallest readable text size: no text of the interface is painted smaller (outside the node
/// editor zoom, which scales everything).
pub const TEXT_MIN: f32 = 11.0;

/// Margin of `v` points on every side (egui margins are whole points).
pub const fn margin(v: f32) -> Margin {
    Margin::same(v as i8)
}

/// Margin of `x` points left and right, `y` above and below.
pub const fn margin_xy(x: f32, y: f32) -> Margin {
    Margin::symmetric(x as i8, y as i8)
}

/// Stroke of the given width and color.
pub fn stroke(width: f32, color: Color32) -> Stroke {
    Stroke::new(width, color)
}

// --- Surfaces: one frame per role ---------------------------------------------------------------
//
// One surface per element (CHARTE.md, rule 1): an element sits on exactly ONE of these frames.
// A widget placed in a cell does not draw its own frame; a card inside a side panel has no
// border of its own unless it is a distinct, selectable object.

/// Background of a recessed field (curves, previews, value boxes, sunken lists).
pub const BACKGROUND_CARD: Color32 = Color32::from_rgb(31, 33, 39);

/// Side panel (parameters, library, tree): panel fill, margin M, no border (the panel separator
/// is drawn by egui).
pub fn frame_side_panel() -> egui::Frame {
    egui::Frame::new().fill(BACKGROUND_PANEL).inner_margin(margin(SPACE_M))
}

/// Top, tool and status bars: panel fill, margin M horizontally and XS vertically.
pub fn frame_bar() -> egui::Frame {
    egui::Frame::new().fill(BACKGROUND_PANEL).inner_margin(margin_xy(SPACE_M, SPACE_XS))
}

/// Card: a distinct object inside a panel (a cue, a panel of the list, a group of settings).
pub fn frame_card() -> egui::Frame {
    egui::Frame::new()
        .fill(BACKGROUND_CARD)
        .stroke(stroke(STROKE, BORDER))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(margin(SPACE_M))
}

/// Floating window (help, cues, export...): the egui window style, from the tokens.
pub fn frame_window() -> egui::Frame {
    egui::Frame::new()
        .fill(BACKGROUND_PANEL)
        .stroke(stroke(STROKE, BORDER))
        .corner_radius(CornerRadius::same(RADIUS_LARGE))
        .inner_margin(margin(SPACE_L))
        .shadow(WINDOW_SHADOW)
}

/// Menu, popup, tooltip-like list: smaller radius and margin than a window.
pub fn frame_popup() -> egui::Frame {
    egui::Frame::new()
        .fill(BACKGROUND_PANEL)
        .stroke(stroke(STROKE, BORDER))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(margin(SPACE_M))
        .shadow(POPUP_SHADOW)
}

/// Recessed field: a value box, a curve, a preview, a sunken list. No border: the hollow fill is
/// the surface.
pub fn frame_hollow() -> egui::Frame {
    egui::Frame::new()
        .fill(BACKGROUND_HOLLOW)
        .corner_radius(CornerRadius::same(RADIUS_SMALL))
        .inner_margin(FIELD_MARGIN)
}

/// Cell of a widget grid (a pad, a fader, a knob of a panel): THE surface of the widget. The
/// widget drawn inside paints its content (value, fill, caption) but no second outline.
/// `active`: the cell is on / selected (accent border).
pub fn frame_cell(active: bool) -> egui::Frame {
    let border = if active { stroke(STROKE_ACCENT, ACCENT) } else { stroke(STROKE, BORDER_NODE) };
    egui::Frame::new()
        .fill(BACKGROUND_NODE)
        .stroke(border)
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(margin(SPACE_S))
}

/// Shadow of floating windows.
pub const WINDOW_SHADOW: Shadow = Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(110) };
/// Shadow of menus and popups.
pub const POPUP_SHADOW: Shadow = Shadow { offset: [0, 4], blur: 12, spread: 0, color: Color32::from_black_alpha(100) };

// --- zone: panels ---
//
// Helpers of the "panels" zone (panels window, widgets of panels, performance view), added by its own task: keep them inside this section so
// that zones edited in parallel never touch the same lines. See docs/dev/ui-audit/CHARTE.md.

/// Inner margin of a widget cell, on its four sides (the margin of [`frame_cell`]).
pub const CELL_PADDING: f32 = SPACE_S;
/// Thickness of the track of a fader, vertical or horizontal.
pub const FADER_TRACK: f32 = SPACE_M;
/// Handle of a fader: across the track, then along it (the same in both orientations).
pub const FADER_HANDLE: [f32; 2] = [CONTROL_HEIGHT, SPACE_L];
/// Font sizes a name written on the face of a pad, a button or GO may take, largest first.
pub const FACE_TEXT: [f32; 3] = [TEXT_TITLE, TEXT_HEADING, TEXT_BODY];
/// Font sizes of the header of a fader, a knob or an XY pad, largest first.
pub const HEADER_TEXT: [f32; 2] = [TEXT_BODY, TEXT_SMALL];
/// Size of the glyph of an icon-only toggle button of the panels (the size of [`icon_button`]).
pub const PANEL_ICON: f32 = SPACE_XL;

/// Surface of a panel grid (the panels window and the performance view): a recessed fill, no
/// border, margin [`GUTTER`] so that the gap between a cell and the edge is the gap between cells.
pub fn frame_panel_grid() -> egui::Frame {
    egui::Frame::new().fill(BACKGROUND_HOLLOW).corner_radius(CornerRadius::same(RADIUS)).inner_margin(margin(GUTTER))
}

/// Paints the one surface of a widget cell (see [`frame_cell`]): its fill and its outline, drawn
/// inside `rect`. A widget that is its own face (pad, button, GO) passes its face colours here
/// and draws nothing else around its text.
pub fn paint_cell(p: &egui::Painter, rect: egui::Rect, fill: Color32, outline: Stroke) {
    p.rect_filled(rect, CornerRadius::same(RADIUS), fill);
    p.rect_stroke(rect, CornerRadius::same(RADIUS), outline, egui::StrokeKind::Inside);
}

// --- Node categories ---------------------------------------------------------------------------

/// Text of a catalog key, as `&'static str` (the catalog lives for the whole run). A missing
/// key (recorded by the i18n crate) gives the key itself, leaked once per lookup.
pub fn label_of(key: &str) -> &'static str {
    match projekt_i18n::raw(key) {
        std::borrow::Cow::Borrowed(s) => s,
        std::borrow::Cow::Owned(s) => Box::leak(s.into_boxed_str()),
    }
}

/// Categories shown, in legend order (translated names).
pub fn categories() -> [&'static str; 7] {
    [
        label_of("category.texture"),
        label_of("category.channels"),
        label_of("category.ableton"),
        label_of("category.audio"),
        label_of("theme.category.3d"),
        label_of("category.component"),
        label_of("category.output"),
    ]
}

/// Display category of a node type (`kind`: registry identifier, `category`: the registry's
/// category, translated). 3D and audio nodes are separated from their original category.
pub fn category(kind: &str, category: &str) -> &'static str {
    if kind == projekt_graph::component::KIND_COMPONENT || kind.starts_with(projekt_graph::replicator::KIND_REPLICATOR) {
        label_of("category.component")
    } else if kind == "output.screen" || category == label_of("category.output") {
        label_of("category.output")
    } else if kind.contains("3d") || kind.contains("lidar") || kind.starts_with("geometry.") {
        label_of("theme.category.3d")
    } else if kind.starts_with("audio.") {
        label_of("category.audio")
    } else if kind.starts_with("ableton.") || category == label_of("category.ableton") {
        label_of("category.ableton")
    } else if category == label_of("category.channels") || category == label_of("category.value") {
        label_of("category.channels")
    } else {
        label_of("category.texture")
    }
}

/// Header color of a category (medium saturation: white text stays readable).
pub fn color_category(category: &str) -> Color32 {
    if category == label_of("category.channels") {
        Color32::from_rgb(40, 138, 84)
    } else if category == label_of("category.ableton") {
        Color32::from_rgb(196, 66, 118)
    } else if category == label_of("category.audio") {
        Color32::from_rgb(34, 140, 150)
    } else if category == label_of("theme.category.3d") {
        Color32::from_rgb(112, 92, 204)
    } else if category == label_of("category.component") {
        Color32::from_rgb(86, 98, 122)
    } else if category == label_of("category.output") {
        Color32::from_rgb(190, 60, 60)
    } else {
        // Texture and unknown.
        Color32::from_rgb(196, 112, 36)
    }
}

/// Section title of a panel: discreet small caps, rule below.
pub fn title_section(ui: &mut egui::Ui, text: &str) {
    ui.add_space(SPACE_S);
    ui.label(
        egui::RichText::new(text.to_uppercase())
            .size(TEXT_SECTION)
            .strong()
            .color(TEXT_SOFT),
    );
    ui.add_space(SPACE_2XS);
}

/// Size of an icon: that of the current text (follows the editor zoom).
fn size_icon(ui: &egui::Ui) -> f32 {
    ui.text_style_height(&TextStyle::Body) * 0.85
}

/// Component icon: a hollow square containing a filled square (drawn, no font required).
pub fn icon_component(ui: &mut egui::Ui, color: Color32) {
    let t = size_icon(ui);
    let (r, _) = ui.allocate_exact_size(egui::vec2(t, t), egui::Sense::hover());
    let p = ui.painter();
    let e = (t / 11.0).max(1.0);
    p.rect_stroke(r.shrink(e * 0.5), t * 0.2, Stroke::new(e * 1.3, color), egui::StrokeKind::Inside);
    p.rect_filled(r.shrink(t * 0.3), t * 0.08, color);
}

/// Modulation icon: a small wave (drawn), the color of the channels.
pub fn icon_modulation(ui: &mut egui::Ui, color: Color32) {
    let t = size_icon(ui);
    let (r, _) = ui.allocate_exact_size(egui::vec2(t * 1.3, t), egui::Sense::hover());
    let points: Vec<egui::Pos2> = (0..=16)
        .map(|i| {
            let x = i as f32 / 16.0;
            egui::pos2(r.left() + x * r.width(), r.center().y - (x * std::f32::consts::TAU).sin() * r.height() * 0.32)
        })
        .collect();
    ui.painter().add(egui::Shape::line(points, Stroke::new((t / 7.0).max(1.2), color)));
}

// --- zone: bars ---
//
// Helpers of the "bars" zone (menu bar, tool bar, status bar, indicators, banners, toasts), added by its own task: keep them inside this section so
// that zones edited in parallel never touch the same lines. See docs/dev/ui-audit/CHARTE.md.

/// Gap between the items of one group of a bar (a caption and its control, two buttons).
pub const BAR_ITEM_GAP: f32 = SPACE_S;
/// Gap between two groups of a bar: a separator line stands in its middle. The separator itself
/// is `BAR_GROUP_GAP - 2 * BAR_ITEM_GAP` wide, the item gap of the row completes it.
pub const BAR_GROUP_GAP: f32 = SPACE_XL;
/// Diameter of a status dot (Ableton state).
pub const STATUS_DOT: f32 = SPACE_S;
/// Size of the load gauge of the tool bar.
pub const LOAD_GAUGE: egui::Vec2 = egui::vec2(SPACE_2XL * 2.0, SPACE_S);
/// Width range of the position slider of the audio player in the tool bar: it takes what the
/// bar leaves, within these bounds.
pub const PLAYER_SLIDER_MIN: f32 = SPACE_2XL * 3.0;
pub const PLAYER_SLIDER_MAX: f32 = SPACE_2XL * 8.0;
/// Width of a notification (toast): fixed, so that stacked toasts line up.
pub const TOAST_WIDTH: f32 = SPACE_2XL * 14.0;
/// Largest width of the context menu of a wire: a long title is shortened, whole on hover.
pub const WIRE_MENU_WIDTH: f32 = SPACE_2XL * 12.0;
/// Width of the download progress bar of the update banner.
pub const BANNER_PROGRESS_WIDTH: f32 = SPACE_2XL * 9.0;

/// Spacing of a bar row: items of a group `BAR_ITEM_GAP` apart.
pub fn bar_spacing(ui: &mut egui::Ui) {
    ui.spacing_mut().item_spacing.x = BAR_ITEM_GAP;
}

/// Separator between two groups of a bar: a vertical line, the height of a control minus a
/// margin, in the middle of a `BAR_GROUP_GAP` gap.
pub fn bar_separator(ui: &mut egui::Ui) {
    let width = (BAR_GROUP_GAP - 2.0 * ui.spacing().item_spacing.x).max(STROKE);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, CONTROL_HEIGHT), egui::Sense::hover());
    let x = rect.center().x;
    ui.painter().vline(x, rect.y_range().shrink(SPACE_XS), stroke(STROKE, BORDER));
}

/// Caption of a group of the tool bar ("Previews", "Transport"): small, soft, with its tooltip.
pub fn bar_caption(ui: &mut egui::Ui, text: &str, tooltip: &str) -> egui::Response {
    ui.label(egui::RichText::new(text).size(TEXT_SMALL).color(TEXT_SOFT)).on_hover_text(tooltip)
}

/// Square icon button of a bar, `CONTROL_HEIGHT` wide and high: every icon button of the bars
/// has this size. `active`: the button shows an on state (accent, like a selected control).
pub fn bar_icon_button(ui: &mut egui::Ui, glyph: &str, active: bool, tooltip: &str) -> egui::Response {
    ui.scope(|ui| {
        // The padding centres the glyph in the square: the button is not wider than high.
        ui.spacing_mut().button_padding = egui::vec2((CONTROL_HEIGHT - ICON_SIZE) / 2.0, 0.0);
        let button = egui::Button::new(egui::RichText::new(glyph).size(ICON_SIZE))
            .selected(active)
            .min_size(egui::vec2(CONTROL_HEIGHT, CONTROL_HEIGHT));
        ui.add(button).on_hover_text(tooltip)
    })
    .inner
}

/// Segmented control: mutually exclusive choices `(label, tooltip)` in one recessed track. The
/// track is the only surface; the selected choice is highlighted like a selected control, a thin
/// line separates two neighbours that are both unselected. The whole control is
/// `CONTROL_HEIGHT` high. Returns the index clicked, if any.
pub fn segmented(ui: &mut egui::Ui, choices: &[(String, String)], selected: usize) -> Option<usize> {
    let mut clicked = None;
    egui::Frame::new()
        .fill(BACKGROUND_HOLLOW)
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(margin(SPACE_2XS))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = SPACE_2XS;
            ui.spacing_mut().interact_size.y = CONTROL_HEIGHT - 2.0 * SPACE_2XS;
            ui.spacing_mut().button_padding.y = 0.0;
            let mut rects = Vec::with_capacity(choices.len());
            for (i, (label, tooltip)) in choices.iter().enumerate() {
                let response = ui.selectable_label(i == selected, label.as_str()).on_hover_text(tooltip.as_str());
                if response.clicked() {
                    clicked = Some(i);
                }
                rects.push(response.rect);
            }
            for (i, pair) in rects.windows(2).enumerate() {
                if i != selected && i + 1 != selected {
                    let x = (pair[0].right() + pair[1].left()) / 2.0;
                    ui.painter().vline(x, pair[0].y_range().shrink(SPACE_XS), stroke(STROKE, BORDER));
                }
            }
        });
    clicked
}

/// Status indicator of a bar: a colored dot then a short text, in one clickable control drawn
/// like a selectable label (hover and selected states). The text stays short (one or two words);
/// the full state goes in `tooltip`.
pub fn bar_status(ui: &mut egui::Ui, color: Color32, text: impl Into<egui::WidgetText>, selected: bool, tooltip: &str) -> egui::Response {
    let padding = ui.spacing().button_padding;
    let galley = text.into().into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, TextStyle::Button);
    let width = 2.0 * padding.x + STATUS_DOT + SPACE_XS + galley.size().x;
    let height = CONTROL_HEIGHT.max(galley.size().y + 2.0 * padding.y);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact_selectable(&response, selected);
        let painter = ui.painter();
        if selected || response.hovered() || response.has_focus() {
            painter.rect(rect.expand(visuals.expansion), visuals.corner_radius, visuals.weak_bg_fill, visuals.bg_stroke, egui::StrokeKind::Inside);
        }
        let dot = egui::pos2(rect.left() + padding.x + STATUS_DOT / 2.0, rect.center().y);
        painter.circle_filled(dot, STATUS_DOT / 2.0, color);
        let text_at = egui::pos2(dot.x + STATUS_DOT / 2.0 + SPACE_XS, rect.center().y - galley.size().y / 2.0);
        painter.galley(text_at, galley, visuals.text_color());
    }
    if tooltip.is_empty() { response } else { response.on_hover_text(tooltip) }
}

/// Section caption inside a menu ("Library", "Detected screens"): the section title style,
/// its left edge on the text of the menu entries.
pub fn menu_section(ui: &mut egui::Ui, text: &str) {
    menu_indented(ui, |ui| {
        ui.label(egui::RichText::new(text.to_uppercase()).size(TEXT_SECTION).strong().color(TEXT_SOFT));
    });
}

/// Secondary line of a menu (an empty state, a detected screen): small, soft, aligned on the text
/// of the entries.
pub fn menu_note(ui: &mut egui::Ui, text: &str) {
    menu_indented(ui, |ui| {
        ui.label(egui::RichText::new(text).size(TEXT_SMALL).color(TEXT_SOFT));
    });
}

/// Row of a menu whose content is not a button (check boxes, radio buttons, a row of controls):
/// indented by the button padding, so that its left edge lines up with the text of the entries.
pub fn menu_indented<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.add_space(ITEM_PADDING_X);
        add(ui)
    })
    .inner
}

/// Menu entry with its keyboard shortcut right-aligned in its own column. `enabled`: greyed out
/// otherwise.
pub fn menu_item(ui: &mut egui::Ui, text: &str, shortcut: Option<&str>, enabled: bool) -> egui::Response {
    // Between the text and the shortcut: at least twice this gap (the shortcut is right-aligned).
    let mut button = egui::Button::new(text).gap(SPACE_M);
    if let Some(s) = shortcut {
        button = button.shortcut_text(egui::RichText::new(s).color(TEXT_SOFT));
    }
    ui.add_enabled(enabled, button)
}

/// Check box of a menu, aligned on the text of the entries.
pub fn menu_checkbox(ui: &mut egui::Ui, value: &mut bool, text: &str) -> egui::Response {
    menu_indented(ui, |ui| ui.checkbox(value, text))
}

/// Radio button of a menu, aligned on the text of the entries.
pub fn menu_radio(ui: &mut egui::Ui, selected: bool, text: &str) -> egui::Response {
    menu_indented(ui, |ui| ui.radio(selected, text))
}

// --- Port types --------------------------------------------------------------------------------

pub fn color_port(t: PortType) -> Color32 {
    match t {
        PortType::Texture => Color32::from_rgb(240, 156, 56),
        PortType::Channels => Color32::from_rgb(92, 206, 128),
        PortType::Geometry => Color32::from_rgb(98, 160, 248),
        PortType::Value => Color32::from_rgb(196, 198, 208),
    }
}

pub fn name_type(t: PortType) -> &'static str {
    match t {
        PortType::Texture => label_of("theme.port_type.texture"),
        PortType::Channels => label_of("theme.port_type.channels"),
        PortType::Geometry => label_of("theme.port_type.geometry"),
        PortType::Value => label_of("theme.port_type.value"),
    }
}

// --- zone: node-editor ---
//
// Helpers of the "node-editor" zone (nodes, wires, comments, frames, previews of the editor), added by its own task: keep them inside this section so
// that zones edited in parallel never touch the same lines. See docs/dev/ui-audit/CHARTE.md.

// --- Node card ----------------------------------------------------------------------------------
//
// Values at scale 1 (graph units): egui-snarl multiplies them by the editor scale itself.

/// Inner margin of a node card: L on the sides, so that a port label clears its pin (drawn on
/// the card edge, half inside), S above and below.
pub const NODE_MARGIN: Margin = margin_xy(SPACE_L, SPACE_S);
/// Gap between the card edge and its coloured header band, the same on the top and the sides.
pub const NODE_HEADER_INSET: f32 = SPACE_2XS;
/// Margin of the header band around the title: the card margin minus the inset, so the title
/// lines up with the port labels.
pub const NODE_HEADER_MARGIN: Margin = margin_xy(SPACE_L - NODE_HEADER_INSET, SPACE_S - NODE_HEADER_INSET);
/// Corner radius of a node card.
pub const NODE_RADIUS: u8 = RADIUS_LARGE;
/// Corner radius of the header band: concentric with the card corner.
pub const NODE_HEADER_RADIUS: u8 = RADIUS_LARGE - NODE_HEADER_INSET as u8;
/// Diameter of a port pin: half of it inside the card, so a port label sits [`SPACE_S`] from it.
pub const NODE_PIN: f32 = SPACE_L;
/// Outline of a selected node (or a node in error): strong, the selection must stay readable when
/// the editor is zoomed out. The card margin shrinks by the difference with [`STROKE`], so the
/// node content never moves when it is selected.
pub const NODE_STROKE_SELECTED: f32 = STROKE_STRONG;
/// Side of the resize grip of a node and of a comment (graph units), shown on hover only.
pub const NODE_GRIP: f32 = SPACE_M;
/// Shadow under a node card.
pub const NODE_SHADOW: Shadow = Shadow { offset: [0, 4], blur: 10, spread: 0, color: Color32::from_black_alpha(120) };

/// Lowest zoom of the framing done when a project or a component is opened: the node texts are
/// at their normal size (the smallest one, [`TEXT_SMALL`], above [`TEXT_MIN`]). Lower, the text of
/// the editor (drawn at its maximum zoom, then scaled down) loses strokes: "bottom" reads
/// "battom". Below it the view shows the start of the graph rather than everything (F and Home
/// still frame everything).
pub const ZOOM_READABLE: f32 = 1.0;

// --- Comments (notes and frames) ----------------------------------------------------------------

/// Text of a note.
pub const NOTE_TEXT: f32 = TEXT_BODY;
/// Title of a frame (group of nodes): the heading of its group.
pub const FRAME_TITLE: f32 = TEXT_HEADING;
/// Inner margin of a note, and margin of a frame title in its band (graph units).
pub const COMMENT_PADDING: f32 = SPACE_M;
/// Side of a colour swatch in the edit window of a note or a frame.
pub const COMMENT_SWATCH: f32 = SPACE_XL + SPACE_XS;
/// Rows of the text field of a note in its edit window.
pub const COMMENT_TEXT_ROWS: usize = 5;

/// Readable text colour on a comment of colour `fill`: dark on a light colour, light on a dark one.
pub fn text_on(fill: Color32) -> Color32 {
    let [r, g, b, _] = fill.to_array();
    let luminance = 0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32;
    if luminance > 140.0 { BACKGROUND_EDITOR } else { TEXT_HEADER }
}

// --- Formatage ----------------------------------------------------------------------------------

/// Short, stable numeric value (mini curves, badges): at most 5 useful characters.
pub fn format_value(v: f32) -> String {
    if !v.is_finite() {
        return "-".into();
    }
    let a = v.abs();
    if a >= 10_000.0 {
        format!("{:.0}k", v / 1000.0)
    } else if a >= 1000.0 {
        format!("{:.1}k", v / 1000.0)
    } else if a >= 100.0 {
        format!("{v:.0}")
    } else if a >= 10.0 {
        format!("{v:.1}")
    } else if a < 0.0005 {
        "0".into()
    } else {
        format!("{v:.2}")
    }
}

/// Text truncated to `max` characters (with an ellipsis), for channel names.
pub fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let mut s: String = text.chars().take(max.saturating_sub(1)).collect();
        s.push('…');
        s
    }
}

// --- zone: params ---
//
// Helpers of the "params" zone (parameters panel, library, tree, bindings, curves, search), added by its own task: keep them inside this section so
// that zones edited in parallel never touch the same lines. See docs/dev/ui-audit/CHARTE.md.

// --- Inner margins -----------------------------------------------------------------------------

/// Horizontal inner margin of menu items, popup entries and selectable rows (pixels): the hover
/// highlight must not touch the text.
pub const ITEM_PADDING_X: f32 = SPACE_M;

/// Inner margin of single-line text fields (pixels), on every side. Used with `TextEdit::margin`
/// so that the text never sticks to the border, whatever the enclosing menu style. Vertically,
/// 3 points: a body line plus twice this margin is [`CONTROL_HEIGHT`].
pub const FIELD_MARGIN: Margin = margin_xy(SPACE_M, 3.0);

/// Restores a comfortable horizontal padding in a menu or popup. egui's menu style sets
/// `button_padding.x` to 2 px, which glues the hover highlight to the text. Call it first in the
/// closure of each menu (`menu_button`, `MenuBar`, context menu, popup).
pub fn menu_padding(ui: &mut egui::Ui) {
    ui.style_mut().spacing.button_padding.x = ITEM_PADDING_X;
}

// --- Parameters panel: the form grid --------------------------------------------------------------
//
// Every setting of the parameters panel is laid out on the same grid: a label line, then a control
// line made of the control (slider, list, swatch, fields) and the value column, then the action
// column at the far right (link to a channel, expose on the component). A setting without a slider
// puts its label and its value on one line. The value column and the action column have a fixed
// width, so values and actions line up from one setting to the next and from one node to another.

/// Width of the value column of the parameters panel (the numeric field next to a slider, or alone).
pub const PARAM_VALUE_WIDTH: f32 = SPACE_2XL * 4.0;
/// Side of a square action button of a setting (link to a channel, expose).
pub const PARAM_ACTION: f32 = CONTROL_HEIGHT;
/// Gap between the control, the value column and the actions of a setting line.
pub const PARAM_GAP: f32 = SPACE_XS;
/// Gap between two settings of the panel (below each setting).
pub const PARAM_ROW_GAP: f32 = SPACE_S;
/// Width of the value of one component computed by an expression, next to its field.
pub const PARAM_COMPONENT_VALUE: f32 = SPACE_2XL * 2.5;
/// Width of the letter (R, X...) before the expression of a component.
pub const PARAM_LETTER: f32 = SPACE_XL;
/// Height of a row of the library and of the tree.
pub const LIST_ROW: f32 = CONTROL_HEIGHT;
/// Diameter of the category dot of a library row or a tree row.
pub const LIST_DOT: f32 = SPACE_S;
/// Width of the colour stripe of a category header of the library.
pub const LIST_STRIPE: f32 = SPACE_XS;
/// Height of the fade drawn at the edge of a list that scrolls further.
pub const SCROLL_FADE: f32 = SPACE_XL;
/// Height of the curve of the keyframes editor.
pub const KEYFRAMES_HEIGHT: f32 = SPACE_2XL * 5.0;

/// Width of the action column of a panel whose settings carry `actions` buttons each.
pub fn param_actions_width(actions: usize) -> f32 {
    if actions == 0 { 0.0 } else { actions as f32 * PARAM_ACTION + actions as f32 * PARAM_GAP }
}

/// Square icon button of a setting, [`PARAM_ACTION`] wide and high. `active`: the action is on
/// (a bound setting, an exposed one), drawn like a selected control in `color`.
pub fn param_action(ui: &mut egui::Ui, glyph: &str, active: bool, color: Color32, tooltip: &str) -> egui::Response {
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = egui::vec2((PARAM_ACTION - ICON_SIZE) / 2.0, 0.0);
        let text = egui::RichText::new(glyph).size(ICON_SIZE).color(if active { color } else { TEXT_SOFT });
        let mut button = egui::Button::new(text).min_size(egui::vec2(PARAM_ACTION, PARAM_ACTION));
        if active {
            button = button.fill(color.gamma_multiply(0.18)).stroke(stroke(STROKE, color.gamma_multiply(0.7)));
        }
        ui.add_sized([PARAM_ACTION, PARAM_ACTION], button).on_hover_text(tooltip)
    })
    .inner
}

/// Empty slot of the action column: keeps the controls of a setting without that action aligned.
pub fn param_action_slot(ui: &mut egui::Ui) {
    ui.allocate_exact_size(egui::vec2(PARAM_ACTION, PARAM_ACTION), egui::Sense::hover());
}

/// Collapsible section of a panel: the section title style ([`title_section`]) with its arrow, the
/// body below NOT indented, so that the arrow, the title and the content share the left edge of
/// the panel. Returns the body's result when open.
pub fn section<R>(ui: &mut egui::Ui, id: egui::Id, title: &str, default_open: bool, body: impl FnOnce(&mut egui::Ui) -> R) -> Option<R> {
    let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, default_open);
    ui.add_space(SPACE_XS);
    let header = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = SPACE_XS;
        let text = egui::RichText::new(title.to_uppercase()).size(TEXT_SECTION).strong().color(TEXT_SOFT);
        let label = ui.add(egui::Label::new(text).sense(egui::Sense::click()).selectable(false));
        // The arrow, drawn after the title so that the title keeps the left edge.
        let (arrow, arrow_response) = ui.allocate_exact_size(egui::vec2(SPACE_M, SPACE_M), egui::Sense::click());
        paint_arrow(ui.painter(), arrow.center(), state.openness(ui.ctx()), TEXT_SOFT);
        label.clicked() || arrow_response.clicked()
    });
    if header.inner {
        state.toggle(ui);
    }
    ui.add_space(SPACE_2XS);
    let r = state.show_body_unindented(ui, body);
    r.map(|r| r.inner)
}

/// Collapse arrow, drawn (no symbol font): pointing right when closed, down when open (`openness`
/// between 0 and 1 animates it).
pub fn paint_arrow(p: &egui::Painter, center: egui::Pos2, openness: f32, color: Color32) {
    let r = SPACE_XS;
    let rotation = egui::emath::Rot2::from_angle(std::f32::consts::FRAC_PI_2 * openness);
    let points = [egui::vec2(-r * 0.6, -r), egui::vec2(-r * 0.6, r), egui::vec2(r * 0.8, 0.0)].map(|v| center + rotation * v).to_vec();
    p.add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
}

/// Header card of the parameters panel: the selected node, on one card surface (no category
/// outline: the category is the dot of the first line).
pub fn frame_param_header() -> egui::Frame {
    frame_card()
}

/// Error or warning box of the parameters panel: a tinted card of the state colour.
pub fn frame_diagnostic(color: Color32) -> egui::Frame {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.16))
        .stroke(stroke(STROKE, color.gamma_multiply(0.8)))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(margin(SPACE_M))
}

/// Body of the popup that edits a binding: the popup surface, wide enough for its fields.
pub const BINDING_POPUP_WIDTH: f32 = SPACE_2XL * 11.0;

/// Vertical list that scrolls (library, tree, parameters): auto-shrink off, a scroll bar that
/// takes its own gutter (it never covers the values or the counters), and a fade at the top or
/// at the bottom when more content lies beyond, so a row cut by the edge reads as "more below".
pub fn scroll_list<R>(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.scope(|ui| {
        ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
        ui.spacing_mut().scroll.bar_inner_margin = SPACE_XS;
        let out = egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).show(ui, add);
        let view = out.inner_rect;
        let hidden_above = out.state.clamped_offset().y > 0.5;
        let hidden_below = out.state.clamped_offset().y + view.height() < out.content_size.y - 0.5;
        let painter = ui.painter_at(view);
        let fade = |top: bool| {
            let band = if top {
                egui::Rect::from_min_size(view.min, egui::vec2(view.width(), SCROLL_FADE))
            } else {
                egui::Rect::from_min_size(egui::pos2(view.left(), view.bottom() - SCROLL_FADE), egui::vec2(view.width(), SCROLL_FADE))
            };
            let (edge, inner) = (BACKGROUND_PANEL, BACKGROUND_PANEL.gamma_multiply(0.0));
            let (c_top, c_bottom) = if top { (edge, inner) } else { (inner, edge) };
            let mut mesh = egui::Mesh::default();
            mesh.colored_vertex(band.left_top(), c_top);
            mesh.colored_vertex(band.right_top(), c_top);
            mesh.colored_vertex(band.left_bottom(), c_bottom);
            mesh.colored_vertex(band.right_bottom(), c_bottom);
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(1, 2, 3);
            painter.add(egui::Shape::mesh(mesh));
        };
        if hidden_above {
            fade(true);
        }
        if hidden_below {
            fade(false);
        }
        out.inner
    })
    .inner
}

/// Selectable row of a list (library, tree): full width, [`LIST_ROW`] high, with the hover and
/// selected states of the global style. The caller paints the content in the returned rect.
pub fn list_row(ui: &mut egui::Ui, selected: bool, sense: egui::Sense) -> (egui::Response, egui::Rect) {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), LIST_ROW), sense);
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact_selectable(&response, selected);
        if selected || response.hovered() || response.has_focus() {
            ui.painter().rect(rect, CornerRadius::same(RADIUS_SMALL), visuals.weak_bg_fill, visuals.bg_stroke, egui::StrokeKind::Inside);
        }
    }
    (response, rect)
}

/// Text of a list row, from `x` to the right edge of the row (shortened with "…" if needed).
/// Returns true when it had to be shortened.
pub fn list_text(ui: &egui::Ui, rect: egui::Rect, x: f32, text: &str, color: Color32) -> bool {
    let width = (rect.right() - x - SPACE_M).max(0.0);
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), FontId::proportional(TEXT_BODY), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let elided = galley.elided;
    let pos = egui::pos2(x, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(pos, galley, color);
    elided
}

// --- zone: windows ---
//
// Helpers of the "windows" zone (help, cues, export, code, subtitles, projectors, screens, journal), added by its own task: keep them inside this section so
// that zones edited in parallel never touch the same lines. See docs/dev/ui-audit/CHARTE.md.
//
// Every floating window of the application goes through [`Floating`]: the same title bar (egui's,
// heading size, close cross on the right), the same frame ([`frame_window`]), the same margins,
// the same placement inside the work area (never over the menu, tool and status bars, never off
// the screen), Escape closing the window on top, and the actions in a bottom row whose
// validation is the rightmost button ([`window_actions`], [`button_primary`]).

/// Width of a dialog: a question, a path to type, a short assistant.
pub const DIALOG_WIDTH: f32 = SPACE_2XL * 18.0;
/// Width of a tool window (presets and cues, export, release notes).
pub const WINDOW_WIDTH: f32 = SPACE_2XL * 22.0;
/// Width of the help window: the keys column and the text column side by side.
pub const HELP_WIDTH: f32 = SPACE_2XL * 28.0;
/// Width of a wide editing window (subtitles).
pub const WINDOW_WIDTH_WIDE: f32 = SPACE_2XL * 36.0;
/// Widest column of keys in the help window; a longer gesture wraps on two lines.
pub const HELP_KEYS_WIDTH: f32 = SPACE_2XL * 8.0;
/// Room kept on the right of a scrolled text for the scroll bar, so that no text runs under it.
pub const SCROLL_GUTTER: f32 = SPACE_L;
/// Width of a numeric field in a form (duration, frame rate, fade): every number of a form has
/// the same width, so that their right edges line up.
pub const FIELD_NUMBER_WIDTH: f32 = SPACE_2XL * 3.0;
/// Width of the controls column of a dialog form (lists, slider and value).
pub const DIALOG_FIELD_WIDTH: f32 = SPACE_2XL * 10.0;
/// Width of the node search popup (Tab): that of its search field (`view::menu_add`).
pub const SEARCH_POPUP_WIDTH: f32 = SPACE_2XL * 10.0;
/// Greatest height of the node list of the search popup (Tab), before it scrolls.
pub const SEARCH_LIST_HEIGHT: f32 = LIST_ROW * 12.0;
/// Width of a drop-down list in a form row (fade curve, size presets).
pub const FIELD_CHOICE_WIDTH: f32 = SPACE_2XL * 5.0;
/// Height of the compile errors list under a code editor.
pub const CODE_DIAGNOSTICS_HEIGHT: f32 = SPACE_2XL * 5.0;
/// Smallest height of a code editor, whatever the size of its window.
pub const CODE_EDITOR_MIN_HEIGHT: f32 = SPACE_2XL * 6.0;
/// Smallest default size of a docked code window: enough for about 80 columns and 20 lines
/// (on a small screen it takes the whole work area rather than 60% of it).
pub const CODE_WINDOW_MIN_SIZE: egui::Vec2 = egui::vec2(WINDOW_WIDTH_WIDE, WINDOW_WIDTH);
/// Room between the line numbers and the code, and between the numbers and the left edge
/// (which holds the error marker).
pub const CODE_GUTTER_PADDING: f32 = SPACE_L;
/// Radius of the error marker of a line, in the gutter of a code editor.
pub const CODE_MARKER_RADIUS: f32 = SPACE_XS;

/// Id of the work area in the egui context memory (see [`set_work_area`]).
fn work_area_id() -> egui::Id {
    egui::Id::unique("projekt-window-work-area")
}

/// Records the work area of the frame: the full width of the screen, between the bars at the top
/// (menu, tools, tabs) and the status bar at the bottom. The floating windows stay inside it.
pub fn set_work_area(ctx: &egui::Context, area: egui::Rect) {
    if area.is_positive() {
        ctx.data_mut(|d| d.insert_temp(work_area_id(), area));
    }
}

/// Area a floating window may cover: the recorded work area (the whole screen before the first
/// frame records it), inset by the window margin so that a window never touches the bars.
pub fn work_area(ctx: &egui::Context) -> egui::Rect {
    let area = ctx.data(|d| d.get_temp::<egui::Rect>(work_area_id())).unwrap_or_else(|| ctx.content_rect());
    area.shrink(SPACE_L)
}

/// Where a floating window opens in the work area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// Centred, fixed: a dialog that asks for an answer.
    Dialog,
    /// Centred, movable.
    Center,
    /// Along the right edge, at the top, movable: a tool window kept open beside the editor.
    Right,
}

/// Floating window of the application: one structure for all (see the head of this section).
pub struct Floating {
    id: egui::Id,
    title: egui::WidgetText,
    width: f32,
    place: Place,
    /// Default height of a resizable window; `None`: the window fits its content.
    height: Option<f32>,
}

/// What a [`Floating`] window gave back this frame.
pub struct Shown<R> {
    /// Value returned by the contents (`None` when the window is not drawn).
    pub inner: Option<R>,
    /// The close cross was clicked, or Escape was pressed on the window on top.
    pub closed: bool,
    /// Rectangle of the window.
    pub rect: Option<egui::Rect>,
}

impl Floating {
    /// A window whose position and size are remembered under `id`, titled `title`.
    pub fn new(id: impl std::hash::Hash + std::fmt::Debug, title: impl Into<egui::WidgetText>) -> Self {
        Self { id: egui::Id::unique(("projekt-window", id)), title: title.into(), width: WINDOW_WIDTH, place: Place::Center, height: None }
    }

    /// A dialog: centred, fixed, [`DIALOG_WIDTH`] wide.
    pub fn dialog(id: impl std::hash::Hash + std::fmt::Debug, title: impl Into<egui::WidgetText>) -> Self {
        Self::new(id, title).width(DIALOG_WIDTH).place(Place::Dialog)
    }

    /// Width of the window (outer), at most the work area.
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub fn place(mut self, place: Place) -> Self {
        self.place = place;
        self
    }

    /// Resizable window, opening `height` high (at most the work area).
    pub fn resizable(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }

    /// Shows the window and its contents. The contents get the width of the window; their height
    /// is bounded by the work area (a long content scrolls in its own `ScrollArea`).
    pub fn show<R>(self, ctx: &egui::Context, add: impl FnOnce(&mut egui::Ui) -> R) -> Shown<R> {
        let area = work_area(ctx);
        let width = self.width.min(area.width());
        // Escape belongs to a focused field (it leaves the field) or to an open popup first.
        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape)) && ctx.memory(|m| m.focused().is_none()) && !ctx.any_popup_open();
        let mut open = true;
        let mut window = egui::Window::new(self.title)
            .id(self.id)
            .frame(frame_window())
            .open(&mut open)
            .collapsible(false)
            .constrain_to(area)
            .min_width(width)
            .max_width(width)
            .default_width(width);
        window = match self.place {
            Place::Dialog => window.pivot(egui::Align2::CENTER_CENTER).fixed_pos(area.center()),
            Place::Center => window.pivot(egui::Align2::CENTER_CENTER).default_pos(area.center()),
            Place::Right => window.pivot(egui::Align2::RIGHT_TOP).default_pos(area.right_top()),
        };
        window = match self.height {
            Some(h) => window.resizable([false, true]).default_height(h.min(area.height())),
            None => window.resizable(false),
        };
        let shown = window.show(ctx, |ui| {
            // Fixed width: the wrapped texts and the right-aligned actions use all of it.
            ui.set_width(ui.available_width());
            // At most the height of the work area, title bar and margins taken out: a long
            // content scrolls in a `ScrollArea` that takes `ui.available_height()`.
            let chrome = ui.text_style_height(&TextStyle::Heading) + 4.0 * SPACE_L + 2.0 * STROKE;
            ui.set_max_height(area.height() - chrome);
            add(ui)
        });
        let mut closed = !open;
        if let Some(s) = &shown
            && escape
            && ctx.top_layer_id() == Some(s.response.layer_id)
        {
            ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
            closed = true;
        }
        let rect = shown.as_ref().map(|s| s.response.rect);
        Shown { inner: shown.and_then(|s| s.inner), closed, rect }
    }
}

/// Bottom row of a window: a separator, then the action buttons right-aligned. The row is laid
/// out from the right: add the validation FIRST (it ends up rightmost), then the other actions
/// (cancel last, leftmost).
pub fn window_actions<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.add_space(SPACE_XS);
    ui.separator();
    ui.add_space(SPACE_XS);
    row_from_right(ui, add)
}

/// Height taken by [`window_actions`]: what a `ScrollArea` above it leaves free so the actions
/// stay inside the window (spaces, separator, the row, the item spacings between them).
pub fn window_actions_height(ui: &egui::Ui) -> f32 {
    let spacing = ui.spacing().item_spacing.y;
    2.0 * SPACE_XS + SPACE_S + CONTROL_HEIGHT + 4.0 * spacing
}

/// Left column of a form row: the label, at a fixed width shared by all the rows of the form
/// (computed with [`label_column_width`]) so the fields line up.
pub fn form_label(ui: &mut egui::Ui, text: &str, width: f32) {
    let size = egui::vec2(width, CONTROL_HEIGHT);
    ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_size(size);
        ui.add(egui::Label::new(text).truncate());
    });
}

/// Width of the widest of `labels` in the body font: the label column of a form.
pub fn label_column_width<'a>(ui: &egui::Ui, labels: impl IntoIterator<Item = &'a str>) -> f32 {
    let font = TextStyle::Body.resolve(ui.style());
    labels
        .into_iter()
        .map(|l| ui.fonts_mut(|f| f.layout_no_wrap(l.to_owned(), font.clone(), TEXT).size().x))
        .fold(0.0, f32::max)
        .ceil()
}

/// One row of controls laid out from the right edge (first added, rightmost), one control high:
/// the end of a list row (its actions), the actions of a window.
pub fn row_from_right<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let size = egui::vec2(ui.available_width(), CONTROL_HEIGHT);
    ui.allocate_ui_with_layout(size, egui::Layout::right_to_left(egui::Align::Center), add).inner
}

/// Validation button of a window or a dialog: accent fill, dark text. One per window.
pub fn button_primary(ui: &mut egui::Ui, enabled: bool, text: &str) -> egui::Response {
    let label = egui::RichText::new(text).color(if enabled { BACKGROUND_EDITOR } else { TEXT_SOFT });
    let mut button = egui::Button::new(label);
    if enabled {
        button = button.fill(ACCENT);
    }
    ui.add_enabled(enabled, button)
}

/// Explanation under the fields of a window (what the action does, a limit): small, soft, wrapped.
pub fn window_note(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Label::new(egui::RichText::new(text).size(TEXT_SMALL).color(TEXT_SOFT)).wrap());
}

/// Title of a group inside a window (presets, cues): the section style of the panels, with the
/// gap between sections above it unless it opens the window.
pub fn window_section(ui: &mut egui::Ui, text: &str, first: bool) {
    if !first {
        ui.add_space(SPACE_XL - SPACE_S);
    }
    title_section(ui, text);
}

/// Path field of a window, as wide as the row: a long path wraps on several lines instead of
/// hiding its start. Enter adds no line: `submitted` tells the caller it was pressed in the field.
/// `browse`: shows "Browse…" on the right of the field, set to true when clicked.
pub fn path_field(ui: &mut egui::Ui, text: &mut String, browse: Option<&mut bool>) -> PathField {
    ui.horizontal_top(|ui| {
        let label = projekt_i18n::t!("param.path.browse");
        let button = match browse {
            Some(_) => {
                let font = egui::TextStyle::Button.resolve(ui.style());
                ui.fonts_mut(|f| f.layout_no_wrap(label.clone(), font, TEXT).size().x) + 2.0 * ui.spacing().button_padding.x + ui.spacing().item_spacing.x
            }
            None => 0.0,
        };
        let response = ui.add(
            egui::TextEdit::multiline(text)
                .desired_rows(1)
                .return_key(None)
                .margin(FIELD_MARGIN)
                .desired_width(ui.available_width() - button),
        );
        // A pasted path keeps no line break.
        if response.changed() && text.contains(['\n', '\r']) {
            text.retain(|c| c != '\n' && c != '\r');
        }
        let submitted = response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if let Some(clicked) = browse {
            *clicked |= ui.button(label).clicked();
        }
        PathField { response, submitted }
    })
    .inner
}

/// What [`path_field`] gave back.
pub struct PathField {
    pub response: egui::Response,
    /// Enter was pressed in the field.
    pub submitted: bool,
}

/// Title of a popup that is not a menu (the node search): the section style, aligned on the
/// left edge of the popup's contents.
pub fn popup_title(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text.to_uppercase()).size(TEXT_SECTION).strong().color(TEXT_SOFT));
}

/// Title bar drawn by hand, for the windows that put their own buttons in it (the code windows):
/// the band, the heading-size centred title and the close cross of egui's title bars. `buttons`
/// adds the extra buttons, right to left, left of the cross; `close_tooltip` names the cross. `sense`: what the band senses (a
/// drag moves a docked window). Returns whether the cross was clicked, and the band's response.
pub fn window_title_bar(ui: &mut egui::Ui, title: &str, hint: &str, close_tooltip: &str, sense: egui::Sense, buttons: impl FnOnce(&mut egui::Ui)) -> (bool, egui::Response) {
    let band = ui.painter().add(egui::Shape::Noop);
    let heading = egui::TextStyle::Heading.resolve(ui.style());
    let row_height = ui.fonts_mut(|f| f.row_height(&heading));
    let inner = ui.max_rect();
    let top = egui::Rect::from_min_size(inner.min, egui::vec2(inner.width(), row_height));
    let response = ui.interact(top, ui.scope_id().with("title-bar"), sense);
    let mut closed = false;
    ui.scope_builder(egui::UiBuilder::new().max_rect(top).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
        let (rect, close) = ui.allocate_exact_size(egui::vec2(row_height, row_height), egui::Sense::click());
        let cross = egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(ui.spacing().icon_width)).shrink(SPACE_2XS);
        let visuals = ui.style().interact(&close);
        ui.painter().line_segment([cross.left_top(), cross.right_bottom()], visuals.fg_stroke);
        ui.painter().line_segment([cross.right_top(), cross.left_bottom()], visuals.fg_stroke);
        closed = close.on_hover_text(close_tooltip).clicked();
        buttons(ui);
    });
    let galley = ui.fonts_mut(|f| f.layout_no_wrap(title.to_string(), heading, TEXT));
    ui.painter().galley(egui::pos2(top.center().x - galley.size().x / 2.0, top.top()), galley, TEXT);
    let response = response.on_hover_text(hint);
    let margin = SPACE_L;
    let band_rect = egui::Rect::from_min_max(top.min - egui::vec2(margin, margin), egui::pos2(top.max.x + margin, top.max.y + margin));
    let mut radius = CornerRadius::same(RADIUS_LARGE);
    radius.sw = 0;
    radius.se = 0;
    ui.painter().set(band, egui::Shape::rect_filled(band_rect, radius, ui.visuals().widgets.open.weak_bg_fill));
    // Below the band: the same gap as under egui's title bar (its margin, then the window's).
    ui.advance_cursor_after_rect(egui::Rect::from_min_max(top.min, egui::pos2(top.max.x, top.max.y + 2.0 * margin - ui.spacing().item_spacing.y)));
    (closed, response)
}

// --- Applying to the egui context --------------------------------------------------------------

/// Applies the theme: visuals, icon font, minimum readable font sizes, spacing.
pub fn apply(ctx: &egui::Context) {
    ctx.set_visuals(visual());
    ctx.set_fonts(fonts());
    ctx.all_styles_mut(style);
}

/// The global egui style, from the tokens: text styles, spacing, controls, menus and windows.
/// Every `Ui` starts from it; a zone only overrides it locally, with tokens.
pub fn style(s: &mut egui::Style) {
    s.text_styles = [
        (TextStyle::Small, FontId::new(TEXT_SMALL, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(TEXT_BODY, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(TEXT_BODY, FontFamily::Proportional)),
        (TextStyle::Heading, FontId::new(TEXT_HEADING, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(TEXT_MONO, FontFamily::Monospace)),
    ]
    .into();
    let sp = &mut s.spacing;
    sp.item_spacing = egui::vec2(SPACE_M, SPACE_S);
    // Vertical padding: the text height plus 2 x 2XS stays within CONTROL_HEIGHT, so every
    // control has the same height.
    sp.button_padding = egui::vec2(SPACE_M, SPACE_2XS);
    sp.interact_size.y = CONTROL_HEIGHT;
    sp.indent = SPACE_XL;
    sp.icon_spacing = SPACE_XS;
    sp.menu_spacing = SPACE_2XS;
    sp.menu_margin = margin(SPACE_M);
    sp.window_margin = margin(SPACE_L);
    sp.slider_width = 160.0;
    sp.slider_rail_height = SPACE_S;
    sp.combo_width = 140.0;
    sp.scroll.bar_inner_margin = SPACE_XS;
    s.interaction.tooltip_delay = 0.35;
}

/// Font definitions: egui's defaults and the Phosphor icon font, also used as a fallback
/// for proportional text, so that an icon can be written in any label (see [`icon_button`]).
fn fonts() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    // Phosphor's metrics put its glyphs below the text line: raise them to sit centred on it.
    if let Some(data) = fonts.font_data.get_mut("phosphor") {
        let mut tweaked = (**data).clone();
        tweaked.tweak.y_offset_factor = -0.05;
        *data = std::sync::Arc::new(tweaked);
    }
    fonts
}

/// Size of the icons of the buttons (points).
const ICON_SIZE: f32 = 16.0;

/// Button showing a Phosphor icon (a `egui_phosphor::regular` glyph), with its tooltip. The
/// glyph is the only content: the tooltip names the action for the reader and for screen readers.
pub fn icon_button(ui: &mut egui::Ui, glyph: &str, tooltip: &str) -> egui::Response {
    ui.add(egui::Button::new(egui::RichText::new(glyph).size(ICON_SIZE))).on_hover_text(tooltip)
}

fn visual() -> Visuals {
    let mut v = Visuals::dark();
    v.override_text_color = None;
    v.panel_fill = BACKGROUND_PANEL;
    v.window_fill = BACKGROUND_PANEL;
    v.extreme_bg_color = BACKGROUND_HOLLOW;
    v.faint_bg_color = BACKGROUND_CARD;
    v.code_bg_color = BACKGROUND_HOLLOW;
    v.window_stroke = Stroke::new(STROKE, BORDER);
    v.window_corner_radius = CornerRadius::same(RADIUS_LARGE);
    v.menu_corner_radius = CornerRadius::same(RADIUS);
    v.window_shadow = WINDOW_SHADOW;
    v.popup_shadow = POPUP_SHADOW;
    v.hyperlink_color = ACCENT;
    v.warn_fg_color = WARNING;
    v.error_fg_color = ERROR_TEXT;
    v.selection.bg_fill = Color32::from_rgba_unmultiplied(96, 156, 245, 70);
    v.selection.stroke = Stroke::new(STROKE, ACCENT);

    let radius = CornerRadius::same(RADIUS_SMALL);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = BACKGROUND_PANEL;
    w.noninteractive.weak_bg_fill = BACKGROUND_PANEL;
    w.noninteractive.bg_stroke = Stroke::new(STROKE, BORDER);
    w.noninteractive.fg_stroke = Stroke::new(STROKE, TEXT);
    w.noninteractive.corner_radius = radius;
    w.inactive.bg_fill = Color32::from_rgb(46, 49, 58);
    w.inactive.weak_bg_fill = Color32::from_rgb(42, 45, 53);
    w.inactive.bg_stroke = Stroke::new(STROKE, Color32::from_rgb(58, 62, 72));
    w.inactive.fg_stroke = Stroke::new(STROKE, TEXT);
    w.inactive.corner_radius = radius;
    w.hovered.bg_fill = Color32::from_rgb(58, 63, 76);
    w.hovered.weak_bg_fill = Color32::from_rgb(52, 57, 69);
    w.hovered.bg_stroke = Stroke::new(STROKE, ACCENT);
    w.hovered.fg_stroke = Stroke::new(STROKE_ACCENT, Color32::WHITE);
    w.hovered.corner_radius = radius;
    w.active.bg_fill = Color32::from_rgb(66, 94, 150);
    w.active.weak_bg_fill = Color32::from_rgb(60, 84, 134);
    w.active.bg_stroke = Stroke::new(STROKE, ACCENT);
    w.active.fg_stroke = Stroke::new(STROKE_STRONG, Color32::WHITE);
    w.active.corner_radius = radius;
    w.open.bg_fill = Color32::from_rgb(46, 49, 58);
    w.open.weak_bg_fill = Color32::from_rgb(46, 49, 58);
    w.open.corner_radius = radius;
    v
}

// --- zone: viewer ---
//
// Helpers of the "viewer" zone (viewer, preview modes, mapping, 3D framing), added by its own task: keep them inside this section so
// that zones edited in parallel never touch the same lines. See docs/dev/ui-audit/CHARTE.md.
//
// An image (viewer, framing view) is always shown at its aspect ratio, centred, over neutral
// bands ([`LETTERBOX`]) that are never the black of the image itself: where the image ends stays
// visible. The mapping handles and the 3D gizmo are drawn with the tokens below.

/// Bands around an image shown at its aspect ratio: neutral, darker than the panels.
pub const LETTERBOX: Color32 = BACKGROUND_HOLLOW;
/// Room between the edge of the viewer and its image: the mapping handles sitting on the image
/// edges (hovered radius and its ring) stay whole inside the viewer.
pub const VIEWER_INSET: f32 = SPACE_L;
/// Radius of a mapping handle; hovered, it grows by [`STROKE_STRONG`].
pub const HANDLE_RADIUS: f32 = SPACE_XS + STROKE;
/// Dark ring around a mapping handle and halo under its lines: readable over any image.
pub const HANDLE_HALO: f32 = STROKE_STRONG;
/// Gap between a hovered handle and its accent ring.
pub const HANDLE_RING_GAP: f32 = SPACE_2XS + STROKE;
/// Outline of the mapping test pattern.
pub const MIRE_OUTLINE: f32 = STROKE_STRONG + STROKE;
/// Overlay band over an image (mapping help on the output window, flight state of the framing
/// view): translucent black so that the image stays visible under it.
pub const OVERLAY: Color32 = Color32::from_black_alpha(180);
/// Gizmo of the framing view: diameter of the orbit ball and side of its buttons.
pub const GIZMO_BALL: f32 = SPACE_2XL * 3.5;
pub const GIZMO_BUTTON: f32 = CONTROL_HEIGHT + SPACE_L;
/// Icons of the gizmo buttons: the title size, readable over the image.
pub const GIZMO_ICON: f32 = TEXT_TITLE;
/// Width of the side column of the framing window (viewpoints, keys).
pub const FRAMING_SIDE_WIDTH: f32 = SPACE_2XL * 11.0;
/// Default size of the framing window, bounded by the work area.
pub const FRAMING_SIZE: egui::Vec2 = egui::vec2(SPACE_2XL * 42.0, SPACE_2XL * 27.0);
/// Smallest size of the framing window.
pub const FRAMING_MIN_SIZE: egui::Vec2 = egui::vec2(SPACE_2XL * 24.0, SPACE_2XL * 16.0);

/// Paints `texture` at the aspect ratio `ratio` (width / height) centred in `area` inset by
/// `inset`, over the neutral bands that fill `area`; the image rectangle itself is black under the
/// texture (a transparent image reads as on the output). Without a texture, `empty` is written in
/// the middle. Returns the rectangle the image covers.
pub fn paint_image_fit(p: &egui::Painter, area: egui::Rect, inset: f32, ratio: f32, texture: Option<egui::TextureId>, empty: &str) -> egui::Rect {
    let image = fit_ratio(area.shrink(inset), ratio);
    p.rect_filled(area, CornerRadius::same(RADIUS_SMALL), LETTERBOX);
    match texture {
        Some(t) => {
            p.rect_filled(image, 0.0, Color32::BLACK);
            p.image(t, image, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
        }
        None => {
            p.text(area.center(), egui::Align2::CENTER_CENTER, empty, FontId::proportional(TEXT_BODY), TEXT_SOFT);
        }
    }
    image
}

/// Largest rectangle of aspect ratio `ratio` (width / height) centred in `area`: the image is
/// never stretched. A degenerate area or ratio gives `area`.
pub fn fit_ratio(area: egui::Rect, ratio: f32) -> egui::Rect {
    if area.width() <= 0.0 || area.height() <= 0.0 || !ratio.is_finite() || ratio <= 0.0 {
        return area;
    }
    let size = if area.width() / area.height() > ratio {
        egui::vec2(area.height() * ratio, area.height())
    } else {
        egui::vec2(area.width(), area.width() / ratio)
    };
    egui::Rect::from_center_size(area.center(), size)
}

#[cfg(test)]
mod viewer_tests {
    use super::*;

    #[test]
    fn an_image_is_never_stretched() {
        let area = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(400.0, 400.0));
        let wide = fit_ratio(area, 16.0 / 9.0);
        assert!((wide.width() / wide.height() - 16.0 / 9.0).abs() < 1e-4 && wide.width() == 400.0);
        assert_eq!(wide.center(), area.center());
        let tall = fit_ratio(area, 0.5);
        assert!((tall.width() / tall.height() - 0.5).abs() < 1e-4 && tall.height() == 400.0);
        assert_eq!(fit_ratio(area, 0.0), area);
        assert_eq!(fit_ratio(area, f32::NAN), area);
    }

    #[test]
    fn handles_fit_in_the_viewer_inset() {
        // The hovered handle, its dark ring and its accent ring stay inside the bands.
        assert!(HANDLE_RADIUS + STROKE_STRONG + HANDLE_RING_GAP + STROKE_ACCENT <= VIEWER_INSET);
    }
}

/// Overlay text block over an image: lines wrapped to `width`, on an [`OVERLAY`] band with the
/// menu margin, its top left corner at `at`. Each line comes with its colour. Returns the band.
pub fn paint_overlay(p: &egui::Painter, at: egui::Pos2, width: f32, lines: &[(String, Color32)]) -> egui::Rect {
    let font = FontId::proportional(TEXT_BODY);
    let inner = (width - 2.0 * SPACE_M).max(SPACE_2XL);
    let galleys: Vec<_> = lines.iter().map(|(t, c)| p.layout(t.clone(), font.clone(), *c, inner)).collect();
    let w = galleys.iter().map(|g| g.size().x).fold(0.0, f32::max);
    let h = galleys.iter().map(|g| g.size().y).sum::<f32>() + SPACE_2XS * galleys.len().saturating_sub(1) as f32;
    let band = egui::Rect::from_min_size(at, egui::vec2(w + 2.0 * SPACE_M, h + 2.0 * SPACE_XS));
    p.rect_filled(band, CornerRadius::same(RADIUS_SMALL), OVERLAY);
    let mut y = band.min.y + SPACE_XS;
    for g in galleys {
        let height = g.size().y;
        p.galley(egui::pos2(band.min.x + SPACE_M, y), g, TEXT);
        y += height + SPACE_2XS;
    }
    band
}

/// A state shown as a small accent tag (mapping test pattern on, frozen image): the accent text
/// on the selection fill, one control high, so that it reads as a state and not as a button.
pub fn state_tag(ui: &mut egui::Ui, text: &str, color: Color32, tooltip: &str) -> egui::Response {
    let label = egui::RichText::new(text).size(TEXT_SMALL).color(color);
    egui::Frame::new()
        .fill(color.gamma_multiply(0.18))
        .corner_radius(CornerRadius::same(RADIUS_SMALL))
        .inner_margin(margin_xy(SPACE_S, SPACE_2XS))
        .show(ui, |ui| ui.add(egui::Label::new(label).selectable(false)))
        .inner
        .on_hover_text(tooltip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_short_and_stable() {
        assert_eq!(format_value(0.0), "0");
        assert_eq!(format_value(0.256), "0.26");
        assert_eq!(format_value(-3.27159), "-3.27");
        assert_eq!(format_value(12.345), "12.3");
        assert_eq!(format_value(440.4), "440");
        assert_eq!(format_value(2500.0), "2.5k");
        assert_eq!(format_value(44100.0), "44k");
        assert_eq!(format_value(f32::NAN), "-");
        assert!(format_value(-12345.678).chars().count() <= 5);
    }

    #[test]
    fn categories_are_distinguished() {
        assert_eq!(category("texture.noise", "Texture"), "Texture");
        assert_eq!(category("channels.camera3d", "Canaux"), "3D");
        assert_eq!(category("texture.relief3d", "Texture"), "3D");
        assert_eq!(category("geometry.sphere", "Geometrie"), "3D");
        assert_eq!(category("audio.analysis", "Canaux"), "Audio");
        assert_eq!(category("ableton.notes", "Ableton"), "Ableton");
        assert_eq!(category("component", "Composant"), "Composant");
        assert_eq!(category("output.screen", "Sortie"), "Sortie");
        // Each category has its own color.
        let mut colors: Vec<_> = categories().iter().map(|c| color_category(c)).collect();
        colors.sort_by_key(|c| c.to_array());
        colors.dedup();
        assert_eq!(colors.len(), categories().len());
    }

    #[test]
    fn a_too_long_name_is_truncated_with_an_ellipsis() {
        assert_eq!(truncate("abc", 5), "abc");
        assert_eq!(truncate("abcdefgh", 5), "abcd…");
    }

    #[test]
    fn the_spacing_scale_grows() {
        let scale = [SPACE_2XS, SPACE_XS, SPACE_S, SPACE_M, SPACE_L, SPACE_XL, SPACE_2XL];
        assert!(scale.windows(2).all(|w| w[0] < w[1]), "{scale:?}");
        // Margins are whole points: every step must convert exactly.
        assert!(scale.iter().all(|v| v.fract() == 0.0));
        assert!(RADIUS_SMALL < RADIUS && RADIUS < RADIUS_LARGE);
        assert!(STROKE < STROKE_ACCENT && STROKE_ACCENT < STROKE_STRONG);
    }

    #[test]
    fn the_text_hierarchy_is_readable_and_ordered() {
        for size in [TEXT_SMALL, TEXT_BODY, TEXT_SECTION, TEXT_HEADING, TEXT_TITLE, TEXT_MONO] {
            assert!(size >= TEXT_MIN, "{size} is below the minimum readable size");
        }
        assert!(TEXT_SMALL < TEXT_BODY && TEXT_BODY < TEXT_HEADING && TEXT_HEADING < TEXT_TITLE);
    }

    #[test]
    fn the_global_style_comes_from_the_tokens() {
        let mut s = egui::Style::default();
        style(&mut s);
        assert_eq!(s.spacing.item_spacing, egui::vec2(SPACE_M, SPACE_S));
        assert_eq!(s.spacing.interact_size.y, CONTROL_HEIGHT);
        assert_eq!(s.spacing.window_margin, margin(SPACE_L));
        assert_eq!(s.spacing.menu_margin, margin(SPACE_M));
        assert_eq!(s.text_styles[&TextStyle::Body].size, TEXT_BODY);
        assert_eq!(s.text_styles[&TextStyle::Heading].size, TEXT_HEADING);
        // A button of body text fits the control height: all controls line up.
        assert!(TEXT_BODY * 1.3 + 2.0 * s.spacing.button_padding.y <= CONTROL_HEIGHT);
    }

    #[test]
    fn surfaces_use_the_tokens() {
        assert_eq!(frame_card().corner_radius, CornerRadius::same(RADIUS));
        assert_eq!(frame_window().inner_margin, margin(SPACE_L));
        assert_eq!(frame_hollow().stroke, Stroke::NONE, "a recessed field has no border");
        assert_eq!(frame_cell(false).stroke.width, STROKE);
        assert_eq!(frame_cell(true).stroke, Stroke::new(STROKE_ACCENT, ACCENT));
        assert_eq!(frame_side_panel().fill, BACKGROUND_PANEL);
    }
}
