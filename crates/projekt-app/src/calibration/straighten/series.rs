//! Several projectors measured one after the other from the same place of the camera, then the
//! first one again: if the camera moved meanwhile, the two measurements of it differ.
//!
//! The assistant does each measure as usual. The series chooses the screen, keeps the others
//! black, and collects the results.

use std::path::{Path, PathBuf};

use egui::{Color32, RichText};
use projekt_graph::camera_warp::{MAX_PROJECTORS, camera_motion};
use projekt_i18n::t;

use super::super::measurement::{self, Measurement, SaveError};
use super::super::phone::Phone;
use super::super::projection::{Purpose, Stop};
use super::super::review::Review;
use super::super::{Calibration, Failure, Job, Source, Step};
use super::blackout::Blackout;
use crate::screens::Screen;
use crate::theme;

/// Largest move of the camera accepted, in camera pixels: the limit of a single measure.
const MAX_MOTION: f64 = 0.75;

#[derive(Default)]
pub struct Series {
    /// Names of the screens, in the order they are measured.
    targets: Vec<String>,
    results: Vec<Measurement>,
    /// Project open when the first of them was measured, and how many times it had been replaced.
    origin: (Option<PathBuf>, u32),
    blackout: Option<Blackout>,
    /// To be projected once the other screens are black.
    waiting: Option<Purpose>,
    /// Files being written, with the move that was measured.
    saving: Option<(Job<Result<Vec<PathBuf>, String>>, f64)>,
}

impl Series {
    pub fn new(targets: Vec<String>) -> Self {
        Self { targets, ..Default::default() }
    }

    /// Screen to measure now. After the last one, the first one again.
    fn target(&self) -> &str {
        self.targets.get(self.results.len()).or(self.targets.first()).map_or("", String::as_str)
    }

    fn is_control(&self) -> bool {
        self.results.len() == self.targets.len()
    }

    /// Whether a projection is about to start, or its screens are kept black.
    pub fn is_covering(&self) -> bool {
        self.blackout.is_some() || self.waiting.is_some()
    }

    pub(super) fn unsaved(&self) -> bool {
        !self.results.is_empty()
    }

    pub(super) fn count(&self) -> usize {
        self.results.len()
    }

    pub(super) fn into_unsaved(self) -> (Vec<Measurement>, (Option<PathBuf>, u32)) {
        (self.results, self.origin)
    }

    pub fn uncover(&mut self) {
        (self.blackout, self.waiting) = (None, None);
    }
}

/// Screens a series starts with: all but the one of the user.
pub fn usual_targets(screens: &[Screen]) -> Vec<bool> {
    let main = screens.iter().position(|s| s.main).unwrap_or(0);
    (0..screens.len()).map(|i| i != main && i <= MAX_PROJECTORS).collect()
}

/// Files the measurements under names no other one has.
fn save(folder: &Path, mut measurements: Vec<Measurement>) -> Result<Vec<PathBuf>, String> {
    let mut paths: Vec<PathBuf> = Vec::new();
    let mut set = 1;
    for measurement in &mut measurements {
        loop {
            measurement.name = t!("calibration_warp.series.name", set = set, output = measurement.output);
            match measurement::save(folder, measurement, false) {
                Ok(path) => break paths.push(path),
                Err(SaveError::Exists) if set < 10_000 => set += 1,
                Err(SaveError::Failed(e)) => return Err(t!("calibration.error.save", e = e)),
                Err(_) => return Err(t!("calibration.error.name")),
            }
        }
    }
    Ok(paths)
}

impl Calibration {
    /// Whether a sequence may be projected now. During a series, the other projectors are covered
    /// first and the projection starts by itself afterwards.
    pub(in super::super) fn others_are_black(&mut self, purpose: Purpose, screens: &[Screen]) -> bool {
        let Some(series) = &mut self.straighten.series else { return true };
        let index_of = |name: &str| screens.iter().position(|s| s.name == name);
        let Some(index) = index_of(series.target()) else {
            // Never on another screen.
            series.uncover();
            self.stopped = Some(Stop::ScreenLost);
            return false;
        };
        self.screen = Some(index);
        if !matches!(purpose, Purpose::Film | Purpose::Measure) || series.blackout.as_ref().is_some_and(Blackout::is_ready) {
            return true;
        }
        let missing = series.targets.iter().any(|name| index_of(name).is_none());
        if missing {
            self.stopped = Some(Stop::ScreenLost);
            return false;
        }
        (self.failure, self.stopped) = (None, None);
        series.waiting = Some(purpose);
        false
    }

    /// Follows the series: the black windows, the next projection, the files.
    pub(in super::super) fn follow_series(&mut self, ctx: &egui::Context, screens: &[Screen]) {
        if self.step == Step::Choose {
            self.end_series();
        }
        let Some(series) = &mut self.straighten.series else { return };
        if let Some(index) = screens.iter().position(|s| s.name == series.target()) {
            self.screen = Some(index);
        }
        if series.waiting.is_some() && series.blackout.is_none() {
            let others = (0..screens.len()).filter(|i| screens[*i].name != series.target() && series.targets.contains(&screens[*i].name));
            series.blackout = Some(Blackout::new(ctx, screens, others));
        }
        if let Some(blackout) = &mut series.blackout {
            if let Some(why) = blackout.show(ctx) {
                self.stop(why);
                return;
            }
            if blackout.is_ready()
                && let Some(purpose) = series.waiting.take()
            {
                self.project(ctx, purpose, screens);
            } else if series.waiting.is_none() && self.projection.is_none() {
                // The projection is over, whatever ended it.
                series.uncover();
            }
        }
        let Some(series) = &mut self.straighten.series else { return };
        if let Some((answer, motion)) = series.saving.as_ref().and_then(|(job, motion)| Some((job.poll()?, *motion))) {
            series.saving = None;
            match answer {
                Some(Ok(paths)) => {
                    // Filed: nothing to set aside when the window closes.
                    series.results.clear();
                    self.refresh_entries();
                    self.close();
                    self.open_straighten(&paths);
                    self.straighten.control = Some((paths, motion));
                }
                Some(Err(e)) => self.failure = Some(Failure::Source(e)),
                None => self.failure = Some(Failure::Source(t!("calibration.error.crashed"))),
            }
        }
    }

    /// Takes the result of a measure for the series, or gives it back without one.
    pub(in super::super) fn series_result(&mut self, ctx: &egui::Context, review: Review) -> Option<Review> {
        let Some(series) = &mut self.straighten.series else { return Some(review) };
        let origin = (review.project, review.generation);
        let measurement = std::sync::Arc::unwrap_or_clone(review.measurement);
        series.uncover();
        if series.is_control() {
            let motion = camera_motion(&series.results[0].map, &measurement.map);
            match motion {
                Some(motion) if motion <= MAX_MOTION => {
                    // The open project changed under the series: not written beside it unasked.
                    let made_in = series.origin.0.as_deref().and_then(measurement::folder);
                    if made_in.is_some_and(|f| self.folder.as_ref() != Some(&f)) {
                        self.end_series();
                        self.resume_unsaved();
                        return None;
                    }
                    let (Some(folder), results) = (self.folder.clone(), series.results.clone()) else {
                        self.failure = Some(Failure::Source(t!("calibration_warp.error.no_project")));
                        return None;
                    };
                    match Job::start(ctx, move |_| save(&folder, results)) {
                        Ok(job) => series.saving = Some((job, motion)),
                        Err(e) => self.failure = Some(Failure::Source(e)),
                    }
                }
                motion => {
                    // Nothing tells which of them are right: all of them again.
                    series.results.clear();
                    self.failure = Some(Failure::Source(match motion {
                        Some(motion) => t!("calibration_warp.series.moved", pixels = format!("{motion:.1}")),
                        None => t!("calibration_warp.series.not_compared"),
                    }));
                    self.next_video(ctx);
                }
            }
            return None;
        }
        if series.results.is_empty() {
            series.origin = origin;
        }
        series.results.push(measurement);
        if self.source == Source::Camera {
            // Nobody has to touch anything: straight to the next one.
            series.waiting = Some(Purpose::Measure);
            ctx.request_repaint();
        }
        self.next_video(ctx);
        None
    }

    /// The page of the phone takes one video only: a new code is needed.
    fn next_video(&mut self, ctx: &egui::Context) {
        if self.source == Source::Phone {
            self.step = Step::Frame;
            if let Some(phone) = self.phone.as_mut().filter(|p| !p.usable()) {
                Phone::renew(phone, ctx);
            }
        }
    }

    /// Where the series is, above the step.
    pub(in super::super) fn series_banner(&mut self, ui: &mut egui::Ui) {
        let Some(series) = &self.straighten.series else { return };
        let text = if series.saving.is_some() {
            t!("calibration_warp.series.saving")
        } else if series.is_control() {
            t!("calibration_warp.series.control", name = series.target())
        } else {
            t!("calibration_warp.series.progress", n = series.results.len() + 1, total = series.targets.len(), name = series.target())
        };
        let line = |ui: &mut egui::Ui, text: String, color: Color32| ui.add(egui::Label::new(RichText::new(text).color(color)).wrap());
        ui.add_space(theme::SPACE_S);
        line(ui, text, theme::TEXT_HEADER);
        if self.step == Step::Frame {
            theme::window_note(ui, &t!("calibration_warp.series.frame"));
        }
    }
}
