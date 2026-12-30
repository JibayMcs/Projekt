//! Translation table of Projekt.
//!
//! Every text the user reads lives in a catalog (`locales/<language>/*.toml`) and is looked
//! up by a stable English key (`menu.help.check_updates`, `node.texture.blur.label`...).
//! The code never holds a user-facing sentence: it calls [`t!`].
//!
//! ```ignore
//! let title = projekt_i18n::t!("menu.help.check_updates");
//! let line = projekt_i18n::t!("toast.saved", name = file_name, count = 3);
//! ```
//!
//! Catalog format: a flat subset of TOML, one `key = "value"` per line (see `parse`). A
//! value may contain `{name}` placeholders, replaced by the named arguments of [`t!`]; `{{`
//! and `}}` stand for literal braces.
//!
//! A key that is not translated yet falls back to the default language (French). A key that
//! is missing everywhere is never fatal: the lookup returns the key itself
//! and records it (see [`missing`]), so that the tests can assert that no key is missing.
//!
//! The language of a launch is chosen by [`resolve`]: command line, `PROJEKT_LANG`, saved
//! [`Preference`], then the language of the system.
//!
//! See `docs/dev/i18n.md` for the conventions (key names, files, tests).

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Display;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

mod locale;
mod parse;

pub use locale::{LANGUAGE_VARIABLE, Preference, detect_from, find_language, language_of_locale, resolve, system_language, system_locale};
pub use parse::{ParseError, parse};

/// A language of the interface: its code, its name and its catalog files `(name, content)`.
pub struct Language {
    pub code: &'static str,
    /// Name of the language, written in that language (shown as is in the language menu).
    pub native_name: &'static str,
    pub files: &'static [(&'static str, &'static str)],
}

/// Available languages. The first one is the default and the fallback of the others.
pub static LANGUAGES: &[Language] = &[
    Language {
        code: "fr",
        native_name: "Français",
        files: &[
            ("graph", include_str!("../locales/fr/graph.toml")),
            ("engine", include_str!("../locales/fr/engine.toml")),
            ("media", include_str!("../locales/fr/media.toml")),
            ("app", include_str!("../locales/fr/app.toml")),
            ("ui", include_str!("../locales/fr/ui.toml")),
            ("plugin", include_str!("../locales/fr/plugin.toml")),
            ("nodes_image", include_str!("../locales/fr/nodes_image.toml")),
            ("nodes_generators", include_str!("../locales/fr/nodes_generators.toml")),
            ("nodes_time", include_str!("../locales/fr/nodes_time.toml")),
            ("nodes_projection", include_str!("../locales/fr/nodes_projection.toml")),
            ("nodes_projector", include_str!("../locales/fr/nodes_projector.toml")),
            ("phone_link", include_str!("../locales/fr/phone_link.toml")),
            ("projector_align", include_str!("../locales/fr/projector_align.toml")),
            ("nodes_surfaces", include_str!("../locales/fr/nodes_surfaces.toml")),
            ("nodes_3d_projection", include_str!("../locales/fr/nodes_3d_projection.toml")),
            ("nodes_channels", include_str!("../locales/fr/nodes_channels.toml")),
            ("nodes_io", include_str!("../locales/fr/nodes_io.toml")),
            ("nodes_geometry", include_str!("../locales/fr/nodes_geometry.toml")),
            ("nodes_p2_geometry", include_str!("../locales/fr/nodes_p2_geometry.toml")),
            ("nodes_p2_image", include_str!("../locales/fr/nodes_p2_image.toml")),
            ("nodes_p2_materials", include_str!("../locales/fr/nodes_p2_materials.toml")),
            ("nodes_p2_channels_signal", include_str!("../locales/fr/nodes_p2_channels_signal.toml")),
            ("nodes_p2_channels_routing", include_str!("../locales/fr/nodes_p2_channels_routing.toml")),
            ("nodes_channels_td_routing", include_str!("../locales/fr/nodes_channels_td_routing.toml")),
            ("nodes_optical_flow", include_str!("../locales/fr/nodes_optical_flow.toml")),
            ("nodes_depth_estimate", include_str!("../locales/fr/nodes_depth_estimate.toml")),
            ("nodes_fluid", include_str!("../locales/fr/nodes_fluid.toml")),
            ("nodes_particles3d", include_str!("../locales/fr/nodes_particles3d.toml")),
            ("nodes_reaction_diffusion", include_str!("../locales/fr/nodes_reaction_diffusion.toml")),
            ("nodes_compute", include_str!("../locales/fr/nodes_compute.toml")),
            ("nodes_table", include_str!("../locales/fr/nodes_table.toml")),
            ("nodes_td_final_image", include_str!("../locales/fr/nodes_td_final_image.toml")),
            ("nodes_camera", include_str!("../locales/fr/nodes_camera.toml")),
            ("calibration", include_str!("../locales/fr/calibration.toml")),
            ("calibration_warp", include_str!("../locales/fr/calibration_warp.toml")),
            ("calibration_surfaces", include_str!("../locales/fr/calibration_surfaces.toml")),
            ("nodes_screen_capture", include_str!("../locales/fr/nodes_screen_capture.toml")),
            ("nodes_depth", include_str!("../locales/fr/nodes_depth.toml")),
            ("nodes_psd", include_str!("../locales/fr/nodes_psd.toml")),
            ("nodes_share", include_str!("../locales/fr/nodes_share.toml")),
            ("nodes_export", include_str!("../locales/fr/nodes_export.toml")),
            ("nodes_points_core", include_str!("../locales/fr/nodes_points_core.toml")),
            ("nodes_points_import", include_str!("../locales/fr/nodes_points_import.toml")),
            ("nodes_points_obj", include_str!("../locales/fr/nodes_points_obj.toml")),
            ("nodes_splats", include_str!("../locales/fr/nodes_splats.toml")),
            ("nodes_points_filter", include_str!("../locales/fr/nodes_points_filter.toml")),
            ("nodes_points_motion", include_str!("../locales/fr/nodes_points_motion.toml")),
            ("nodes_points_color", include_str!("../locales/fr/nodes_points_color.toml")),
            ("nodes_points_sample", include_str!("../locales/fr/nodes_points_sample.toml")),
            ("nodes_hands_core", include_str!("../locales/fr/nodes_hands_core.toml")),
            ("nodes_hands_leap", include_str!("../locales/fr/nodes_hands_leap.toml")),
            ("nodes_hands_camera", include_str!("../locales/fr/nodes_hands_camera.toml")),
            ("nodes_midi_out", include_str!("../locales/fr/nodes_midi_out.toml")),
            ("nodes_ableton_control", include_str!("../locales/fr/nodes_ableton_control.toml")),
            ("nodes_dmx", include_str!("../locales/fr/nodes_dmx.toml")),
            ("nodes_network", include_str!("../locales/fr/nodes_network.toml")),
            ("nodes_channels_td_time", include_str!("../locales/fr/nodes_channels_td_time.toml")),
            ("nodes_cues", include_str!("../locales/fr/nodes_cues.toml")),
            ("nodes_image_td", include_str!("../locales/fr/nodes_image_td.toml")),
            ("nodes_replicator", include_str!("../locales/fr/nodes_replicator.toml")),
            ("nodes_3d_shadows", include_str!("../locales/fr/nodes_3d_shadows.toml")),
            ("nodes_3d_environment", include_str!("../locales/fr/nodes_3d_environment.toml")),
            ("nodes_script", include_str!("../locales/fr/nodes_script.toml")),
            ("nodes_expressions", include_str!("../locales/fr/nodes_expressions.toml")),
        ],
    },
    Language {
        code: "en",
        native_name: "English",
        files: &[
            ("graph", include_str!("../locales/en/graph.toml")),
            ("engine", include_str!("../locales/en/engine.toml")),
            ("media", include_str!("../locales/en/media.toml")),
            ("app", include_str!("../locales/en/app.toml")),
            ("ui", include_str!("../locales/en/ui.toml")),
            ("plugin", include_str!("../locales/en/plugin.toml")),
            ("nodes_image", include_str!("../locales/en/nodes_image.toml")),
            ("nodes_generators", include_str!("../locales/en/nodes_generators.toml")),
            ("nodes_time", include_str!("../locales/en/nodes_time.toml")),
            ("nodes_projection", include_str!("../locales/en/nodes_projection.toml")),
            ("nodes_projector", include_str!("../locales/en/nodes_projector.toml")),
            ("phone_link", include_str!("../locales/en/phone_link.toml")),
            ("projector_align", include_str!("../locales/en/projector_align.toml")),
            ("nodes_surfaces", include_str!("../locales/en/nodes_surfaces.toml")),
            ("nodes_3d_projection", include_str!("../locales/en/nodes_3d_projection.toml")),
            ("nodes_channels", include_str!("../locales/en/nodes_channels.toml")),
            ("nodes_io", include_str!("../locales/en/nodes_io.toml")),
            ("nodes_geometry", include_str!("../locales/en/nodes_geometry.toml")),
            ("nodes_p2_geometry", include_str!("../locales/en/nodes_p2_geometry.toml")),
            ("nodes_p2_image", include_str!("../locales/en/nodes_p2_image.toml")),
            ("nodes_p2_materials", include_str!("../locales/en/nodes_p2_materials.toml")),
            ("nodes_p2_channels_signal", include_str!("../locales/en/nodes_p2_channels_signal.toml")),
            ("nodes_p2_channels_routing", include_str!("../locales/en/nodes_p2_channels_routing.toml")),
            ("nodes_channels_td_routing", include_str!("../locales/en/nodes_channels_td_routing.toml")),
            ("nodes_optical_flow", include_str!("../locales/en/nodes_optical_flow.toml")),
            ("nodes_depth_estimate", include_str!("../locales/en/nodes_depth_estimate.toml")),
            ("nodes_fluid", include_str!("../locales/en/nodes_fluid.toml")),
            ("nodes_particles3d", include_str!("../locales/en/nodes_particles3d.toml")),
            ("nodes_reaction_diffusion", include_str!("../locales/en/nodes_reaction_diffusion.toml")),
            ("nodes_compute", include_str!("../locales/en/nodes_compute.toml")),
            ("nodes_table", include_str!("../locales/en/nodes_table.toml")),
            ("nodes_td_final_image", include_str!("../locales/en/nodes_td_final_image.toml")),
            ("nodes_camera", include_str!("../locales/en/nodes_camera.toml")),
            ("calibration", include_str!("../locales/en/calibration.toml")),
            ("calibration_warp", include_str!("../locales/en/calibration_warp.toml")),
            ("calibration_surfaces", include_str!("../locales/en/calibration_surfaces.toml")),
            ("nodes_screen_capture", include_str!("../locales/en/nodes_screen_capture.toml")),
            ("nodes_depth", include_str!("../locales/en/nodes_depth.toml")),
            ("nodes_psd", include_str!("../locales/en/nodes_psd.toml")),
            ("nodes_share", include_str!("../locales/en/nodes_share.toml")),
            ("nodes_export", include_str!("../locales/en/nodes_export.toml")),
            ("nodes_points_core", include_str!("../locales/en/nodes_points_core.toml")),
            ("nodes_points_import", include_str!("../locales/en/nodes_points_import.toml")),
            ("nodes_points_obj", include_str!("../locales/en/nodes_points_obj.toml")),
            ("nodes_splats", include_str!("../locales/en/nodes_splats.toml")),
            ("nodes_points_filter", include_str!("../locales/en/nodes_points_filter.toml")),
            ("nodes_points_motion", include_str!("../locales/en/nodes_points_motion.toml")),
            ("nodes_points_color", include_str!("../locales/en/nodes_points_color.toml")),
            ("nodes_points_sample", include_str!("../locales/en/nodes_points_sample.toml")),
            ("nodes_hands_core", include_str!("../locales/en/nodes_hands_core.toml")),
            ("nodes_hands_leap", include_str!("../locales/en/nodes_hands_leap.toml")),
            ("nodes_hands_camera", include_str!("../locales/en/nodes_hands_camera.toml")),
            ("nodes_midi_out", include_str!("../locales/en/nodes_midi_out.toml")),
            ("nodes_ableton_control", include_str!("../locales/en/nodes_ableton_control.toml")),
            ("nodes_dmx", include_str!("../locales/en/nodes_dmx.toml")),
            ("nodes_network", include_str!("../locales/en/nodes_network.toml")),
            ("nodes_channels_td_time", include_str!("../locales/en/nodes_channels_td_time.toml")),
            ("nodes_cues", include_str!("../locales/en/nodes_cues.toml")),
            ("nodes_image_td", include_str!("../locales/en/nodes_image_td.toml")),
            ("nodes_replicator", include_str!("../locales/en/nodes_replicator.toml")),
            ("nodes_3d_shadows", include_str!("../locales/en/nodes_3d_shadows.toml")),
            ("nodes_3d_environment", include_str!("../locales/en/nodes_3d_environment.toml")),
            ("nodes_script", include_str!("../locales/en/nodes_script.toml")),
            ("nodes_expressions", include_str!("../locales/en/nodes_expressions.toml")),
        ],
    },
];

/// Index in [`LANGUAGES`] of the current language.
static CURRENT: AtomicUsize = AtomicUsize::new(0);

/// Selects the language by its code (`"fr"`, `"en"`). Returns false if it does not exist.
pub fn set_language(code: &str) -> bool {
    match LANGUAGES.iter().position(|l| l.code == code) {
        Some(i) => {
            CURRENT.store(i, Ordering::Relaxed);
            true
        }
        None => false,
    }
}

/// Code of the current language.
pub fn language() -> &'static str {
    LANGUAGES[CURRENT.load(Ordering::Relaxed)].code
}

/// Parsed catalog of every language, merged over all the files of the language.
/// Panics with the file and the line if a catalog is malformed or repeats a key (caught by
/// the tests, never at the user's).
pub fn catalog_of(index: usize) -> &'static BTreeMap<String, String> {
    static CATALOGS: OnceLock<Vec<BTreeMap<String, String>>> = OnceLock::new();
    &CATALOGS.get_or_init(|| {
        LANGUAGES
            .iter()
            .map(|lang| {
                let mut all = BTreeMap::new();
                for (name, content) in lang.files {
                    match parse(content) {
                        Ok(entries) => {
                            for (key, value) in entries {
                                if all.insert(key.clone(), value).is_some() {
                                    panic!("i18n: key `{key}` defined twice (file {}/{name}.toml)", lang.code);
                                }
                            }
                        }
                        Err(e) => panic!("i18n: {}/{name}.toml: {e}", lang.code),
                    }
                }
                all
            })
            .collect()
    })[index]
}

/// Catalog of the current language.
pub fn catalog() -> &'static BTreeMap<String, String> {
    catalog_of(CURRENT.load(Ordering::Relaxed))
}

fn missing_set() -> &'static Mutex<BTreeSet<String>> {
    static MISSING: OnceLock<Mutex<BTreeSet<String>>> = OnceLock::new();
    MISSING.get_or_init(Default::default)
}

/// Keys looked up and not found since the start (empty when the catalog is complete).
pub fn missing() -> Vec<String> {
    missing_set().lock().map(|s| s.iter().cloned().collect()).unwrap_or_default()
}

/// True if the key exists in the current language or in the default one.
pub fn has(key: &str) -> bool {
    catalog().contains_key(key) || catalog_of(0).contains_key(key)
}

/// Raw text of a key (no placeholder substitution). A missing key is recorded and returned as is.
pub fn raw(key: &str) -> Cow<'static, str> {
    let found = catalog().get(key).or_else(|| catalog_of(0).get(key));
    match found {
        Some(text) => Cow::Borrowed(text.as_str()),
        None => {
            if let Ok(mut s) = missing_set().lock() {
                s.insert(key.to_string());
            }
            Cow::Owned(key.to_string())
        }
    }
}

/// Translated text of a key, with the named arguments substituted into `{name}` placeholders.
pub fn translate(key: &str, args: &[(&str, String)]) -> String {
    substitute(&raw(key), args)
}

/// Replaces `{name}` by the value of the argument of the same name (an unknown placeholder
/// is kept as written), `{{` and `}}` by a brace.
pub fn substitute(text: &str, args: &[(&str, String)]) -> String {
    if !text.contains(['{', '}']) {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len() + 16);
    let mut rest = text;
    while let Some(i) = rest.find(['{', '}']) {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        if tail.starts_with("{{") || tail.starts_with("}}") {
            out.push_str(&tail[..1]);
            rest = &tail[2..];
        } else if tail.starts_with('{') {
            match tail.find('}') {
                Some(end) => {
                    let name = &tail[1..end];
                    match args.iter().find(|(n, _)| *n == name) {
                        Some((_, v)) => out.push_str(v),
                        None => out.push_str(&tail[..=end]),
                    }
                    rest = &tail[end + 1..];
                }
                None => {
                    out.push_str(tail);
                    rest = "";
                }
            }
        } else {
            out.push('}');
            rest = &tail[1..];
        }
    }
    out.push_str(rest);
    out
}

/// Names of the `{placeholders}` of a text, in order.
pub fn placeholders(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find(['{', '}']) {
        let tail = &rest[i..];
        if tail.starts_with("{{") || tail.starts_with("}}") {
            rest = &tail[2..];
        } else if tail.starts_with('{') {
            match tail.find('}') {
                Some(end) => {
                    found.push(tail[1..end].to_string());
                    rest = &tail[end + 1..];
                }
                None => break,
            }
        } else {
            rest = &tail[1..];
        }
    }
    found
}

/// Text of a key, converting the arguments with `Display`. Used by [`t!`].
#[doc(hidden)]
pub fn __args<'a>(pairs: &[(&'a str, &dyn Display)]) -> Vec<(&'a str, String)> {
    pairs.iter().map(|(n, v)| (*n, v.to_string())).collect()
}

/// Translated text of a key: `t!("menu.file.open")`, or with named arguments substituted
/// into the `{name}` placeholders of the text: `t!("toast.opened", name = file_name)`.
/// The key must be a string literal (the tests look for the keys in the sources); for a key
/// computed at run time, call [`translate`].
#[macro_export]
macro_rules! t {
    ($key:literal $(,)?) => {
        $crate::translate($key, &[])
    };
    ($key:literal, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::translate($key, &$crate::__args(&[$((stringify!($name), &($value) as &dyn ::std::fmt::Display)),+]))
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn substitution() {
        let args = [("name", "a".to_string()), ("n", "3".to_string())];
        assert_eq!(substitute("x {name} y {n} {{z}} {?}", &args), "x a y 3 {z} {?}");
        assert_eq!(placeholders("x {name} {{z}} {n}"), vec!["name", "n"]);
    }

    #[test]
    fn a_missing_key_is_returned_and_recorded() {
        assert_eq!(crate::t!("test.missing.key"), "test.missing.key");
        assert!(missing().contains(&"test.missing.key".to_string()));
    }
}
