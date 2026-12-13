//! Parameters panel of the sharing nodes: the `source` of `texture.ndi` / `texture.spout` and
//! the `device` of `output.v4l2loopback` are picked from the lists discovered by background
//! threads (`projekt_engine::share`), and stay plain text in the parameters. A value that no
//! source has now stays selected, marked "(indisponible)": the node reconnects when it comes back.

use projekt_engine::share::{ndi, spout, v4l2};
use projekt_graph::{NodeId, ParamValue};

/// Kinds whose evaluation never shows on screen but must run every frame (they send images out,
/// or record them: `output.file`), or messages (`channels.midi_out`, `ableton.control`, `output.dmx`,
/// `output.websocket`), or watch their triggers (`channels.cue`).
pub const SENDING_KINDS: [&str; 9] = [
    "output.ndi",
    "output.spout",
    "output.v4l2loopback",
    "output.file",
    "channels.midi_out",
    "ableton.control",
    "output.dmx",
    "output.websocket",
    "channels.cue",
];

/// True for the parameters shown as a list rather than a text field.
pub fn has_list(kind: &str, param: &str) -> bool {
    matches!((kind, param), ("texture.ndi" | "texture.spout", "source") | ("output.v4l2loopback", "device"))
}

/// Entries of the list: `(value written in the parameter, label)`.
fn entries(kind: &str) -> Vec<(String, String)> {
    match kind {
        "texture.ndi" => ndi::sources().into_iter().map(|s| (s.clone(), s)).collect(),
        "texture.spout" => spout::senders().into_iter().map(|s| (s.clone(), s)).collect(),
        _ => v4l2::devices().into_iter().map(|d| (d.path.clone(), format!("{} ({})", d.name, d.path))).collect(),
    }
}

/// Label of the current value: first source, the matching entry, or `(indisponible)`.
pub fn label(current: &str, entries: &[(String, String)]) -> String {
    if current.trim().is_empty() {
        projekt_i18n::t!("panel.params.share.first_source")
    } else if let Some((_, l)) = entries.iter().find(|(v, l)| v == current || l == current) {
        l.clone()
    } else {
        projekt_i18n::t!("panel.params.share.unavailable", name = current)
    }
}

/// List widget of the parameter. Returns the value chosen on this frame, if any.
/// The label is drawn by the caller; `width` is the control width of the line.
pub fn list_widget(ui: &mut egui::Ui, node: NodeId, kind: &str, current: &ParamValue, enabled: bool, width: f32) -> Option<ParamValue> {
    let current = text(current);
    let entries = entries(kind);
    let mut chosen: Option<String> = None;
    ui.add_enabled_ui(enabled, |ui| {
        egui::ComboBox::from_id_salt(("share_source", node.0)).selected_text(label(&current, &entries)).width(width).show_ui(ui, |ui| {
            if ui.selectable_label(current.is_empty(), projekt_i18n::t!("panel.params.share.first_source")).clicked() {
                chosen = Some(String::new());
            }
            for (value, text) in &entries {
                if ui.selectable_label(*value == current, text).clicked() {
                    chosen = Some(value.clone());
                }
            }
            if entries.is_empty() {
                ui.add_enabled(false, egui::Label::new(projekt_i18n::t!("panel.params.share.no_source")));
            }
        });
    });
    chosen.filter(|c| *c != current).map(ParamValue::Text)
}

/// Text value of a parameter (empty when it is not text).
fn text(value: &ParamValue) -> String {
    match value {
        ParamValue::Text(t) => t.clone(),
        _ => String::new(),
    }
}

/// Field under the list, on its own line: any other name can be typed (a source of another
/// network, a device path). Returns the value typed once the field loses focus.
pub fn field_widget(ui: &mut egui::Ui, current: &ParamValue, enabled: bool, width: f32) -> Option<ParamValue> {
    let current = text(current);
    let mut typed = current.clone();
    let field = ui.add_enabled(enabled, egui::TextEdit::singleline(&mut typed).margin(crate::theme::FIELD_MARGIN).desired_width(width));
    (field.lost_focus() && typed != current).then_some(ParamValue::Text(typed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sending_kinds_exist_and_include_both_ableton_paths() {
        let registry = projekt_graph::registry();
        for kind in SENDING_KINDS {
            assert!(registry.get(kind).is_some(), "{kind}");
        }
        for kind in ["channels.midi_out", "ableton.control"] {
            assert!(SENDING_KINDS.contains(&kind), "{kind}");
        }
    }

    #[test]
    fn labels_of_the_source_list() {
        let list = vec![("MACHINE (Resolume)".to_string(), "MACHINE (Resolume)".to_string())];
        assert_eq!(label("MACHINE (Resolume)", &list), "MACHINE (Resolume)");
        assert!(label("Absente", &list).contains("(indisponible)"));
        assert!(!label("", &list).is_empty());
        assert!(has_list("texture.ndi", "source") && has_list("output.v4l2loopback", "device"));
        assert!(!has_list("texture.camera", "source"));
    }
}
