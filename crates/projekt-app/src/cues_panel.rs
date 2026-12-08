//! "Presets et cues" window: capture, rename, recall, reorder the presets, edit the cue list and
//! play it (GO, previous), and the per-frame link between the cue player and the engine.
//!
//! Every change of the presets or the cues is a graph command (undoable); a recall writes the
//! target values in one undoable step and fades through engine overrides (see
//! `projekt_engine::cues`).

use std::time::Instant;

use egui::{Color32, RichText};
use projekt_engine::Engine;
use projekt_engine::cues::{CueAction, CuePlayer};
use projekt_graph::{Command, Cue, FadeCurve, History, NodeId, Preset, PresetId};
use projekt_i18n::t;

use crate::sync::apply;

/// Cue player and state of the window.
pub struct CuePanel {
    pub player: CuePlayer,
    /// Origin of the clock of the fades.
    origin: Instant,
    /// Window shown (View menu).
    pub open: bool,
    /// Name of the next captured preset (empty: an automatic name).
    new_name: String,
    /// Fade and curve of the recalls and of the new cues.
    fade: f32,
    curve: FadeCurve,
    /// Preset being renamed and the name typed.
    renaming: Option<(PresetId, String)>,
}

impl Default for CuePanel {
    fn default() -> Self {
        Self {
            player: CuePlayer::default(),
            origin: Instant::now(),
            open: false,
            new_name: String::new(),
            fade: 2.0,
            curve: FadeCurve::Smooth,
            renaming: None,
        }
    }
}

/// Label of a fade curve.
fn curve_label(c: FadeCurve) -> String {
    match c {
        FadeCurve::Linear => t!("cues.panel.curve.linear"),
        FadeCurve::Smooth => t!("cues.panel.curve.smooth"),
        FadeCurve::EaseIn => t!("cues.panel.curve.ease_in"),
        FadeCurve::EaseOut => t!("cues.panel.curve.ease_out"),
    }
}

/// Drop-down list of the fade curves; true if the curve changed.
fn curve_choice(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug, curve: &mut FadeCurve) -> bool {
    let before = *curve;
    egui::ComboBox::from_id_salt(id).selected_text(curve_label(*curve)).width(110.0).show_ui(ui, |ui| {
        for c in FadeCurve::ALL {
            ui.selectable_value(curve, c, curve_label(c));
        }
    });
    *curve != before
}

/// What the window asks, applied once it is drawn.
enum Ask {
    Command(Command, Option<String>),
    Play(CueAction),
    Capture,
}

impl CuePanel {
    /// Seconds of the clock of the fades.
    fn now(&self) -> f64 {
        self.origin.elapsed().as_secs_f64()
    }

    /// Forgets the current cue and stops the fade: another document is open.
    pub fn reset(&mut self) {
        self.player.reset();
        self.renaming = None;
    }

    /// Plays an action at once (interface, MCP): one undoable step.
    pub fn trigger(&mut self, history: &mut History, action: CueAction) -> Result<bool, String> {
        let now = self.now();
        self.player.trigger(history, action, now)
    }

    /// Once per evaluated frame, before the evaluation: plays the cues asked by the
    /// `channels.cue` nodes on the last frame, advances the fade and gives its values and the
    /// state of the list to the engine.
    pub fn frame(&mut self, history: &mut History, engine: &mut Engine) -> Vec<String> {
        let mut errors = Vec::new();
        for a in engine.take_cue_requests() {
            if let Err(e) = self.trigger(history, a) {
                errors.push(e);
            }
        }
        let now = self.now();
        let overrides = self.player.tick(history.graph(), now);
        engine.set_param_overrides(overrides);
        engine.set_cue_status(self.player.status(history.graph()));
        errors
    }

    /// True while a fade runs: the interface must keep drawing frames.
    pub fn fading(&self) -> bool {
        self.player.fading()
    }

    /// Draws the window. `selection`: the selected nodes; `level`: the component open in the
    /// editor (captured when nothing is selected). Returns the errors to report.
    pub fn window(&mut self, ctx: &egui::Context, history: &mut History, selection: &[NodeId], level: Option<NodeId>) -> Vec<String> {
        if !self.open {
            return Vec::new();
        }
        let mut open = true;
        let mut asks: Vec<Ask> = Vec::new();
        egui::Window::new(t!("cues.panel.title")).open(&mut open).default_width(460.0).resizable(true).show(ctx, |ui| {
            self.transport(ui, history, &mut asks);
            ui.separator();
            self.presets(ui, history, selection, level, &mut asks);
            ui.separator();
            self.cues(ui, history, &mut asks);
        });
        self.open = open;
        let mut errors = Vec::new();
        for a in asks {
            let r = match a {
                Ask::Command(c, gesture) => apply(history, c, gesture.as_deref()).map(|_| ()),
                Ask::Play(action) => self.trigger(history, action).map(|_| ()),
                Ask::Capture => self.capture(history, selection, level),
            };
            if let Err(e) = r {
                errors.push(e);
            }
        }
        errors
    }

    /// Captures the selection (or, without one, the open component) as a new preset.
    fn capture(&mut self, history: &mut History, selection: &[NodeId], level: Option<NodeId>) -> Result<(), String> {
        let nodes: Vec<NodeId> = if selection.is_empty() { level.into_iter().collect() } else { selection.to_vec() };
        if nodes.is_empty() {
            return Err(t!("cues.panel.nothing_to_capture"));
        }
        let name = match self.new_name.trim() {
            "" => t!("cues.panel.default_name", n = history.graph().show().next_preset_id().0),
            n => n.to_string(),
        };
        apply(history, Command::CapturePreset { name, nodes }, None)?;
        self.new_name.clear();
        Ok(())
    }

    /// GO, previous, current cue and progress of the fade.
    fn transport(&mut self, ui: &mut egui::Ui, history: &History, asks: &mut Vec<Ask>) {
        let status = self.player.status(history.graph());
        ui.horizontal(|ui| {
            if ui.button(t!("cues.panel.previous")).on_hover_text(t!("cues.panel.previous_tooltip")).clicked() {
                asks.push(Ask::Play(CueAction::Previous));
            }
            let go = egui::Button::new(RichText::new(t!("cues.panel.go")).strong().color(Color32::BLACK)).fill(Color32::from_rgb(90, 200, 110));
            if ui.add(go).on_hover_text(t!("cues.panel.go_tooltip")).clicked() {
                asks.push(Ask::Play(CueAction::Next));
            }
            let current = match status.current {
                Some(i) => t!("cues.panel.current", n = i + 1, count = status.count),
                None => t!("cues.panel.current_none", count = status.count),
            };
            ui.label(current);
        });
        if status.fading {
            ui.add(egui::ProgressBar::new(status.progress).show_percentage());
        }
        ui.horizontal(|ui| {
            ui.label(t!("cues.panel.fade"));
            ui.add(egui::DragValue::new(&mut self.fade).range(0.0..=Cue::FADE_MAX).speed(0.05).suffix(" s"));
            curve_choice(ui, "cues_default_curve", &mut self.curve);
        })
        .response
        .on_hover_text(t!("cues.panel.fade_tooltip"));
    }

    fn presets(&mut self, ui: &mut egui::Ui, history: &History, selection: &[NodeId], level: Option<NodeId>, asks: &mut Vec<Ask>) {
        let show = history.graph().show();
        ui.heading(t!("cues.panel.presets"));
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.new_name).hint_text(t!("cues.panel.name_hint")).desired_width(160.0));
            let can = !selection.is_empty() || level.is_some();
            let tip = if selection.is_empty() { t!("cues.panel.capture_component_tooltip") } else { t!("cues.panel.capture_tooltip", n = selection.len()) };
            if ui.add_enabled(can, egui::Button::new(t!("cues.panel.capture"))).on_hover_text(tip).on_disabled_hover_text(t!("cues.panel.nothing_to_capture")).clicked() {
                asks.push(Ask::Capture);
            }
        });
        if show.presets().is_empty() {
            ui.weak(t!("cues.panel.no_preset"));
            return;
        }
        let count = show.presets().len();
        egui::ScrollArea::vertical().id_salt("cues_presets_scroll").max_height(220.0).show(ui, |ui| {
            for (i, p) in show.presets().iter().enumerate() {
                ui.horizontal(|ui| self.preset_row(ui, history, p, i, count, asks));
            }
        });
    }

    fn preset_row(&mut self, ui: &mut egui::Ui, history: &History, p: &Preset, i: usize, count: usize, asks: &mut Vec<Ask>) {
        match &mut self.renaming {
            Some((id, text)) if *id == p.id => {
                let r = ui.add(egui::TextEdit::singleline(text).desired_width(140.0));
                if r.lost_focus() {
                    let name = text.trim().to_string();
                    if !name.is_empty() && name != p.name {
                        let mut renamed = p.clone();
                        renamed.name = name;
                        asks.push(Ask::Command(Command::UpdatePreset { preset: renamed }, None));
                    }
                    self.renaming = None;
                } else {
                    r.request_focus();
                }
            }
            _ => {
                let r = ui.add(egui::Label::new(RichText::new(&p.name).strong()).sense(egui::Sense::click()));
                if r.on_hover_text(t!("cues.panel.rename_tooltip", values = p.value_count(), nodes = p.values.len())).double_clicked() {
                    self.renaming = Some((p.id, p.name.clone()));
                }
            }
        }
        if ui.button(t!("cues.panel.recall")).on_hover_text(t!("cues.panel.recall_tooltip")).clicked() {
            asks.push(Ask::Play(CueAction::Recall { preset: p.id, fade: self.fade, curve: self.curve }));
        }
        if ui.small_button(t!("cues.panel.update")).on_hover_text(t!("cues.panel.update_tooltip")).clicked() {
            let nodes: Vec<NodeId> = p.component.map_or_else(|| p.values.keys().copied().collect(), |c| vec![c]);
            let mut updated = p.clone();
            updated.values = history.graph().capture_values(&nodes);
            asks.push(Ask::Command(Command::UpdatePreset { preset: updated }, None));
        }
        if ui.small_button(t!("cues.panel.add_cue")).on_hover_text(t!("cues.panel.add_cue_tooltip")).clicked() {
            let mut cues = history.graph().show().cues().to_vec();
            cues.push(Cue::new(p.id, self.fade, self.curve));
            asks.push(Ask::Command(Command::SetCues { cues }, None));
        }
        if ui.add_enabled(i > 0, egui::Button::new("↑").small()).clicked() {
            asks.push(Ask::Command(Command::MovePreset { id: p.id, index: i - 1 }, None));
        }
        if ui.add_enabled(i + 1 < count, egui::Button::new("↓").small()).clicked() {
            asks.push(Ask::Command(Command::MovePreset { id: p.id, index: i + 1 }, None));
        }
        if ui.small_button("✖").on_hover_text(t!("cues.panel.remove_preset_tooltip")).clicked() {
            asks.push(Ask::Command(Command::RemovePreset { id: p.id }, None));
        }
    }

    fn cues(&mut self, ui: &mut egui::Ui, history: &History, asks: &mut Vec<Ask>) {
        let show = history.graph().show();
        ui.heading(t!("cues.panel.cues"));
        if show.cues().is_empty() {
            ui.weak(t!("cues.panel.no_cue"));
            return;
        }
        let current = self.player.current();
        let cues = show.cues();
        egui::ScrollArea::vertical().id_salt("cues_list_scroll").max_height(260.0).show(ui, |ui| {
            for (i, c) in cues.iter().enumerate() {
                ui.horizontal(|ui| {
                    let name = show.preset(c.preset).map_or("?", |p| p.name.as_str());
                    let label = if c.label.is_empty() { name } else { c.label.as_str() };
                    let text = RichText::new(format!("{}. {label}", i + 1));
                    let text = if current == Some(i) { text.strong().color(Color32::from_rgb(90, 200, 110)) } else { text };
                    if ui.add(egui::Button::new(text).frame(false)).on_hover_text(t!("cues.panel.go_cue_tooltip")).clicked() {
                        asks.push(Ask::Play(CueAction::Go(i)));
                    }
                    let mut edited = c.clone();
                    let mut fade_changed = ui.add(egui::DragValue::new(&mut edited.fade).range(0.0..=Cue::FADE_MAX).speed(0.05).suffix(" s")).changed();
                    let curve_changed = curve_choice(ui, ("cues_curve", i), &mut edited.curve);
                    fade_changed &= edited.fade != c.fade;
                    if fade_changed || curve_changed {
                        let mut all = cues.to_vec();
                        all[i] = edited;
                        // A drag of the duration is one undo step.
                        let gesture = fade_changed.then(|| format!("cues_fade:{i}"));
                        asks.push(Ask::Command(Command::SetCues { cues: all }, gesture));
                    }
                    let moved = |from: usize, to: usize| {
                        let mut all = cues.to_vec();
                        let c = all.remove(from);
                        all.insert(to, c);
                        Command::SetCues { cues: all }
                    };
                    if ui.add_enabled(i > 0, egui::Button::new("↑").small()).clicked() {
                        asks.push(Ask::Command(moved(i, i - 1), None));
                    }
                    if ui.add_enabled(i + 1 < cues.len(), egui::Button::new("↓").small()).clicked() {
                        asks.push(Ask::Command(moved(i, i + 1), None));
                    }
                    if ui.small_button("✖").on_hover_text(t!("cues.panel.remove_cue_tooltip")).clicked() {
                        let mut all = cues.to_vec();
                        all.remove(i);
                        asks.push(Ask::Command(Command::SetCues { cues: all }, None));
                    }
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use projekt_graph::Graph;

    #[test]
    fn capture_takes_the_selection_or_the_open_component() {
        let mut h = History::new(Graph::new());
        let a = h.apply(Command::AddNode { kind: "texture.color".into(), position: [0.0, 0.0], name: None }).unwrap().created.unwrap();
        let mut panel = CuePanel::default();
        assert!(panel.capture(&mut h, &[], None).is_err(), "nothing selected, at the root");
        panel.capture(&mut h, &[a], None).unwrap();
        let c = h.apply(Command::Group { nodes: vec![a], name: None }).unwrap().created.unwrap();
        panel.new_name = "Scene B".into();
        panel.capture(&mut h, &[], Some(c)).unwrap();
        let presets = h.graph().show().presets();
        assert_eq!(presets.len(), 2);
        assert_eq!(presets[1].name, "Scene B");
        assert_eq!(presets[1].component, Some(c));
        assert!(panel.new_name.is_empty());
    }

    #[test]
    fn go_from_the_panel_is_one_undo_step() {
        let mut h = History::new(Graph::new());
        let a = h.apply(Command::AddNode { kind: "texture.color".into(), position: [0.0, 0.0], name: None }).unwrap().created.unwrap();
        let mut panel = CuePanel::default();
        panel.capture(&mut h, &[a], None).unwrap();
        let id = h.graph().show().presets()[0].id;
        h.apply(Command::SetCues { cues: vec![Cue::new(id, 0.0, FadeCurve::Linear)] }).unwrap();
        let red = projekt_graph::ParamValue::Color([1.0, 0.0, 0.0, 1.0]);
        h.apply(Command::SetParam { node: a, param: "color".into(), value: red.clone() }).unwrap();
        assert!(panel.trigger(&mut h, CueAction::Next).unwrap());
        assert_ne!(h.graph().node(a).unwrap().params["color"], red);
        h.undo().unwrap();
        assert_eq!(h.graph().node(a).unwrap().params["color"], red);
    }
}
