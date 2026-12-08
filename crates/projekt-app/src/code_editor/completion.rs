//! Completion candidates of the code editor: language keywords, types, builtin functions and
//! the prelude of the node (the names the engine declares around the user code).

use super::highlight::{Language, is_ident_char};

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

/// All candidates for `language`: keywords, types, functions, then the prelude.
pub fn candidates(language: Language) -> Vec<Item> {
    let (keywords, types, functions, prelude) = match language {
        Language::Wgsl => (WGSL_KEYWORDS, WGSL_TYPES, WGSL_FUNCTIONS, WGSL_PRELUDE),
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
        let glsl = candidates(Language::Glsl);
        assert!(glsl.iter().any(|i| i.label == "iTime"));
        assert!(!glsl.iter().any(|i| i.label == "smoothstep" && i.kind == ItemKind::Keyword));
    }
}
