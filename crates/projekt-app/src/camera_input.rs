//! Parameters panel of `texture.camera`: the device and the format are picked from the lists
//! offered by the system (as for the sound devices), and stay plain text in the parameters. The
//! lists come from `projekt_video::camera::device_list`, refreshed by a background thread: the
//! panel never waits for a device.

use projekt_graph::{NodeId, ParamDef, ParamValue};
use projekt_video::camera::{DeviceInfo, device_list, find_device};

/// True for the parameters shown as a list rather than a text field.
pub fn has_list(kind: &str, param: &str) -> bool {
    kind == "texture.camera" && matches!(param, "device" | "format")
}

fn text(v: &ParamValue) -> String {
    match v {
        ParamValue::Text(t) => t.clone(),
        _ => String::new(),
    }
}

/// Label of the `device` value: empty for the first device, `(indisponible)` for a name that no
/// device has now (it stays selected: the node reconnects when the device comes back).
pub fn device_label(current: &str, devices: &[DeviceInfo]) -> String {
    if current.trim().is_empty() {
        projekt_i18n::t!("panel.params.camera.first_device")
    } else if devices.iter().any(|d| d.name == current) {
        current.to_string()
    } else {
        projekt_i18n::t!("panel.params.camera.unavailable", name = current)
    }
}

/// Format entries of a device: `(value written in the parameter, label)`, automatic first.
pub fn format_entries(device: Option<&DeviceInfo>) -> Vec<(String, String)> {
    let mut entries = vec![(String::new(), projekt_i18n::t!("panel.params.camera.format_auto"))];
    if let Some(d) = device {
        for m in d.modes() {
            entries.push((m.text(), m.text()));
        }
    }
    entries
}

/// List of the `device` or `format` parameter of a camera node (`node_device`: value of its
/// `device` parameter). Returns the value chosen on this frame, if any.
/// The label is drawn by the caller; `width` is the control width of the line.
pub fn list_widget(ui: &mut egui::Ui, node: NodeId, p: &ParamDef, current: &ParamValue, node_device: &str, enabled: bool, width: f32) -> Option<ParamValue> {
    let devices = device_list();
    let current = text(current);
    let mut chosen: Option<String> = None;
    ui.add_enabled_ui(enabled, |ui| {
        if p.id == "device" {
            egui::ComboBox::from_id_salt(("camera_device", node.0)).selected_text(device_label(&current, &devices)).width(width).show_ui(ui, |ui| {
                if ui.selectable_label(current.is_empty(), projekt_i18n::t!("panel.params.camera.first_device")).clicked() {
                    chosen = Some(String::new());
                }
                for d in devices.iter() {
                    if ui.selectable_label(d.name == current, &d.name).on_hover_text(&d.id).clicked() {
                        chosen = Some(d.name.clone());
                    }
                }
                if devices.is_empty() {
                    ui.add_enabled(false, egui::Label::new(projekt_i18n::t!("panel.params.camera.no_device")));
                }
                if !current.is_empty() && !devices.iter().any(|d| d.name == current) {
                    ui.separator();
                    ui.add_enabled(false, egui::Button::selectable(true, device_label(&current, &devices)));
                }
            });
        } else {
            let entries = format_entries(find_device(&devices, node_device));
            let selected = entries.iter().find(|(v, _)| *v == current).map_or_else(|| current.clone(), |(_, l)| l.clone());
            egui::ComboBox::from_id_salt(("camera_format", node.0)).selected_text(selected).width(width).show_ui(ui, |ui| {
                for (value, label) in &entries {
                    if ui.selectable_label(*value == current, label).clicked() {
                        chosen = Some(value.clone());
                    }
                }
            });
        }
    });
    chosen.filter(|c| *c != current).map(ParamValue::Text)
}

/// Field under the `format` list, on its own line: any other request can be typed (nearest size
/// and rate, see `FormatRequest`). Only for the parameters with [`has_field`].
pub fn field_widget(ui: &mut egui::Ui, current: &ParamValue, enabled: bool, width: f32) -> Option<ParamValue> {
    let current = text(current);
    let mut typed = current.clone();
    let edit = egui::TextEdit::singleline(&mut typed).margin(crate::theme::FIELD_MARGIN).desired_width(width).hint_text(projekt_i18n::t!("panel.params.camera.format_hint"));
    let field = ui.add_enabled(enabled, edit);
    (field.lost_focus() && typed != current).then_some(ParamValue::Text(typed))
}

/// Whether the parameter has a typing field under its list.
pub fn has_field(p: &ParamDef) -> bool {
    p.id != "device"
}

#[cfg(test)]
mod tests {
    use super::*;
    use projekt_video::camera::{FormatOption, PixelFormat};

    #[test]
    fn labels_and_format_entries() {
        let d = DeviceInfo {
            name: "Cam Link 4K".into(),
            id: "/dev/video2".into(),
            formats: vec![FormatOption { format: PixelFormat::Nv12, width: 1920, height: 1080, rates: vec![60.0, 30.0] }],
        };
        let list = vec![d.clone()];
        assert_eq!(device_label("Cam Link 4K", &list), "Cam Link 4K");
        assert!(device_label("Absente", &list).contains("(indisponible)"));
        assert!(!device_label("", &list).is_empty());
        let entries = format_entries(Some(&d));
        let values: Vec<&str> = entries.iter().map(|(v, _)| v.as_str()).collect();
        assert_eq!(values, ["", "1920x1080@60 NV12", "1920x1080@30 NV12"]);
        assert_eq!(format_entries(None).len(), 1);
    }
}
