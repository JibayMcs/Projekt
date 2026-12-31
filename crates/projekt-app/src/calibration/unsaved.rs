//! Measurements that are in no file yet: none is ever replaced without being kept or abandoned on
//! purpose, and none is saved beside another project without the user being told.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::Ui;
use projekt_i18n::t;

use super::measurement::{self, SaveError};
use super::review::Review;
use super::{Calibration, Step};
use crate::phone_link::storage::ReceivedVideo;
use crate::screens::Screen;
use crate::theme;

/// Measurements in no file at once, the one shown included. Once this many are kept, no new
/// measure starts until one is saved or discarded. None is ever dropped to make room.
pub const MAX_UNSAVED: usize = 4;

impl Calibration {
    /// Whether closing Projekt would lose a measurement.
    pub fn unsaved(&self) -> bool {
        self.current_unsaved() || !self.kept.is_empty() || self.straighten.series_unsaved()
    }

    fn current_unsaved(&self) -> bool {
        self.review.is_some() && !self.saved
    }

    /// Measurements in no file: the one shown, those set aside, and those of a series going on.
    pub(super) fn unsaved_count(&self) -> usize {
        self.kept.len() + usize::from(self.current_unsaved()) + self.straighten.unsaved_count()
    }

    pub(super) fn unsaved_full(&self) -> bool {
        self.unsaved_count() >= MAX_UNSAVED
    }

    /// Whether a new measure may start. A series already going on is let finish: only its start
    /// is refused at the limit.
    pub(super) fn may_start_measure(&self) -> bool {
        self.straighten.is_series() || !self.unsaved_full()
    }

    /// A video from the phone: read now if a measure may start, else kept until one may.
    pub(super) fn receive_video(&mut self, ctx: &egui::Context, screens: &[Screen], video: ReceivedVideo) {
        if self.may_start_measure() {
            let path = video.path().to_path_buf();
            self.read_video(ctx, screens, path, Some(video));
        } else {
            // Kept, not read nor deleted: the file goes with the value once it is read.
            self.pending_videos.push(video);
        }
    }

    /// Reads the phone videos kept at the limit, once a measure may start again. Only while the
    /// window is open: nothing starts behind the user's back.
    pub(super) fn read_pending_video(&mut self, ctx: &egui::Context, screens: &[Screen]) {
        if self.pending_videos.is_empty() || !self.open || self.job.is_some() || self.projection.is_some() || !self.may_start_measure() {
            return;
        }
        let video = self.pending_videos.remove(0);
        let path = video.path().to_path_buf();
        self.read_video(ctx, screens, path, Some(video));
    }

    /// Asks before the measurement shown, which is in no file, is discarded on purpose.
    pub(super) fn ask_discard(&mut self) {
        self.discarding = self.review.as_ref().map(|r| r.measurement.clone());
        self.asked += 1;
    }

    pub(super) fn discard_question(&mut self, ctx: &egui::Context) {
        let Some(asked) = self.discarding.clone() else { return };
        // Only the measurement the question was asked about may go: another one taking its place
        // closes the question.
        if !self.current_unsaved() || !self.review.as_ref().is_some_and(|r| Arc::ptr_eq(&r.measurement, &asked)) {
            self.discarding = None;
            return;
        }
        let (mut discard, mut cancel) = (false, false);
        let shown = theme::Floating::dialog(("calibration-discard", self.asked), t!("calibration.unsaved.title")).show(ctx, |ui| {
            ui.add(egui::Label::new(t!("calibration.check.discard_message")).wrap());
            theme::window_actions(ui, |ui| {
                discard = ui.button(t!("calibration.check.discard")).clicked();
                cancel = ui.button(t!("calibration.cancel")).clicked();
            });
        });
        if discard {
            self.discarding = None;
            self.discard_shown();
        } else if cancel || shown.closed {
            self.discarding = None;
        }
    }

    /// Drops the measurement shown, which is in no file, then shows the next one set aside.
    pub(super) fn discard_shown(&mut self) {
        if !self.current_unsaved() {
            return;
        }
        self.review = None;
        self.name.clear();
        (self.saved, self.replace, self.message, self.failure) = (false, false, None, None);
        if self.kept.is_empty() {
            self.step = Step::Choose;
        } else {
            self.resume_kept();
        }
    }

    /// The project was replaced (new, opened): what was measured was for the previous one.
    pub fn project_replaced(&mut self) {
        self.generation += 1;
        self.end_series();
    }

    /// Ends a series of projectors: what it had measured is kept, to be saved one by one.
    pub(super) fn end_series(&mut self) {
        let (measurements, (project, generation)) = self.straighten.end_series();
        for measurement in measurements {
            let mut review = Review::new(measurement);
            (review.project, review.generation) = (project.clone(), generation);
            let name = self.free_name();
            self.kept.push((review, name));
        }
    }

    /// Opens the window on a measurement that is not in a file.
    pub fn show_unsaved(&mut self) {
        self.open = true;
        self.refresh_entries();
        // A series going on stays where it is: it holds its own measurements.
        if !self.straighten.series_unsaved() {
            self.resume_unsaved();
        }
    }

    pub(super) fn resume_unsaved(&mut self) {
        if !self.current_unsaved() {
            self.resume_kept();
        }
        self.step = Step::Check;
    }

    /// Shows the oldest measurement set aside; the current one takes its turn if it is not saved.
    fn resume_kept(&mut self) {
        if self.kept.is_empty() {
            return;
        }
        let (review, name) = self.kept.remove(0);
        if let Some(current) = self.review.replace(review)
            && !self.saved
        {
            self.kept.push((current, std::mem::take(&mut self.name)));
        }
        self.name = name;
        (self.saved, self.replace, self.message, self.failure) = (false, false, None, None);
    }

    /// Before another result takes the place of the current one. `read`: the new one comes from a
    /// file, the only case where the user may have abandoned the current one.
    pub(super) fn set_aside(&mut self, read: bool) {
        let abandoned = if read { self.abandoned.take() } else { None };
        let Some(current) = self.review.take() else { return };
        if !self.saved && !abandoned.is_some_and(|a| Arc::ptr_eq(&a, &current.measurement)) {
            self.kept.push((current, std::mem::take(&mut self.name)));
        }
    }

    /// A name already given to a measurement waiting to be saved.
    pub(super) fn kept_name(&self, name: &str) -> bool {
        self.kept.iter().any(|(_, kept)| kept.to_lowercase() == name.to_lowercase())
    }

    /// "View" of a saved measurement: asks first if the current one is in no file.
    pub(super) fn view(&mut self, ctx: &egui::Context, path: PathBuf) {
        if self.current_unsaved() {
            self.ask_view = Some(path);
            self.asked += 1;
        } else {
            self.read_entry(ctx, path);
        }
    }

    pub(super) fn view_question(&mut self, ctx: &egui::Context) {
        if self.ask_view.is_none() {
            return;
        }
        let (mut save, mut abandon, mut cancel) = (false, false, false);
        let shown = theme::Floating::dialog(("calibration-view-unsaved", self.asked), t!("calibration.unsaved.title")).show(ctx, |ui| {
            ui.add(egui::Label::new(t!("calibration.unsaved.view_message")).wrap());
            theme::window_actions(ui, |ui| {
                save = theme::button_primary(ui, true, &t!("calibration.check.save")).clicked();
                abandon = ui.button(t!("calibration.unsaved.abandon")).clicked();
                cancel = ui.button(t!("calibration.cancel")).clicked();
            });
        });
        if save {
            // The name is chosen there.
            (self.step, self.ask_view) = (Step::Check, None);
        } else if abandon && let Some(path) = self.ask_view.take() {
            // Dropped only once the other one is read.
            let current = self.review.as_ref().map(|r| r.measurement.clone());
            self.read_entry(ctx, path);
            self.abandoned = current;
        } else if cancel || shown.closed {
            self.ask_view = None;
        }
    }

    /// End of a saving whose measurement is no longer the one shown. False: it still is.
    pub(super) fn saved_aside(&mut self, answer: &Option<Result<PathBuf, SaveError>>) -> bool {
        let Some(written) = self.saving_of.take() else { return false };
        if self.review.as_ref().is_some_and(|r| Arc::ptr_eq(&r.measurement, &written)) {
            return false;
        }
        if matches!(answer, Some(Ok(_))) {
            self.kept.retain(|(r, _)| !Arc::ptr_eq(&r.measurement, &written));
            self.refresh_entries();
        }
        true
    }

    /// Name of the project the measurement shown was made for, if it is not the one open.
    pub(super) fn made_for_another(&self) -> Option<String> {
        let review = self.review.as_ref().filter(|_| !self.saved)?;
        let replaced = review.generation != self.generation && (review.project.is_none() || review.project != self.project);
        let elsewhere = review.project.as_deref().and_then(measurement::folder).is_some_and(|f| self.folder.as_ref() != Some(&f));
        (replaced || elsewhere).then(|| match review.project.as_deref().and_then(Path::file_name) {
            Some(name) => name.to_string_lossy().into_owned(),
            None => t!("dialog.unsaved.untitled"),
        })
    }

    /// In the check step: what must be known before saving, and the way to the other measurements.
    pub(super) fn unsaved_notes(&mut self, ui: &mut Ui) {
        if let Some(name) = self.made_for_another() {
            ui.add(egui::Label::new(egui::RichText::new(t!("calibration.unsaved.other_project", name = name)).color(theme::WARNING)).wrap());
        }
        if !self.kept.is_empty() {
            ui.add(egui::Label::new(egui::RichText::new(t!("calibration.unsaved.kept")).color(theme::WARNING)).wrap());
            if ui.button(t!("calibration.unsaved.resume")).clicked() {
                self.resume_kept();
            }
        }
    }

    /// A measure that has just succeeded, without the projection nor the camera.
    #[cfg(test)]
    pub fn measured_for_test(&mut self) {
        let mut review = Review::new(measurement::tests::sample(""));
        (review.project, review.generation) = (self.project.clone(), self.generation);
        self.show_result(review, false);
    }
}

/// Measurements set aside, with the name typed for each.
pub(super) type Kept = Vec<(Review, String)>;
