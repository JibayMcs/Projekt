//! Multi-projector assistant dialog: number of projectors, direction, overlap and the output
//! screen of each one. Confirming returns the batch built by [`projekt_graph::projectors::build`]
//! (a single undo step).

use projekt_graph::projectors::{self, DEFAULT_OVERLAP, MAX_OVERLAP, MAX_PROJECTORS, MIN_PROJECTORS, Orientation, Spec};
use projekt_graph::{Command, Graph, NodeId};
use projekt_i18n::t;

use crate::screens::Screen;

/// State of the dialog.
pub struct ProjectorsDialog {
    /// Texture node the chain is built from (`None`: the dialog is closed).
    source: Option<NodeId>,
    count: usize,
    orientation: Orientation,
    overlap: f32,
    /// Output screen of each projector (0: none chosen, i + 1: the i-th detected screen).
    screens: Vec<i32>,
}

impl Default for ProjectorsDialog {
    fn default() -> Self {
        Self { source: None, count: 2, orientation: Orientation::Horizontal, overlap: DEFAULT_OVERLAP, screens: vec![1, 2] }
    }
}

/// Default screens for `count` projectors: one detected screen each, then none.
fn default_screens(count: usize, available: usize) -> Vec<i32> {
    (0..count).map(|i| if i < available { i as i32 + 1 } else { 0 }).collect()
}

impl ProjectorsDialog {
    /// Opens the dialog for a texture node.
    pub fn open(&mut self, source: NodeId, available_screens: usize) {
        self.source = Some(source);
        self.screens = default_screens(self.count, available_screens);
    }

    pub fn is_open(&self) -> bool {
        self.source.is_some()
    }

    /// Shows the dialog. Returns the command to apply (or the reason it cannot be built) when the user confirms.
    pub fn ui(&mut self, ctx: &egui::Context, graph: &Graph, screens: &[Screen]) -> Option<Result<Command, String>> {
        let source = self.source?;
        let Some(node) = graph.node(source) else {
            self.source = None;
            return None;
        };
        let mut result = None;
        let mut close = false;
        egui::Window::new(t!("projectors.dialog.title")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            ui.label(t!("projectors.dialog.source", name = node.name));
            ui.horizontal(|ui| {
                ui.label(t!("projectors.dialog.count"));
                if ui.add(egui::DragValue::new(&mut self.count).range(MIN_PROJECTORS..=MAX_PROJECTORS)).changed() {
                    let old = self.screens.len();
                    self.screens.resize(self.count, 0);
                    for i in old..self.count {
                        self.screens[i] = if i < screens.len() { i as i32 + 1 } else { 0 };
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label(t!("projectors.dialog.orientation"));
                ui.selectable_value(&mut self.orientation, Orientation::Horizontal, t!("projectors.dialog.horizontal"));
                ui.selectable_value(&mut self.orientation, Orientation::Vertical, t!("projectors.dialog.vertical"));
            });
            ui.horizontal(|ui| {
                ui.label(t!("projectors.dialog.overlap"));
                ui.add(egui::Slider::new(&mut self.overlap, 0.0..=MAX_OVERLAP).fixed_decimals(2));
            });
            ui.separator();
            for i in 0..self.count {
                ui.horizontal(|ui| {
                    ui.label(t!("projectors.screen_name", n = i + 1));
                    let label = |s: i32| match usize::try_from(s - 1).ok().and_then(|k| screens.get(k)) {
                        Some(e) => e.label(),
                        None => t!("window.output.screen"),
                    };
                    egui::ComboBox::from_id_salt(("projector-screen", i)).selected_text(label(self.screens[i])).show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.screens[i], 0, label(0));
                        for k in 0..screens.len() {
                            ui.selectable_value(&mut self.screens[i], k as i32 + 1, label(k as i32 + 1));
                        }
                    });
                });
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(t!("projectors.dialog.create")).clicked() {
                    let spec = Spec { orientation: self.orientation, overlap: self.overlap, screens: self.screens.clone() };
                    result = Some(projectors::build(graph, source, &spec));
                    close = true;
                }
                if ui.button(t!("dialog.cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    close = true;
                }
            });
        });
        if close {
            self.source = None;
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_screens_follow_the_detected_ones() {
        assert_eq!(default_screens(3, 2), vec![1, 2, 0]);
        assert_eq!(default_screens(2, 5), vec![1, 2]);
    }
}
