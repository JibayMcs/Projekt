//! Hand-written tokenizer of the WGSL, GLSL and Rhai code editor, and the layout job that colors
//! the tokens. Only the lexical level is handled: keywords, types, builtins, numbers,
//! comments, attributes (`@group`, `#version`); there is no parser.

use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId};

/// Language of the buffer: it selects the keyword tables and the prelude.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Wgsl,
    /// WGSL of a compute node: same language, other names in the prelude.
    WgslCompute,
    /// WGSL of a particle force: same language, other names in the prelude.
    WgslForce,
    Glsl,
    Rhai,
}

/// Lexical class of a token, which selects its color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Keyword,
    Type,
    Builtin,
    Number,
    Comment,
    /// String and character literals (Rhai only, shaders have none).
    Text,
    Attribute,
    Ident,
    Punct,
    Space,
}

/// A token: byte range `start..end` of the source text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: Kind,
    pub start: usize,
    pub end: usize,
}

const WGSL_KEYWORDS: &[&str] = &[
    "alias", "break", "case", "const", "const_assert", "continue", "continuing", "default", "diagnostic", "discard",
    "else", "enable", "false", "fn", "for", "if", "let", "loop", "override", "requires", "return", "struct", "switch",
    "true", "var", "while",
];

/// Scalar and resource types; the `vecN`, `matNxM` and `texture_*` families are matched by prefix.
const WGSL_TYPES: &[&str] = &["bool", "f16", "f32", "i32", "u32", "array", "atomic", "ptr", "sampler", "sampler_comparison"];

const WGSL_BUILTINS: &[&str] = &[
    "abs", "acos", "all", "any", "arrayLength", "asin", "atan", "atan2", "bitcast", "ceil", "clamp", "cos", "cosh",
    "countLeadingZeros", "countOneBits", "countTrailingZeros", "cross", "degrees", "determinant", "distance", "dot",
    "dot4U8Packed", "dot4I8Packed", "dpdx", "dpdy", "exp", "exp2", "extractBits", "faceForward", "firstLeadingBit",
    "firstTrailingBit", "floor", "fma", "fract", "frexp", "fwidth", "insertBits", "inverseSqrt", "ldexp", "length",
    "log", "log2", "max", "min", "mix", "modf", "normalize", "pow", "quantizeToF16", "radians", "reflect", "refract",
    "reverseBits", "round", "saturate", "select", "sign", "sin", "sinh", "smoothstep", "sqrt", "step", "tan", "tanh",
    "transpose", "trunc", "pack4x8unorm", "unpack4x8unorm", "storageBarrier", "workgroupBarrier", "textureDimensions",
    "textureLoad", "textureSample", "textureSampleLevel", "textureSampleBias", "textureSampleGrad", "textureStore",
];

const GLSL_KEYWORDS: &[&str] = &[
    "break", "case", "const", "continue", "default", "discard", "do", "else", "false", "for", "if", "in", "inout",
    "out", "return", "struct", "switch", "true", "uniform", "while",
];

const GLSL_TYPES: &[&str] = &[
    "void", "bool", "int", "uint", "float", "vec2", "vec3", "vec4", "ivec2", "ivec3", "ivec4", "uvec2", "uvec3",
    "uvec4", "bvec2", "bvec3", "bvec4", "mat2", "mat3", "mat4", "sampler", "sampler2D", "texture2D",
];

const GLSL_BUILTINS: &[&str] = &[
    "abs", "clamp", "cos", "cross", "distance", "dot", "exp", "floor", "fract", "length", "max", "min", "mix", "mod",
    "normalize", "pow", "reflect", "round", "sign", "sin", "smoothstep", "sqrt", "step", "tan", "texture",
    "textureLod",
];

const RHAI_KEYWORDS: &[&str] = &[
    "break", "catch", "const", "continue", "do", "else", "false", "fn", "for", "if", "in", "let", "loop", "private",
    "return", "switch", "this", "throw", "true", "try", "until", "while",
];

const RHAI_BUILTINS: &[&str] = &[
    "abs", "ceiling", "clamp", "contains", "cos", "exp", "filter", "floor", "keys", "len", "lerp", "ln", "log", "map",
    "max", "min", "print", "push", "reduce", "round", "sign", "sin", "sqrt", "tan", "to_float", "to_int", "values",
    "PI", "E",
];

/// True for a WGSL type name: the table, the `vecN`/`matNxM` families (with their `f`, `i`,
/// `u`, `h` suffixes) and the `texture_*` family.
fn is_wgsl_type(word: &str) -> bool {
    WGSL_TYPES.contains(&word)
        || word.starts_with("texture_")
        || ((word.starts_with("vec") || word.starts_with("mat")) && word.chars().nth(3).is_some_and(|c| c.is_ascii_digit()))
}

fn classify_word(word: &str, lang: Language) -> Kind {
    match lang {
        Language::Wgsl | Language::WgslCompute | Language::WgslForce => {
            if WGSL_KEYWORDS.contains(&word) {
                Kind::Keyword
            } else if is_wgsl_type(word) {
                Kind::Type
            } else if WGSL_BUILTINS.contains(&word) {
                Kind::Builtin
            } else {
                Kind::Ident
            }
        }
        Language::Glsl => {
            if GLSL_KEYWORDS.contains(&word) {
                Kind::Keyword
            } else if GLSL_TYPES.contains(&word) {
                Kind::Type
            } else if GLSL_BUILTINS.contains(&word) {
                Kind::Builtin
            } else {
                Kind::Ident
            }
        }
        Language::Rhai => {
            if RHAI_KEYWORDS.contains(&word) {
                Kind::Keyword
            } else if RHAI_BUILTINS.contains(&word) {
                Kind::Builtin
            } else {
                Kind::Ident
            }
        }
    }
}

fn is_ident_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}

/// Characters of an identifier (ASCII letters, digits and `_` are the ones that matter here).
pub fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Splits `src` into tokens covering it entirely, in order.
pub fn tokenize(src: &str, lang: Language) -> Vec<Token> {
    let mut out = Vec::new();
    let mut chars = src.char_indices().peekable();
    let len = src.len();
    let next_byte = |chars: &mut std::iter::Peekable<std::str::CharIndices<'_>>| chars.peek().map_or(len, |&(i, _)| i);
    while let Some((start, c)) = chars.next() {
        let rest = &src[start..];
        let kind = if c.is_whitespace() {
            while chars.peek().is_some_and(|&(_, d)| d.is_whitespace()) {
                chars.next();
            }
            Kind::Space
        } else if rest.starts_with("//") {
            while chars.peek().is_some_and(|&(_, d)| d != '\n') {
                chars.next();
            }
            Kind::Comment
        } else if rest.starts_with("/*") {
            chars.next();
            let mut prev = '\0';
            for (_, d) in chars.by_ref() {
                if prev == '*' && d == '/' {
                    break;
                }
                prev = d;
            }
            Kind::Comment
        } else if lang == Language::Rhai && matches!(c, '"' | '\'' | '`') {
            let mut escaped = false;
            for (_, d) in chars.by_ref() {
                if d == c && !escaped {
                    break;
                }
                escaped = d == '\\' && !escaped;
            }
            Kind::Text
        } else if c.is_ascii_digit() || (c == '.' && rest[1..].starts_with(|d: char| d.is_ascii_digit())) {
            let mut prev = c;
            while let Some(&(_, d)) = chars.peek() {
                let exponent_sign = (d == '+' || d == '-') && (prev == 'e' || prev == 'E') && !rest.starts_with("0x");
                if !(d.is_ascii_alphanumeric() || d == '_' || d == '.' || exponent_sign) {
                    break;
                }
                prev = d;
                chars.next();
            }
            Kind::Number
        } else if is_ident_start(c) {
            while chars.peek().is_some_and(|&(_, d)| is_ident_char(d)) {
                chars.next();
            }
            let end = next_byte(&mut chars);
            classify_word(&src[start..end], lang)
        } else if c == '@' || (c == '#' && lang == Language::Glsl) {
            while chars.peek().is_some_and(|&(_, d)| is_ident_char(d)) {
                chars.next();
            }
            Kind::Attribute
        } else {
            Kind::Punct
        };
        let end = next_byte(&mut chars);
        out.push(Token { kind, start, end });
    }
    out
}

/// Colors of the dark theme of the editor.
pub struct Palette {
    pub text: Color32,
    pub keyword: Color32,
    pub ty: Color32,
    pub builtin: Color32,
    pub number: Color32,
    pub comment: Color32,
    pub string: Color32,
    pub attribute: Color32,
    pub punct: Color32,
}

impl Palette {
    pub const DARK: Palette = Palette {
        text: Color32::from_rgb(212, 212, 212),
        keyword: Color32::from_rgb(197, 134, 192),
        ty: Color32::from_rgb(78, 201, 176),
        builtin: Color32::from_rgb(220, 220, 170),
        number: Color32::from_rgb(181, 206, 168),
        comment: Color32::from_rgb(106, 153, 85),
        string: Color32::from_rgb(206, 145, 120),
        attribute: Color32::from_rgb(156, 220, 254),
        punct: Color32::from_rgb(180, 180, 180),
    };

    fn color(&self, kind: Kind) -> Color32 {
        match kind {
            Kind::Keyword => self.keyword,
            Kind::Type => self.ty,
            Kind::Builtin => self.builtin,
            Kind::Number => self.number,
            Kind::Comment => self.comment,
            Kind::Text => self.string,
            Kind::Attribute => self.attribute,
            Kind::Punct => self.punct,
            Kind::Ident | Kind::Space => self.text,
        }
    }
}

/// Layout job of `src` with one section per token, colored with `palette`. Not wrapped: one
/// row per line, so that the line numbers of the gutter match the rows.
pub fn layout_job(src: &str, lang: Language, font: &FontId, palette: &Palette) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    for t in tokenize(src, lang) {
        job.append(&src[t.start..t.end], 0.0, TextFormat::simple(font.clone(), palette.color(t.kind)));
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(src: &str, lang: Language) -> Vec<(Kind, &str)> {
        tokenize(src, lang).into_iter().map(|t| (t.kind, &src[t.start..t.end])).filter(|(k, _)| *k != Kind::Space).collect()
    }

    #[test]
    fn tokens_cover_the_source_in_order() {
        let src = "@fragment fn fs(x: vec2<f32>) -> vec4<f32> { // c\n  return vec4f(0.5e-3, 1u, 2.0); }\n/* block */ ö";
        let tokens = tokenize(src, Language::Wgsl);
        let mut pos = 0;
        for t in &tokens {
            assert_eq!(t.start, pos);
            assert!(t.end > t.start);
            pos = t.end;
        }
        assert_eq!(pos, src.len());
    }

    #[test]
    fn wgsl_classes() {
        let k = kinds("@group(0) fn image(uv: vec2<f32>) -> vec4f { let n = textureSample(a, smp, uv); return n * 1.5; }", Language::Wgsl);
        assert!(k.contains(&(Kind::Attribute, "@group")));
        assert!(k.contains(&(Kind::Keyword, "fn")));
        assert!(k.contains(&(Kind::Ident, "image")));
        assert!(k.contains(&(Kind::Type, "vec2")));
        assert!(k.contains(&(Kind::Type, "vec4f")));
        assert!(k.contains(&(Kind::Keyword, "let")));
        assert!(k.contains(&(Kind::Builtin, "textureSample")));
        assert!(k.contains(&(Kind::Ident, "a")));
        assert!(k.contains(&(Kind::Number, "1.5")));
        assert!(k.contains(&(Kind::Number, "0")));
    }

    #[test]
    fn comments_hide_keywords() {
        assert_eq!(kinds("// fn let\nfn", Language::Wgsl), vec![(Kind::Comment, "// fn let"), (Kind::Keyword, "fn")]);
        assert_eq!(kinds("/* a\nfn */ var", Language::Wgsl), vec![(Kind::Comment, "/* a\nfn */"), (Kind::Keyword, "var")]);
    }

    #[test]
    fn numbers_with_exponent_and_suffix() {
        assert_eq!(kinds("1e-3 0xFFu .5", Language::Wgsl), vec![(Kind::Number, "1e-3"), (Kind::Number, "0xFFu"), (Kind::Number, ".5")]);
        assert_eq!(kinds("x.y", Language::Wgsl), vec![(Kind::Ident, "x"), (Kind::Punct, "."), (Kind::Ident, "y")]);
    }

    #[test]
    fn glsl_uses_its_own_tables() {
        let k = kinds("#version 450\nvec4 image(vec2 uv, float t) { return texture(iChannel0, uv); }", Language::Glsl);
        assert!(k.contains(&(Kind::Attribute, "#version")));
        assert!(k.contains(&(Kind::Type, "vec4")));
        assert!(k.contains(&(Kind::Builtin, "texture")));
        assert!(!kinds("fn", Language::Glsl).contains(&(Kind::Keyword, "fn")));
    }

    #[test]
    fn rhai_classes_and_strings() {
        assert_eq!(
            kinds("let s = \"a // b\\\" c\"; // end", Language::Rhai),
            vec![
                (Kind::Keyword, "let"),
                (Kind::Ident, "s"),
                (Kind::Punct, "="),
                (Kind::Text, "\"a // b\\\" c\""),
                (Kind::Punct, ";"),
                (Kind::Comment, "// end"),
            ]
        );
        assert!(kinds("sin(x)", Language::Rhai).contains(&(Kind::Builtin, "sin")));
    }

    #[test]
    fn layout_job_keeps_the_text() {
        let src = "fn a() {\n  return 1.0;\n}";
        let job = layout_job(src, Language::Wgsl, &FontId::monospace(14.0), &Palette::DARK);
        assert_eq!(job.text, src);
        assert!(job.wrap.max_width.is_infinite());
    }
}
