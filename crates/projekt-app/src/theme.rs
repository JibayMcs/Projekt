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
    ui.add_space(6.0);
    ui.label(
        egui::RichText::new(text.to_uppercase())
            .size(11.5)
            .strong()
            .color(TEXT_SOFT),
    );
    ui.add_space(1.0);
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

// --- Inner margins -----------------------------------------------------------------------------

/// Horizontal inner margin of menu items, popup entries and selectable rows (pixels): the hover
/// highlight must not touch the text.
pub const ITEM_PADDING_X: f32 = 8.0;

/// Inner margin of single-line text fields (pixels), on every side. Used with `TextEdit::margin`
/// so that the text never sticks to the border, whatever the enclosing menu style.
pub const FIELD_MARGIN: Margin = Margin::symmetric(8, 3);

/// Restores a comfortable horizontal padding in a menu or popup. egui's menu style sets
/// `button_padding.x` to 2 px, which glues the hover highlight to the text. Call it first in the
/// closure of each menu (`menu_button`, `MenuBar`, context menu, popup).
pub fn menu_padding(ui: &mut egui::Ui) {
    ui.style_mut().spacing.button_padding.x = ITEM_PADDING_X;
}

// --- Applying to the egui context --------------------------------------------------------------

/// Applies the theme: visuals, icon font, minimum readable font sizes, spacing.
pub fn apply(ctx: &egui::Context) {
    ctx.set_visuals(visual());
    ctx.set_fonts(fonts());
    ctx.all_styles_mut(|s| {
        s.text_styles = [
            (TextStyle::Small, FontId::new(12.5, FontFamily::Proportional)),
            (TextStyle::Body, FontId::new(13.5, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(13.5, FontFamily::Proportional)),
            (TextStyle::Heading, FontId::new(17.0, FontFamily::Proportional)),
            (TextStyle::Monospace, FontId::new(12.5, FontFamily::Monospace)),
        ]
        .into();
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(9.0, 3.0);
        s.spacing.interact_size.y = 24.0;
        s.spacing.indent = 16.0;
        s.spacing.menu_spacing = 2.0;
        s.interaction.tooltip_delay = 0.35;
        s.spacing.slider_width = 160.0;
        s.spacing.slider_rail_height = 6.0;
        s.spacing.combo_width = 140.0;
        s.spacing.menu_margin = Margin::same(8);
        s.spacing.window_margin = Margin::same(10);
    });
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
    v.faint_bg_color = Color32::from_rgb(31, 33, 39);
    v.code_bg_color = BACKGROUND_HOLLOW;
    v.window_stroke = Stroke::new(1.0, BORDER);
    v.window_corner_radius = CornerRadius::same(8);
    v.menu_corner_radius = CornerRadius::same(6);
    v.window_shadow = Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(110) };
    v.popup_shadow = Shadow { offset: [0, 4], blur: 12, spread: 0, color: Color32::from_black_alpha(100) };
    v.hyperlink_color = ACCENT;
    v.warn_fg_color = WARNING;
    v.error_fg_color = ERROR_TEXT;
    v.selection.bg_fill = Color32::from_rgba_unmultiplied(96, 156, 245, 70);
    v.selection.stroke = Stroke::new(1.0, ACCENT);

    let radius = CornerRadius::same(5);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = BACKGROUND_PANEL;
    w.noninteractive.weak_bg_fill = BACKGROUND_PANEL;
    w.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    w.noninteractive.corner_radius = radius;
    w.inactive.bg_fill = Color32::from_rgb(46, 49, 58);
    w.inactive.weak_bg_fill = Color32::from_rgb(42, 45, 53);
    w.inactive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(58, 62, 72));
    w.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    w.inactive.corner_radius = radius;
    w.hovered.bg_fill = Color32::from_rgb(58, 63, 76);
    w.hovered.weak_bg_fill = Color32::from_rgb(52, 57, 69);
    w.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
    w.hovered.fg_stroke = Stroke::new(1.5, Color32::WHITE);
    w.hovered.corner_radius = radius;
    w.active.bg_fill = Color32::from_rgb(66, 94, 150);
    w.active.weak_bg_fill = Color32::from_rgb(60, 84, 134);
    w.active.bg_stroke = Stroke::new(1.0, ACCENT);
    w.active.fg_stroke = Stroke::new(2.0, Color32::WHITE);
    w.active.corner_radius = radius;
    w.open.bg_fill = Color32::from_rgb(46, 49, 58);
    w.open.weak_bg_fill = Color32::from_rgb(46, 49, 58);
    w.open.corner_radius = radius;
    v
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
}
