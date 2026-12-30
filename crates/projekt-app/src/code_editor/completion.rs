//! Completion candidates of the code editor: language keywords, types, builtin functions and
//! the prelude of the node (the names the engine declares around the user code).

use egui::{Id, Order, Rect, RichText};

use super::highlight::{Language, is_ident_char};
use crate::theme;

/// Rows of the completion popup.
pub const POPUP_ROWS: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    Keyword,
    Type,
    Function,
    /// Uniform, parameter, input texture or alias of the prelude.
    Variable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    pub label: &'static str,
    pub kind: ItemKind,
}

const WGSL_KEYWORDS: &[&str] = &[
    "alias", "break", "case", "const", "continue", "continuing", "default", "discard", "else", "enable", "false", "fn",
    "for", "if", "let", "loop", "override", "return", "struct", "switch", "true", "var", "while",
];

const WGSL_TYPES: &[&str] = &[
    "bool", "f32", "i32", "u32", "f16", "vec2f", "vec3f", "vec4f", "vec2i", "vec3i", "vec4i", "vec2u", "vec3u", "vec4u",
    "mat2x2f", "mat3x3f", "mat4x4f", "array", "atomic", "ptr", "sampler", "sampler_comparison", "texture_2d",
    "texture_2d_array", "texture_3d", "texture_cube", "texture_depth_2d",
];

const WGSL_FUNCTIONS: &[&str] = &[
    "abs", "acos", "all", "any", "arrayLength", "asin", "atan", "atan2", "ceil", "clamp", "cos", "cross", "degrees",
    "distance", "dot", "exp", "exp2", "floor", "fma", "fract", "length", "log", "log2", "max", "min", "mix", "normalize",
    "pow", "radians", "reflect", "round", "saturate", "select", "sign", "sin", "smoothstep", "sqrt", "step", "tan",
    "textureDimensions", "textureLoad", "textureSample", "textureSampleLevel", "textureStore", "transpose", "trunc",
    "workgroupBarrier",
];

const GLSL_KEYWORDS: &[&str] = &["break", "const", "continue", "do", "else", "for", "if", "in", "out", "return", "uniform", "while"];

const GLSL_TYPES: &[&str] = &["void", "bool", "int", "uint", "float", "vec2", "vec3", "vec4", "mat2", "mat3", "mat4", "sampler2D"];

const GLSL_FUNCTIONS: &[&str] = &[
    "abs", "clamp", "cos", "cross", "distance", "dot", "exp", "floor", "fract", "length", "max", "min", "mix", "mod",
    "normalize", "pow", "reflect", "round", "sign", "sin", "smoothstep", "sqrt", "step", "tan", "texture", "textureLod",
];

/// Names declared by the WGSL node preamble (`texture.shader`, see `shader_source` in the engine).
const WGSL_PRELUDE: &[&str] = &[
    "u", "p1", "p2", "p3", "p4", "p5", "p6", "p7", "p8", "c1", "c2", "a", "b", "smp", "sample_texture", "image",
];

/// Names declared by the compute node preamble (`texture.compute`, see `PREAMBLE` in the engine).
const WGSL_COMPUTE_PRELUDE: &[&str] = &[
    "p1", "p2", "p3", "p4", "p5", "p6", "p7", "p8", "p9", "p10", "p11", "p12", "p13", "p14", "p15", "p16", "c1", "c2",
    "a", "b", "c", "d", "smp", "sample_texture", "previous", "output", "state", "count", "channels", "channel",
    "channel_count", "time", "dt", "frame", "resolution", "pass_index", "pass_count", "compute",
];

/// Names given to the code of a particle force (`geometry.particle_force`, see `CUSTOM_PRELUDE`
/// in the engine), and the members of `Particle`.
const WGSL_FORCE_PRELUDE: &[&str] = &[
    "force", "Particle", "position", "velocity", "age", "life", "size", "id", "time", "dt", "origin", "center", "axis",
    "p1", "p2", "p3", "p4", "p5", "p6", "p7", "p8", "random", "noise", "particle_color",
];

/// Names declared by the GLSL node preamble (`texture.glsl`, its `#define` aliases and inputs).
const GLSL_PRELUDE: &[&str] = &[
    "u", "p1", "p2", "p3", "p4", "p5", "p6", "p7", "p8", "c1", "c2", "a", "b", "smp", "iTime", "iResolution", "iDt",
    "iChannel0", "iChannel1", "image",
];

const RHAI_KEYWORDS: &[&str] = &[
    "break", "catch", "const", "continue", "do", "else", "false", "fn", "for", "if", "in", "let", "loop", "return",
    "switch", "throw", "true", "try", "until", "while",
];

const RHAI_FUNCTIONS: &[&str] = &[
    "abs", "ceiling", "clamp", "contains", "cos", "exp", "filter", "floor", "keys", "len", "lerp", "ln", "log", "map",
    "max", "min", "print", "push", "reduce", "round", "sign", "sin", "sqrt", "tan", "to_float", "to_int", "values",
];

/// Variables the `channels.script` node gives to its script.
const RHAI_PRELUDE: &[&str] = &["a", "b", "time", "dt", "tempo", "beats", "beat", "bar", "playing", "state"];

/// Function of the expressions that reads a channel of another node.
pub const CHANNEL_FUNCTION: &str = "ch";

/// Variables given to the expression of a parameter (see `docs/dev/td/expressions.md`).
const EXPRESSION_PRELUDE: &[&str] = &["time", "dt", "tempo", "beats", "beat", "bar", "playing", "value"];

/// Candidates of an expression: its variables, then the functions of the language (without the
/// keywords and the printing, of no use in a formula).
pub fn expression_candidates() -> Vec<Item> {
    let functions = [CHANNEL_FUNCTION].into_iter().chain(RHAI_FUNCTIONS.iter().copied().filter(|f| *f != "print"));
    let variables = EXPRESSION_PRELUDE.iter().map(|&label| Item { label, kind: ItemKind::Variable });
    variables.chain(functions.map(|label| Item { label, kind: ItemKind::Function })).collect()
}

/// Kind of a candidate, as a short label of the popup.
pub fn kind_name(kind: ItemKind) -> String {
    match kind {
        ItemKind::Keyword => projekt_i18n::t!("panel.code.kind.keyword"),
        ItemKind::Type => projekt_i18n::t!("panel.code.kind.type"),
        ItemKind::Function => projekt_i18n::t!("panel.code.kind.function"),
        ItemKind::Variable => projekt_i18n::t!("panel.code.kind.variable"),
    }
}

/// Draws the completion popup under the caret (`caret`, on screen), or above it when the window
/// has no room below: at most [`POPUP_ROWS`] candidates (`label`, `detail`), in two aligned
/// columns. Returns the row clicked and the place of the popup.
pub fn popup(ctx: &egui::Context, id: Id, caret: Rect, rows: &[(&str, &str)], selected: Option<usize>) -> (Option<usize>, Rect) {
    let mut clicked = None;
    let bounds = ctx.content_rect().shrink(theme::SPACE_L);
    let height = rows.len().min(POPUP_ROWS) as f32 * (theme::CONTROL_HEIGHT + theme::SPACE_2XS) + 2.0 * theme::SPACE_M;
    let above = caret.bottom() + height > bounds.bottom() && caret.top() - height > bounds.top();
    let (pivot, anchor) = if above { (egui::Align2::LEFT_BOTTOM, caret.left_top()) } else { (egui::Align2::LEFT_TOP, caret.left_bottom()) };
    let area = egui::Area::new(id).order(Order::Foreground).pivot(pivot).fixed_pos(anchor).constrain_to(bounds).show(ctx, |ui| {
        theme::frame_popup().show(ui, |ui| {
            egui::Grid::new(id.with("grid")).num_columns(2).spacing([theme::SPACE_L, theme::SPACE_2XS]).show(ui, |ui| {
                for (i, (label, detail)) in rows.iter().take(POPUP_ROWS).enumerate() {
                    if ui.selectable_label(selected == Some(i), RichText::new(*label).monospace()).clicked() {
                        clicked = Some(i);
                    }
                    ui.label(RichText::new(*detail).size(theme::TEXT_SMALL).color(theme::TEXT_SOFT));
                    ui.end_row();
                }
            });
        });
    });
    (clicked, area.response.rect)
}

/// All candidates for `language`: keywords, types, functions, then the prelude.
pub fn candidates(language: Language) -> Vec<Item> {
    let (keywords, types, functions, prelude) = match language {
        Language::Wgsl => (WGSL_KEYWORDS, WGSL_TYPES, WGSL_FUNCTIONS, WGSL_PRELUDE),
        Language::WgslCompute => (WGSL_KEYWORDS, WGSL_TYPES, WGSL_FUNCTIONS, WGSL_COMPUTE_PRELUDE),
        Language::WgslForce => (WGSL_KEYWORDS, WGSL_TYPES, WGSL_FUNCTIONS, WGSL_FORCE_PRELUDE),
        Language::Glsl => (GLSL_KEYWORDS, GLSL_TYPES, GLSL_FUNCTIONS, GLSL_PRELUDE),
        Language::Rhai => (RHAI_KEYWORDS, &[][..], RHAI_FUNCTIONS, RHAI_PRELUDE),
    };
    let mut items = Vec::new();
    items.extend(keywords.iter().map(|&label| Item { label, kind: ItemKind::Keyword }));
    items.extend(types.iter().map(|&label| Item { label, kind: ItemKind::Type }));
    items.extend(functions.iter().map(|&label| Item { label, kind: ItemKind::Function }));
    items.extend(prelude.iter().map(|&label| Item { label, kind: ItemKind::Variable }));
    items
}

/// Byte offset where the identifier ending at `cursor` starts, and that identifier.
pub fn word_before(text: &str, cursor: usize) -> (usize, &str) {
    let before = &text[..cursor.min(text.len())];
    let start = before.char_indices().rev().take_while(|&(_, c)| is_ident_char(c)).last().map_or(before.len(), |(i, _)| i);
    (start, &before[start..])
}

/// Candidates starting with `prefix` (case insensitive), best matches first: exact-case
/// prefixes before the others, then shorter labels, then alphabetical order. An exact match
/// of the prefix itself is dropped (nothing to complete). An empty prefix matches everything.
pub fn filter<'a>(items: &'a [Item], prefix: &str) -> Vec<&'a Item> {
    let lower = prefix.to_lowercase();
    let mut found: Vec<(u8, &Item)> = items
        .iter()
        .filter(|item| item.label != prefix)
        .filter_map(|item| {
            if item.label.starts_with(prefix) {
                Some((0, item))
            } else if item.label.to_lowercase().starts_with(&lower) {
                Some((1, item))
            } else {
                None
            }
        })
        .collect();
    found.sort_by(|(ra, a), (rb, b)| ra.cmp(rb).then(a.label.len().cmp(&b.label.len())).then(a.label.cmp(b.label)));
    found.into_iter().map(|(_, item)| item).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_before_cursor() {
        assert_eq!(word_before("let x = tex", 11), (8, "tex"));
        assert_eq!(word_before("a(", 2), (2, ""));
        assert_eq!(word_before("éa", 3), (0, "éa"));
    }

    #[test]
    fn filter_by_prefix_orders_matches() {
        let items = candidates(Language::Wgsl);
        let found: Vec<&str> = filter(&items, "tex").iter().map(|i| i.label).collect();
        assert_eq!(found.first(), Some(&"texture_2d"));
        assert!(found.contains(&"textureSample"));
        assert!(found.iter().all(|l| l.starts_with("tex")));
        // Shorter labels come first among the same rank.
        let pos = |l: &str| found.iter().position(|x| *x == l).unwrap();
        assert!(pos("textureLoad") < pos("textureSampleLevel"));
    }

    #[test]
    fn filter_is_case_insensitive_and_drops_exact_match() {
        let items = candidates(Language::Wgsl);
        let found: Vec<&str> = filter(&items, "VEC4").iter().map(|i| i.label).collect();
        assert!(found.contains(&"vec4f"));
        assert!(filter(&items, "fn").iter().all(|i| i.label != "fn"));
        assert!(filter(&items, "zzz").is_empty());
    }

    #[test]
    fn prelude_names_are_offered() {
        let items = candidates(Language::Wgsl);
        let p: Vec<&str> = filter(&items, "p").iter().map(|i| i.label).collect();
        assert!(p.contains(&"p1") && p.contains(&"p8"));
        assert!(items.iter().any(|i| i.label == "sample_texture" && i.kind == ItemKind::Variable));
        let compute = candidates(Language::WgslCompute);
        for name in ["state", "previous", "output", "pass_index", "frame", "p16", "channel"] {
            assert!(compute.iter().any(|i| i.label == name && i.kind == ItemKind::Variable), "{name}");
        }
        assert!(!compute.iter().any(|i| i.label == "image"));
        let force = candidates(Language::WgslForce);
        for name in ["force", "velocity", "origin", "p8", "noise"] {
            assert!(force.iter().any(|i| i.label == name && i.kind == ItemKind::Variable), "{name}");
        }
        let glsl = candidates(Language::Glsl);
        assert!(glsl.iter().any(|i| i.label == "iTime"));
        assert!(!glsl.iter().any(|i| i.label == "smoothstep" && i.kind == ItemKind::Keyword));
    }
}
