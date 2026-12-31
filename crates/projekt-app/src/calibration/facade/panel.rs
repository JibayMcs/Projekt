//! The settings beside the photo: search, list of shapes, chosen shape, destination, and the page
//! of the moved projector.

use std::collections::BTreeSet;

use egui::{Color32, RichText, Sense, Ui};
use egui_phosphor::regular as icons;
use projekt_graph::surfaces::Shape;
use projekt_graph::{Graph, History, NodeId};
use projekt_i18n::t;

use super::canvas::{Picker, status_color};
use super::convert::Spot;
use super::drafts::{Form, Status};
use super::{Asked, Facade, Plan, Realignment, Target, place};
use crate::theme;

/// Rows of the list shown before it scrolls.
const LIST_ROWS: f32 = 7.0;
/// Corners outside the measurement told one by one.
const TOLD: usize = 4;

fn colored(ui: &mut Ui, text: &str, color: Color32) {
    ui.add(egui::Label::new(RichText::new(text).color(color)).wrap());
}

fn path(g: &Graph, n: NodeId) -> String {
    g.path(n).unwrap_or_default()
}

impl Facade {
    pub(super) fn side_panel(&mut self, ui: &mut Ui, h: &History, target: &Target, asked: &mut Asked) {
        self.measurement_choice(ui);
        self.search_settings(ui);
        self.shapes(ui, target);
        self.chosen_shape(ui);
        self.destination(ui, h.graph(), target, asked);
        theme::window_section(ui, &t!("facade.realign.title"), false);
        let ready = target.node.is_some() && target.surfaces.as_ref().is_ok_and(|s| !s.is_empty()) && self.sheet.is_some();
        let button = ui.add_enabled(ready, egui::Button::new(t!("facade.realign.open")));
        if button.on_hover_text(t!("facade.realign.open_tooltip")).on_disabled_hover_text(t!("facade.realign.nothing")).clicked() {
            self.list_entries();
            (self.realignment, self.message) = (Some(Realignment::default()), None);
        }
    }

    fn measurement_choice(&mut self, ui: &mut Ui) {
        theme::window_section(ui, &t!("facade.measurement"), true);
        let current = self.sheet.as_ref().map(|s| s.measurement.clone());
        let name = match &current {
            Some(m) if m.name.is_empty() => t!("facade.unsaved_measurement"),
            Some(m) => m.name.clone(),
            None => String::new(),
        };
        let mut read = None;
        egui::ComboBox::from_id_salt("facade-measurement").width(ui.available_width()).truncate().selected_text(name).show_ui(ui, |ui| {
            for e in self.entries.iter().filter(|e| e.damaged.is_none()) {
                let selected = current.as_ref().is_some_and(|m| m.created == e.created);
                if ui.selectable_label(selected, &e.name).clicked() && !selected {
                    read = Some(e.path.clone());
                }
            }
        });
        if let Some(path) = read {
            self.read_entry(ui.ctx(), path);
        }
    }

    fn search_settings(&mut self, ui: &mut Ui) {
        theme::window_section(ui, &t!("facade.search.title"), false);
        theme::window_note(ui, &t!("facade.search.warning"));
        let before = self.sensitivity;
        let changed = ui
            .horizontal(|ui| {
                ui.label(t!("facade.search.sensitivity"));
                ui.spacing_mut().slider_width = (ui.available_width() - theme::FIELD_NUMBER_WIDTH).max(theme::SPACE_2XL);
                let mut percent = self.sensitivity * 100.0;
                let r = ui.add(egui::Slider::new(&mut percent, 0.0..=100.0).fixed_decimals(0).suffix(" %"));
                self.sensitivity = percent / 100.0;
                r.on_hover_text(t!("facade.search.sensitivity_tooltip"))
            })
            .inner;
        // Not at each step of the slider: once it is let go.
        let again = changed.drag_stopped() || (self.sensitivity != before && !changed.dragged());
        let ready = self.sheet.is_some() && self.searching.is_none();
        let clicked = ui.add_enabled(ready, egui::Button::new(t!("facade.search.again"))).on_hover_text(t!("facade.search.again_tooltip")).clicked();
        if again || clicked {
            self.search(ui.ctx());
        }
        let proposals = self.drafts.proposals();
        if self.searching.is_some() {
            theme::window_note(ui, &t!("facade.search.running"));
        } else if !proposals.is_empty() {
            colored(ui, &t!("facade.search.found", n = proposals.len()), theme::WARNING);
        } else if self.drafts.searched && self.drafts.list.is_empty() {
            theme::window_note(ui, &t!("facade.search.nothing"));
        }
    }

    fn shapes(&mut self, ui: &mut Ui, target: &Target) {
        let surfaces = target.surfaces.as_deref().unwrap_or_default();
        theme::window_section(ui, &t!("facade.shapes.title"), false);
        let proposals = self.drafts.proposals();
        // On the selection when there is one, else on all the proposals.
        let chosen: BTreeSet<u64> = if self.drafts.selected.len() > 1 { self.drafts.selected.clone() } else { proposals.clone() };
        if !chosen.is_empty() {
            let several = self.drafts.selected.len() > 1;
            ui.horizontal(|ui| {
                let (keep, refuse) = if several {
                    (t!("facade.shapes.keep_selection", n = chosen.len()), t!("facade.shapes.refuse_selection", n = chosen.len()))
                } else {
                    (t!("facade.shapes.keep_all", n = chosen.len()), t!("facade.shapes.refuse_all"))
                };
                if chosen.iter().any(|k| proposals.contains(k)) && ui.button(keep).clicked() {
                    self.drafts.keep(&chosen, surfaces);
                }
                if ui.button(refuse).on_hover_text(t!("facade.shapes.remove_tooltip")).clicked() {
                    self.drafts.reject(&chosen);
                }
            });
        }
        if self.drafts.list.is_empty() {
            theme::window_note(ui, &t!("facade.shapes.none"));
        }
        let (mut keep, mut refuse, mut click) = (None, None, None);
        let rows = self.drafts.list.len() as f32;
        egui::ScrollArea::vertical().id_salt("facade-shapes").max_height(LIST_ROWS * theme::LIST_ROW).auto_shrink([false, rows <= LIST_ROWS]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (i, d) in self.drafts.list.iter().enumerate() {
                let (response, rect) = theme::list_row(ui, self.drafts.selected.contains(&d.key), Sense::click());
                let status = d.status(target.node, surfaces);
                let blocked = d.converted().is_some_and(|c| !c.complete());
                let color = if blocked { theme::ERROR } else { status_color(status) };
                let dot = egui::pos2(rect.left() + theme::SPACE_L, rect.center().y);
                ui.painter().circle_filled(dot, theme::LIST_DOT / 2.0 + theme::STROKE, color);
                let name = if d.name.is_empty() { t!("facade.shapes.proposal", n = i + 1) } else { d.name.clone() };
                let note = match status {
                    _ if blocked => t!("facade.status.blocked"),
                    Status::Proposed => String::new(),
                    Status::Ready => t!("facade.status.ready"),
                    Status::Written => t!("facade.status.written"),
                    Status::Corrected => t!("facade.status.corrected"),
                };
                let mut buttons = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::right_to_left(egui::Align::Center)));
                buttons.spacing_mut().item_spacing.x = theme::SPACE_XS;
                let remove = if d.kept { (icons::TRASH, t!("facade.shapes.remove_tooltip")) } else { (icons::X, t!("facade.shapes.refuse_one")) };
                if theme::param_action(&mut buttons, remove.0, false, theme::TEXT_SOFT, &remove.1).clicked() {
                    refuse = Some(d.key);
                }
                if !d.kept && theme::param_action(&mut buttons, icons::CHECK, true, theme::OK, &t!("facade.shapes.keep_one")).clicked() {
                    keep = Some(d.key);
                }
                let mut text = rect;
                text.max.x = buttons.min_rect().left();
                if !note.is_empty() {
                    let galley = ui.painter().layout_no_wrap(note, egui::FontId::proportional(theme::TEXT_SMALL), theme::TEXT_SOFT);
                    text.max.x -= galley.size().x + theme::SPACE_M;
                    ui.painter().galley(egui::pos2(text.max.x, rect.center().y - galley.size().y / 2.0), galley, theme::TEXT_SOFT);
                }
                theme::list_text(ui, text, rect.left() + theme::SPACE_2XL, &name, if d.kept { theme::TEXT } else { theme::TEXT_SOFT });
                if response.clicked() {
                    click = Some(d.key);
                }
            }
        });
        if let Some(key) = click {
            if !ui.input(|i| i.modifiers.shift || i.modifiers.command) {
                self.drafts.selected = [key].into();
            } else if !self.drafts.selected.remove(&key) {
                self.drafts.selected.insert(key);
            }
        }
        if let Some(key) = keep {
            self.drafts.keep(&[key].into(), surfaces);
            self.drafts.selected = [key].into();
        }
        if let Some(key) = refuse {
            self.drafts.reject(&[key].into());
        }
        if !self.drafts.refused.is_empty() && ui.button(t!("facade.shapes.take_back", n = self.drafts.refused.len())).clicked() {
            self.drafts.take_back();
        }
    }

    /// The only selected shape: name, kind of surface, and what the measurement says of it.
    fn chosen_shape(&mut self, ui: &mut Ui) {
        let Some(d) = self.drafts.single().and_then(|key| self.drafts.get_mut(key)) else { return };
        theme::window_section(ui, &t!("facade.chosen.title"), false);
        if d.kept && d.linked.is_none() {
            ui.horizontal(|ui| {
                ui.label(t!("facade.chosen.name"));
                ui.add(egui::TextEdit::singleline(&mut d.name).margin(theme::FIELD_MARGIN).desired_width(f32::INFINITY));
            });
        }
        let form = d.form;
        if d.figure.shape == Shape::Quad {
            let choices = [
                (t!("facade.form.auto"), t!("facade.form.auto_tooltip")),
                (t!("facade.form.quad"), t!("facade.form.quad_tooltip")),
                (t!("facade.form.grid"), t!("facade.form.grid_tooltip")),
            ];
            let forms = [Form::Auto, Form::Quad, Form::Grid];
            if let Some(i) = ui.horizontal(|ui| theme::segmented(ui, &choices, forms.iter().position(|f| *f == form).unwrap_or(0))).inner
                && forms[i] != form
            {
                (d.form, d.changed) = (forms[i], true);
            }
        }
        let Some(converted) = d.converted() else {
            theme::window_note(ui, &t!("facade.chosen.computing"));
            return;
        };
        if converted.folded {
            colored(ui, &t!("facade.chosen.folded"), theme::ERROR_TEXT);
            return;
        }
        let missing: Vec<_> = converted.spots.iter().enumerate().filter_map(|(i, s)| if let Spot::Missing(why) = s { Some((i + 1, why)) } else { None }).collect();
        for (n, why) in missing.iter().take(TOLD) {
            colored(ui, &t!("facade.chosen.missing", n = n, why = why), theme::ERROR_TEXT);
        }
        if !missing.is_empty() {
            theme::window_note(ui, &t!("facade.chosen.missing_advice"));
            return;
        }
        let deduced = converted.spots.iter().filter(|s| matches!(s, Spot::Deduced(_))).count();
        if deduced > 0 {
            colored(ui, &t!("facade.chosen.deduced", n = deduced), theme::WARNING);
        }
        if d.figure.shape != Shape::Quad {
            return;
        }
        let pixels = |e: f64| format!("{e:.1}");
        match converted.quad_error {
            None => theme::window_note(ui, &t!("facade.chosen.not_judged")),
            Some(e) => theme::window_note(ui, &t!("facade.chosen.quad_error", pixels = pixels(e))),
        }
        if let Some(grid) = &converted.grid {
            theme::window_note(ui, &t!("facade.chosen.grid_error", side = grid.side, pixels = pixels(grid.error)));
            if grid.deduced > 0 && d.is_grid() {
                theme::window_note(ui, &t!("facade.chosen.grid_deduced", n = grid.deduced));
            }
        }
        let not_flat = converted.quad_error.is_some_and(|e| e > converted.limit);
        match (converted.wants_grid(), d.is_grid()) {
            (true, true) => colored(ui, &t!("facade.chosen.grid_better"), theme::OK),
            (true, false) => colored(ui, &t!("facade.chosen.grid_advised"), theme::WARNING),
            (false, false) if not_flat => colored(ui, &t!("facade.chosen.not_flat"), theme::WARNING),
            (false, false) if form == Form::Grid => theme::window_note(ui, &t!("facade.chosen.grid_useless")),
            _ => {}
        }
    }

    fn destination(&mut self, ui: &mut Ui, g: &Graph, target: &Target, asked: &mut Asked) {
        theme::window_section(ui, &t!("facade.goal.title"), false);
        let Some(output) = target.output else {
            colored(ui, &t!("facade.goal.no_output"), theme::WARNING);
            return;
        };
        let labels = [t!("facade.goal.output"), t!("facade.goal.node")];
        let width = theme::label_column_width(ui, labels.iter().map(String::as_str));
        ui.horizontal(|ui| {
            theme::form_label(ui, &labels[0], width);
            egui::ComboBox::from_id_salt("facade-output").width(ui.available_width()).truncate().selected_text(path(g, output)).show_ui(ui, |ui| {
                for o in place::outputs(g) {
                    if ui.selectable_label(o == output, path(g, o)).clicked() && o != output {
                        self.goal = super::Goal { output: Some(o), ..Default::default() };
                    }
                }
            });
        });
        ui.horizontal(|ui| {
            theme::form_label(ui, &labels[1], width);
            let name = |n: Option<NodeId>| n.map_or_else(|| t!("facade.goal.new_node"), |n| path(g, n));
            egui::ComboBox::from_id_salt("facade-node").width(ui.available_width()).truncate().selected_text(name(target.node)).show_ui(ui, |ui| {
                for n in place::surface_nodes(g, output).into_iter().map(Some).chain([None]) {
                    if ui.selectable_label(n == target.node, name(n)).clicked() {
                        (self.goal.node, self.goal.fresh) = (n, n.is_none());
                    }
                }
            });
        });
        match (&target.surfaces, target.node) {
            (Err(e), _) => colored(ui, e, theme::ERROR_TEXT),
            (Ok(_), None) => theme::window_note(ui, &t!("facade.goal.new_node_note")),
            (Ok(s), Some(_)) if !s.is_empty() => theme::window_note(ui, &t!("facade.goal.existing", n = s.len())),
            _ => {}
        }
        if let Some(n) = target.node.and_then(|n| place::deformed_after(g, output, n)) {
            colored(ui, &t!("facade.goal.deformed", name = path(g, n)), theme::WARNING);
            if ui.button(t!("facade.goal.show_node")).clicked() {
                asked.select = Some(n);
            }
        }
        if !target.frame.fills() {
            colored(ui, &t!("facade.goal.bands"), theme::WARNING);
        }
        let measured = self.sheet.as_ref().map(|s| s.measurement.output.clone()).filter(|o| !o.is_empty());
        if let Some(name) = measured {
            theme::window_note(ui, &t!("facade.goal.screen", name = name));
        }
    }

    pub(super) fn actions(&mut self, ui: &mut Ui, target: &Target, plan: &Plan, asked: &mut Asked) {
        let (new, corrected) = (plan.new.len(), plan.corrected.len());
        let label = match (new, corrected) {
            (_, 0) => t!("facade.place", n = new),
            (0, _) => t!("facade.correct", n = corrected),
            _ => t!("facade.place_and_correct", n = new, m = corrected),
        };
        let ready = new + corrected > 0 && !plan.waiting && target.output.is_some() && target.surfaces.is_ok();
        asked.place = theme::button_primary(ui, ready, &label).on_hover_text(t!("facade.place_tooltip")).clicked();
        if ui.button(t!("facade.close")).clicked() {
            self.close();
        }
        let (text, color) = if !plan.blocked.is_empty() {
            (t!("facade.blocked", names = plan.blocked.join(", ")), theme::ERROR_TEXT)
        } else if let Some((good, text)) = &self.message {
            (text.clone(), if *good { theme::OK } else { theme::ERROR_TEXT })
        } else {
            return;
        };
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| ui.add(egui::Label::new(RichText::new(&text).color(color)).truncate()));
    }

    // ---- the projector moved -----------------------------------------------------------------

    pub(super) fn realign_panel(&mut self, ui: &mut Ui, target: &Target) {
        theme::window_section(ui, &t!("facade.realign.title"), true);
        ui.add(egui::Label::new(t!("facade.realign.intro")).wrap());
        let new = self.sheet.as_ref().map(|s| s.measurement.clone());
        let new_name = new.as_ref().map(|m| m.name.clone()).unwrap_or_default();
        let Some(r) = &mut self.realignment else { return };
        theme::window_section(ui, &t!("facade.realign.old"), false);
        let others: Vec<_> = self.entries.iter().filter(|e| e.damaged.is_none() && new.as_ref().is_none_or(|m| m.created != e.created)).collect();
        if others.is_empty() {
            colored(ui, &t!("facade.realign.no_other"), theme::WARNING);
        }
        let current = r.old.as_ref().map(|s| (s.measurement.created, s.measurement.name.clone()));
        let text = current.as_ref().map_or_else(|| t!("facade.realign.choose_old"), |c| c.1.clone());
        egui::ComboBox::from_id_salt("facade-old").width(ui.available_width()).truncate().selected_text(text).show_ui(ui, |ui| {
            for e in others {
                let selected = current.as_ref().is_some_and(|c| c.0 == e.created);
                if ui.selectable_label(selected, &e.name).clicked() && !selected {
                    let (file, ctx) = (e.path.clone(), ui.ctx().clone());
                    let read = move |_: &super::super::Watch| Ok(std::sync::Arc::new(super::Sheet::new(&ctx, std::sync::Arc::new(super::measurement::load(&file)?))));
                    match super::Job::start(ui.ctx(), read) {
                        Ok(job) => (r.reading, r.message) = (Some(job), None),
                        Err(e) => r.message = Some(e),
                    }
                }
            }
        });
        if r.reading.is_some() {
            ui.spinner();
        }
        ui.add(egui::Label::new(RichText::new(t!("facade.realign.new", name = new_name)).size(theme::TEXT_SMALL).color(theme::TEXT_SOFT)).wrap());

        theme::window_section(ui, &t!("facade.realign.phone"), false);
        // Other photo sizes cannot be the same view.
        let other_size = r.old.as_ref().zip(new.as_ref()).is_some_and(|(a, b)| [a.measurement.map.width, a.measurement.map.height] != [b.map.width, b.map.height]);
        r.phone_moved |= other_size;
        ui.add_enabled_ui(!other_size, |ui| {
            ui.radio_value(&mut r.phone_moved, false, t!("facade.realign.phone_same"));
            ui.radio_value(&mut r.phone_moved, true, t!("facade.realign.phone_moved"));
        });
        if other_size {
            theme::window_note(ui, &t!("facade.realign.other_size"));
        }
        if r.phone_moved {
            theme::window_note(ui, &t!("facade.realign.flat_only"));
            if r.pickers.iter().any(|p| !p.points.is_empty()) && ui.button(t!("facade.realign.clear_points")).clicked() {
                r.pickers = [Picker::default(), Picker::default()];
            }
        }
        if let Some(text) = &r.message {
            colored(ui, text, theme::ERROR_TEXT);
        }
        let count = target.surfaces.as_ref().map_or(0, Vec::len);
        ui.add_space(theme::SPACE_M);
        theme::window_note(ui, &t!("facade.realign.count", n = count));
    }

    pub(super) fn realign_actions(&mut self, ui: &mut Ui, target: &Target) {
        let Some(r) = &self.realignment else { return };
        let picked = !r.phone_moved || r.pickers.iter().all(|p| p.points.len() == 4);
        let surfaces = target.surfaces.as_ref().ok().filter(|s| !s.is_empty());
        let ready = r.old.is_some() && r.job.is_none() && r.reading.is_none() && picked && surfaces.is_some();
        if theme::button_primary(ui, ready, &t!("facade.realign.run")).clicked()
            && let (Some(node), Some(surfaces)) = (target.node, surfaces)
        {
            self.realign(ui.ctx(), node, surfaces.clone(), target.image);
        }
        if ui.button(t!("calibration.cancel")).clicked() {
            self.realignment = None;
        }
    }
}
