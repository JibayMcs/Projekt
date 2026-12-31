//! What each step of the assistant shows. One step, one action.

use std::path::Path;

use egui::{Color32, RichText, Ui, pos2, vec2};
use projekt_i18n::t;
use projekt_video::camera::{self, CameraStatus};

use super::live::Light;
use super::measurement::{Advice, Verdict};
use super::phone::Phone;
use super::projection::{Purpose, Stop};
use super::unsaved::MAX_UNSAVED;
use super::{Calibration, Failure, Source, Step, VIDEOS, Watched};
use crate::phone_link::server::Status;
use crate::screens::Screen;
use crate::theme;

/// Height of an image of the assistant.
const IMAGE_HEIGHT: f32 = theme::SPACE_2XL * 13.0;
/// Height of a step, when the screen allows it.
const BODY_HEIGHT: f32 = theme::SPACE_2XL * 21.0;
/// Room left under an image for the texts that follow it.
const UNDER_IMAGE: f32 = theme::SPACE_2XL * 2.5;

/// Area of an image: as high as the step allows without scrolling.
fn image_area(ui: &mut Ui) -> egui::Rect {
    let room = ui.clip_rect().bottom() - ui.cursor().top() - UNDER_IMAGE;
    let size = vec2(ui.available_width(), room.clamp(IMAGE_HEIGHT / 2.0, IMAGE_HEIGHT));
    ui.allocate_exact_size(size, egui::Sense::hover()).0
}

fn colored(ui: &mut Ui, text: &str, color: Color32) {
    ui.add(egui::Label::new(RichText::new(text).color(color)).wrap());
}

fn paragraph(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(text).wrap());
}

impl Calibration {
    pub(super) fn steps(&mut self, ui: &mut Ui, screens: &[Screen]) {
        self.header(ui);
        self.series_banner(ui);
        ui.add_space(theme::SPACE_M);
        // The same height for every step: the window and its buttons stay in place.
        let height = (ui.available_height() - theme::window_actions_height(ui)).min(BODY_HEIGHT);
        ui.allocate_ui(vec2(ui.available_width(), height), |ui| {
            theme::scroll_list(ui, ("calibration-step", self.step as u8), |ui| match self.step {
                Step::Choose => self.choose(ui, screens),
                Step::Frame => self.frame_camera(ui, screens),
                Step::Measure => self.launch(ui, screens),
                Step::Check => self.check(ui, screens),
            });
        });
        theme::window_actions(ui, |ui| self.actions(ui, screens));
    }

    /// The four steps, the current one in the accent color.
    fn header(&self, ui: &mut Ui) {
        let steps = [
            (Step::Choose, t!("calibration.step.choose")),
            (Step::Frame, t!("calibration.step.frame")),
            (Step::Measure, t!("calibration.step.measure")),
            (Step::Check, t!("calibration.step.check")),
        ];
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = theme::SPACE_L;
            for (i, (step, name)) in steps.into_iter().enumerate() {
                let text = RichText::new(format!("{}. {name}", i + 1));
                ui.label(if step == self.step { text.strong().color(theme::ACCENT) } else { text.color(theme::TEXT_SOFT) });
            }
        });
    }

    // ---- 1. choose ---------------------------------------------------------------------------

    fn choose(&mut self, ui: &mut Ui, screens: &[Screen]) {
        paragraph(ui, &t!("calibration.choose.intro"));
        theme::window_section(ui, &t!("calibration.choose.screen"), false);
        let chosen = self.chosen(screens);
        let label = |i: usize| screens.get(i).map(Screen::label).unwrap_or_default();
        egui::ComboBox::from_id_salt("calibration-screen").width(theme::DIALOG_FIELD_WIDTH).selected_text(label(chosen)).show_ui(ui, |ui| {
            for i in 0..screens.len() {
                if ui.selectable_label(i == chosen, label(i)).clicked() {
                    self.screen = Some(i);
                    // The patterns of another screen would not fit.
                    self.projected = None;
                }
            }
        });
        if screens.len() < 2 || !screens.iter().any(|s| s.main) || screens.get(chosen).is_some_and(|s| s.main) {
            colored(ui, &t!("calibration.choose.same_screen"), theme::WARNING);
        }

        theme::window_section(ui, &t!("calibration.choose.source"), false);
        for (source, name, note) in [
            (Source::Phone, t!("calibration.source.phone"), t!("calibration.source.phone_note")),
            (Source::Camera, t!("calibration.source.camera"), t!("calibration.source.camera_note")),
            (Source::File, t!("calibration.source.file"), t!("calibration.source.file_note")),
        ] {
            if ui.radio(self.source == source, name).clicked() {
                self.source = source;
            }
            ui.horizontal(|ui| {
                ui.add_space(ui.spacing().icon_width + ui.spacing().icon_spacing);
                theme::window_note(ui, &note);
            });
        }

        theme::window_section(ui, &t!("calibration.choose.saved"), false);
        if self.folder.is_none() {
            theme::window_note(ui, &t!("calibration.choose.no_project"));
        } else if self.entries.is_empty() {
            theme::window_note(ui, &t!("calibration.choose.none"));
        }
        let mut read = None;
        for entry in &self.entries {
            ui.horizontal(|ui| {
                if let Some(problem) = &entry.damaged {
                    colored(ui, &t!("calibration.choose.damaged", name = entry.name, e = problem), theme::ERROR_TEXT);
                    return;
                }
                if ui.add_enabled(self.reading.is_none(), egui::Button::new(t!("calibration.choose.view"))).clicked() {
                    read = Some(entry.path.clone());
                }
                let [w, h] = entry.projector;
                ui.add(egui::Label::new(t!("calibration.choose.entry", name = entry.name, output = entry.output, size = format!("{w}x{h}"))).truncate());
            });
        }
        if let Some(path) = read {
            self.view(ui.ctx(), path);
        }
        self.show_message(ui);
    }

    fn show_message(&self, ui: &mut Ui) {
        if let Some((good, text)) = &self.message {
            colored(ui, text, if *good { theme::OK } else { theme::ERROR_TEXT });
        }
    }

    // ---- 2. frame ----------------------------------------------------------------------------

    fn frame_camera(&mut self, ui: &mut Ui, screens: &[Screen]) {
        paragraph(ui, &t!("calibration.frame.intro"));
        ui.add_space(theme::SPACE_S);
        ui.horizontal(|ui| {
            let framing = self.projection.as_ref().is_some_and(|p| p.purpose() == Purpose::Framing);
            if framing {
                if ui.button(t!("calibration.frame.hide")).clicked() {
                    self.projection = None;
                }
            } else if ui.button(t!("calibration.frame.show")).clicked() {
                self.project(ui.ctx(), Purpose::Framing, screens);
            }
            theme::window_note(ui, &t!("calibration.escape"));
        });
        self.show_stop(ui);
        ui.add_space(theme::SPACE_M);
        match self.source {
            Source::Phone => {
                paragraph(ui, &t!("calibration.phone.intro"));
                ui.add_space(theme::SPACE_S);
                self.phone_code(ui);
            }
            Source::Camera => self.camera_view(ui),
            Source::File => paragraph(ui, &t!("calibration.frame.file")),
        }
    }

    fn phone_code(&mut self, ui: &mut Ui) {
        let Some(phone) = &mut self.phone else { return };
        if phone.usable() {
            phone.ui(ui, &self.hotspots);
            if let Ok(status) = phone.status() {
                phone_status(ui, &status);
            }
            return;
        }
        match phone.status() {
            Err(e) => colored(ui, e, theme::ERROR_TEXT),
            Ok(_) => paragraph(ui, &t!("calibration.phone.expired")),
        }
        if ui.button(t!("calibration.phone.renew")).clicked() {
            phone.renew(ui.ctx());
        }
    }

    fn camera_view(&mut self, ui: &mut Ui) {
        let devices = camera::device_list();
        if devices.is_empty() {
            colored(ui, &t!("calibration.camera.none"), theme::WARNING);
            theme::window_note(ui, &t!("calibration.camera.usb_phone"));
            return;
        }
        let current = self.watched.as_ref().map(|w| w.name.clone()).unwrap_or_default();
        let mut wanted = None;
        ui.horizontal(|ui| {
            ui.label(t!("calibration.camera.device"));
            egui::ComboBox::from_id_salt("calibration-camera").width(theme::DIALOG_FIELD_WIDTH).truncate().selected_text(&current).show_ui(ui, |ui| {
                for device in devices.iter() {
                    if ui.selectable_label(device.name == current, &device.name).clicked() && device.name != current {
                        wanted = Some(device.name.clone());
                    }
                }
            });
        });
        if let Some(name) = wanted {
            self.watched = Some(Watched::open(name, self.watched.take()));
        }
        let framing = self.projection.as_ref().is_some_and(|p| p.purpose() == Purpose::Framing && p.is_ready());
        if let Some(light) = self.watched.as_ref().and_then(|w| w.light) {
            match light {
                _ if !framing => theme::window_note(ui, &t!("calibration.camera.light_unknown")),
                Light::Good => colored(ui, &t!("calibration.camera.light_good"), theme::OK),
                Light::TooDark => colored(ui, &t!("calibration.camera.light_dark"), theme::WARNING),
                Light::Saturated => colored(ui, &t!("calibration.camera.light_saturated"), theme::WARNING),
            }
        }
        self.camera_image(ui, false);
        theme::window_note(ui, &t!("calibration.camera.usb_phone"));
    }

    /// What the camera sees now, with the marks of the control card on request.
    fn camera_image(&self, ui: &mut Ui, marks: bool) {
        let Some(watched) = &self.watched else { return };
        let rect = image_area(ui);
        let empty = match watched.camera.status() {
            CameraStatus::Missing => t!("calibration.camera.missing"),
            CameraStatus::Failed(e) | CameraStatus::Lost(e) => e,
            CameraStatus::Opening | CameraStatus::Running { .. } => t!("calibration.camera.opening"),
        };
        let ratio = watched.texture.as_ref().map_or(16.0 / 9.0, |t| t.aspect_ratio());
        let image = theme::paint_image_fit(ui.painter(), rect, 0.0, ratio, watched.texture.as_ref().map(|t| t.id()), &empty);
        if marks && watched.texture.is_some() {
            self.paint_marks(ui, image);
        }
    }

    // ---- 3. measure --------------------------------------------------------------------------

    fn launch(&mut self, ui: &mut Ui, screens: &[Screen]) {
        if let Some((job, live)) = &self.job {
            let (live, progress) = (*live, job.progress());
            paragraph(ui, &if live { t!("calibration.measure.live") } else { t!("calibration.measure.decoding") });
            ui.add_space(theme::SPACE_S);
            ui.add(egui::ProgressBar::new(progress).show_percentage());
            if live {
                theme::window_note(ui, &t!("calibration.escape"));
                self.camera_image(ui, false);
            }
            return;
        }
        if let Some(progress) = self.projection.as_ref().filter(|p| p.purpose() == Purpose::Film).map(|p| p.progress()) {
            paragraph(ui, &t!("calibration.measure.projecting"));
            ui.add_space(theme::SPACE_S);
            ui.add(egui::ProgressBar::new(progress.unwrap_or(0.0)).show_percentage());
            theme::window_note(ui, &t!("calibration.escape"));
            return;
        }
        self.show_failure(ui);
        self.show_stop(ui);
        paragraph(ui, &match self.source {
            Source::Phone => t!("calibration.measure.phone"),
            Source::Camera => t!("calibration.measure.camera"),
            Source::File => t!("calibration.measure.file"),
        });
        ui.add_space(theme::SPACE_M);
        if !self.may_start_measure() {
            colored(ui, &t!("calibration.unsaved.limit", count = MAX_UNSAVED), theme::WARNING);
            if ui.button(t!("calibration.choose.unsaved")).clicked() {
                self.resume_unsaved();
            }
        }
        if !self.pending_videos.is_empty() {
            colored(ui, &t!("calibration.unsaved.video_kept"), theme::WARNING);
        }
        egui::Frame::new().fill(theme::WARNING.gamma_multiply(0.12)).corner_radius(theme::RADIUS).inner_margin(theme::margin(theme::SPACE_M)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            colored(ui, &t!("calibration.measure.flashing"), theme::WARNING);
        });
        ui.add_space(theme::SPACE_M);
        let settings = screens.get(self.chosen(screens)).map(|s| self.settings(s)).unwrap_or_default();
        ui.horizontal(|ui| {
            ui.label(t!("calibration.measure.speed"));
            let choices = [
                (t!("calibration.measure.normal"), t!("calibration.measure.normal_tooltip")),
                (t!("calibration.measure.slow"), t!("calibration.measure.slow_tooltip")),
            ];
            if let Some(i) = theme::segmented(ui, &choices, usize::from(self.slow)) {
                self.slow = i == 1;
                self.projected = None;
            }
            theme::window_note(ui, &t!("calibration.measure.duration", seconds = settings.duration().ceil()));
        });
        if ui.checkbox(&mut self.wide, t!("calibration.measure.wide")).on_hover_text(t!("calibration.measure.wide_tooltip")).changed() {
            self.projected = None;
        }
        ui.add_space(theme::SPACE_M);
        match self.source {
            Source::Phone => {
                if self.filmed {
                    colored(ui, &t!("calibration.measure.stop_recording"), theme::OK);
                }
                match self.phone.as_ref().map(|p| (p.usable(), p.status())) {
                    Some((true, Ok(status))) => phone_status(ui, &status),
                    Some((_, Err(e))) => colored(ui, e, theme::ERROR_TEXT),
                    Some((false, Ok(_))) => colored(ui, &t!("calibration.phone.expired_go_back"), theme::WARNING),
                    None => {}
                }
            }
            Source::Camera => {}
            Source::File => {
                if self.filmed {
                    colored(ui, &t!("calibration.measure.copy_video"), theme::OK);
                }
                let label = ui.add(egui::Label::new(t!("calibration.measure.path")).selectable(false).sense(egui::Sense::click()));
                let mut browse = false;
                let field = theme::path_field(ui, &mut self.video, Some(&mut browse));
                if label.clicked() {
                    field.response.request_focus();
                }
                if browse && self.browse.is_none() {
                    self.browse();
                }
                let ready = !self.video.trim().is_empty() && self.may_start_measure();
                if (ui.add_enabled(ready, egui::Button::new(t!("calibration.measure.read"))).clicked() || (field.submitted && ready)) && self.projection.is_none() {
                    // A relative path starts from the folder of the project.
                    let path = self.folder.as_deref().and_then(Path::parent).unwrap_or(Path::new("")).join(self.video.trim());
                    self.read_video(ui.ctx(), screens, path, None);
                }
                theme::window_note(ui, &t!("calibration.measure.formats", list = VIDEOS.join(", ")));
            }
        }
    }

    fn show_stop(&self, ui: &mut Ui) {
        if let Some(why) = self.stopped {
            colored(ui, &why.text(), if why == Stop::Asked { theme::TEXT_SOFT } else { theme::ERROR_TEXT });
            ui.add_space(theme::SPACE_S);
        }
    }

    fn show_failure(&self, ui: &mut Ui) {
        let Some(failure) = &self.failure else { return };
        colored(ui, &failure.text(), theme::ERROR_TEXT);
        if let Failure::Refused(refusal) = failure {
            advice(ui, &Advice::for_refusal(refusal));
        }
        ui.add_space(theme::SPACE_M);
    }

    // ---- 4. check ----------------------------------------------------------------------------

    fn check(&mut self, ui: &mut Ui, screens: &[Screen]) {
        let card = self.projection.as_ref().is_some_and(|p| p.purpose() == Purpose::Card);
        let Some(review) = &mut self.review else {
            paragraph(ui, &t!("calibration.check.nothing"));
            return;
        };
        let compared = card && self.source == Source::Camera && self.watched.is_some();
        let measurement = review.measurement.clone();
        let (texture, ratio) = (review.texture(ui.ctx(), !card), review.ratio());
        let wide = ui.available_width();
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(vec2(wide * 0.6, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(wide * 0.6);
                if compared {
                    self.camera_image(ui, true);
                } else {
                    let rect = image_area(ui);
                    let image = theme::paint_image_fit(ui.painter(), rect, 0.0, ratio, Some(texture), "");
                    if card {
                        self.paint_marks(ui, image);
                    }
                }
                theme::window_note(ui, &if card { t!("calibration.check.marks") } else { t!("calibration.check.legend") });
            });
            ui.vertical(|ui| {
                let (map, stats) = (&measurement.map, &measurement.map.stats);
                let verdict = Verdict::of(map);
                let color = match verdict {
                    Verdict::Good => theme::OK,
                    Verdict::Usable => theme::WARNING,
                    Verdict::Insufficient => theme::ERROR_TEXT,
                };
                colored(ui, &verdict.text(), color);
                self.unsaved_notes(ui);
                ui.add_space(theme::SPACE_S);
                let percent = |part: f64| format!("{:.0}", part * 100.0);
                paragraph(ui, &t!("calibration.check.projector", percent = percent(stats.projector_coverage)));
                paragraph(ui, &t!("calibration.check.lit", percent = percent(stats.lit_coverage)));
                paragraph(ui, &t!("calibration.check.error", pixels = format!("{:.1}", stats.estimated_error)));
                if !measurement.output.is_empty() {
                    theme::window_note(ui, &t!("calibration.check.output", name = measurement.output, size = format!("{}x{}", map.projector[0], map.projector[1])));
                }
                let mut list = Advice::for_map(map);
                // A video read for another screen than the filmed one looks like a part of the image.
                if self.source != Source::Camera && !self.saved && list.contains(&Advice::Reframe) {
                    list.push(Advice::SameSettings);
                }
                advice(ui, &list);
                ui.add_space(theme::SPACE_M);
                if card {
                    if ui.button(t!("calibration.check.card_hide")).clicked() {
                        self.projection = None;
                    }
                } else if ui.button(t!("calibration.check.card_show")).on_hover_text(t!("calibration.check.card_tooltip")).clicked() {
                    self.project(ui.ctx(), Purpose::Card, screens);
                }
                theme::window_note(ui, &t!("calibration.escape"));
                self.show_stop(ui);
            });
        });
        ui.add_space(theme::SPACE_M);
        if self.folder.is_none() {
            colored(ui, &t!("calibration.check.no_project"), theme::WARNING);
        } else if !self.saved {
            ui.horizontal(|ui| {
                ui.label(t!("calibration.check.name"));
                let field = ui.add_enabled(self.saving.is_none(), egui::TextEdit::singleline(&mut self.name).margin(theme::FIELD_MARGIN).desired_width(theme::DIALOG_FIELD_WIDTH));
                if field.changed() {
                    (self.replace, self.message) = (false, None);
                }
            });
        }
        if self.replace {
            colored(ui, &t!("calibration.check.replace_question", name = self.name.trim()), theme::WARNING);
        }
        self.show_message(ui);
    }

    /// Where the marks of the control card must be, if the measurement is right.
    fn paint_marks(&self, ui: &Ui, image: egui::Rect) {
        let Some(review) = &self.review else { return };
        for (i, mark) in review.marks.iter().enumerate() {
            let Some([x, y]) = mark else { continue };
            let at = image.min + image.size() * vec2(*x, *y);
            let arm = theme::SPACE_M;
            for (width, color) in [(theme::STROKE_STRONG + 2.0 * theme::STROKE, Color32::BLACK), (theme::STROKE_ACCENT, theme::ACCENT)] {
                let stroke = theme::stroke(width, color);
                ui.painter().line_segment([at - vec2(arm, 0.0), at + vec2(arm, 0.0)], stroke);
                ui.painter().line_segment([at - vec2(0.0, arm), at + vec2(0.0, arm)], stroke);
            }
            let font = egui::FontId::proportional(theme::TEXT_BODY);
            let text = ui.painter().layout_no_wrap((i + 1).to_string(), font, theme::TEXT_HEADER);
            let corner = pos2(at.x + theme::SPACE_XS, at.y + theme::SPACE_XS);
            let band = egui::Rect::from_min_size(corner, text.size()).expand2(vec2(theme::SPACE_2XS, 0.0));
            ui.painter().rect_filled(band, theme::RADIUS_SMALL, theme::OVERLAY);
            ui.painter().galley(corner, text, theme::TEXT_HEADER);
        }
    }

    // ---- actions -----------------------------------------------------------------------------

    fn actions(&mut self, ui: &mut Ui, screens: &[Screen]) {
        let running = self.job.is_some() || self.projection.as_ref().is_some_and(|p| matches!(p.purpose(), Purpose::Film | Purpose::Measure));
        match self.step {
            Step::Choose => {
                if theme::button_primary(ui, !screens.is_empty(), &t!("calibration.next")).clicked() {
                    (self.step, self.message, self.failure, self.stopped) = (Step::Frame, None, None, None);
                }
                if self.unsaved() && ui.button(t!("calibration.choose.unsaved")).clicked() {
                    self.resume_unsaved();
                }
            }
            Step::Frame => {
                let ready = self.source != Source::Camera || self.watched.as_ref().is_some_and(|w| w.texture.is_some());
                if theme::button_primary(ui, ready, &t!("calibration.next")).clicked() {
                    self.step = Step::Measure;
                }
                self.back(ui, Step::Choose);
            }
            Step::Measure if running => {
                if ui.button(t!("calibration.cancel")).clicked() {
                    self.job = None;
                    self.projection = None;
                }
            }
            Step::Measure => {
                let ready = (self.source != Source::Camera || self.watched.as_ref().is_some_and(|w| w.texture.is_some())) && self.may_start_measure();
                if theme::button_primary(ui, ready, &t!("calibration.measure.launch")).clicked() {
                    let purpose = if self.source == Source::Camera { Purpose::Measure } else { Purpose::Film };
                    self.project(ui.ctx(), purpose, screens);
                }
                self.back(ui, Step::Frame);
            }
            Step::Check => {
                if self.replace {
                    if theme::button_primary(ui, true, &t!("calibration.check.replace")).clicked() {
                        self.save(ui.ctx(), true);
                    }
                    if ui.button(t!("calibration.cancel")).clicked() {
                        self.replace = false;
                    }
                    return;
                }
                if self.saved {
                    if theme::button_primary(ui, true, &t!("calibration.check.close")).clicked() {
                        self.close();
                    }
                } else {
                    let ready = self.review.is_some() && self.folder.is_some() && self.saving.is_none() && !self.name.trim().is_empty();
                    if theme::button_primary(ui, ready, &t!("calibration.check.save")).clicked() {
                        self.save(ui.ctx(), false);
                    }
                }
                self.straighten_button(ui);
                // Only a measurement in no file can be discarded: it is lost for good.
                if !self.saved && self.review.is_some() && ui.add_enabled(self.saving.is_none(), egui::Button::new(t!("calibration.check.discard"))).clicked() {
                    self.ask_discard();
                }
                if ui.button(t!("calibration.check.again")).clicked() {
                    (self.step, self.projection) = (Step::Frame, None);
                    // The page takes one video only.
                    if let Some(phone) = self.phone.as_mut().filter(|p| !p.usable()) {
                        Phone::renew(phone, ui.ctx());
                    }
                }
                self.back(ui, Step::Choose);
                if self.facade.open_button(ui, self.review.as_ref().map(|r| &r.measurement)) {
                    self.close();
                }
            }
        }
    }

    fn back(&mut self, ui: &mut Ui, step: Step) {
        if ui.button(t!("calibration.back")).clicked() {
            (self.step, self.projection, self.failure, self.stopped) = (step, None, None, None);
        }
    }
}

fn advice(ui: &mut Ui, list: &[Advice]) {
    for line in list {
        theme::window_note(ui, &format!("- {}", line.text()));
    }
}

fn phone_status(ui: &mut Ui, status: &Status) {
    match status {
        Status::Waiting => theme::window_note(ui, &t!("calibration.phone.waiting")),
        Status::PageOpened => colored(ui, &t!("calibration.phone.opened"), theme::OK),
        Status::Receiving { received, total } => {
            let part = *received as f32 / (*total).max(1) as f32;
            ui.add(egui::ProgressBar::new(part).text(t!("calibration.phone.receiving", percent = (part * 100.0).round())));
        }
        Status::Failed(failure) => colored(ui, &failure.message(), theme::ERROR_TEXT),
        Status::Received { .. } | Status::Expired => {}
    }
}
