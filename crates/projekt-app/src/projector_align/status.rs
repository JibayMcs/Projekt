//! What the alignment is worth while it is being made: points still needed, error, suspect point.
//! The projector is found off the interface thread (a wrong pair takes some 40 ms to name).

use egui::Color32;
use projekt_graph::projector_solve::{AlignPair, AlignPoint, Solution, SolveError, SolveOptions, active_pairs, distinct, solve};

use super::scene::Latest;
use crate::theme;

type Question = (Vec<AlignPair>, SolveOptions);

/// The projector found for the points of a node.
#[derive(Debug, Clone)]
pub struct Status {
    /// Points to place before there is anything to compute.
    pub missing: usize,
    pub result: Option<Result<Solution, SolveError>>,
    options: SolveOptions,
    /// Index in the list of the points of each pair solved.
    numbers: Vec<usize>,
}

/// Finds the projector again when the points or the settings change.
pub struct Solver {
    worker: Latest<Question, (Question, Result<Solution, SolveError>)>,
    asked: Option<Question>,
    solved: Option<(Question, Result<Solution, SolveError>)>,
}

impl Default for Solver {
    fn default() -> Self {
        let work = |q: Question| {
            let result = solve(&q.0, &q.1);
            (q, result)
        };
        Self { worker: Latest::new(work), asked: None, solved: None }
    }
}

impl Solver {
    /// The state of these points. During a gesture, the result is that of a moment ago; it is
    /// never the one of another set of points.
    pub fn status(&mut self, points: &[AlignPoint], options: SolveOptions) -> Status {
        while let Some(answer) = self.worker.poll() {
            self.solved = Some(answer);
        }
        let (pairs, numbers) = active_pairs(points);
        let missing = options.min_pairs().saturating_sub(distinct(&pairs));
        let mut status = Status { missing, result: None, options, numbers };
        if missing > 0 {
            return status;
        }
        let model = |p: &AlignPair| (p.x, p.y, p.z);
        if let Some(((of, o), result)) = &self.solved
            && *o == options
            && of.iter().map(model).eq(pairs.iter().map(model))
        {
            status.result = Some(result.clone());
        }
        let question = (pairs, options);
        if self.asked.as_ref() != Some(&question) {
            self.worker.ask_only(question.clone());
            self.asked = Some(question);
        }
        status
    }

    /// True while the last result is not that of the last points.
    pub fn is_busy(&self) -> bool {
        self.worker.is_busy()
    }
}

impl Status {
    pub fn solution(&self) -> Option<&Solution> {
        self.result.as_ref()?.as_ref().ok()
    }

    pub fn aspect(&self) -> f64 {
        self.options.width / self.options.height
    }

    /// Error in pixels of the point `i` of the list.
    pub fn error(&self, i: usize) -> Option<f64> {
        let k = self.numbers.iter().position(|n| *n == i)?;
        self.solution()?.errors.get(k).copied()
    }

    /// Index in the list of the point that contradicts the others.
    pub fn suspect(&self) -> Option<usize> {
        let k = match self.result.as_ref()? {
            Ok(s) => s.suspect?,
            Err(SolveError::WrongPair(k)) => *k,
            Err(_) => return None,
        };
        self.numbers.get(k).copied()
    }

    /// The state in a few lines, each with its color.
    pub fn lines(&self) -> Vec<(String, Color32)> {
        if self.missing > 0 {
            let text = if self.missing == 1 { projekt_i18n::t!("projector_align.missing_one") } else { projekt_i18n::t!("projector_align.missing", count = self.missing) };
            return vec![(text, theme::ACCENT)];
        }
        let mut lines = Vec::new();
        match &self.result {
            None => lines.push((projekt_i18n::t!("projector_align.computing"), theme::TEXT_SOFT)),
            Some(Err(e)) => lines.push((e.renumbered(&self.numbers).to_string(), theme::WARNING)),
            Some(Ok(s)) => {
                let error = format!("{:.1}", s.mean_error);
                if s.valid {
                    lines.push((projekt_i18n::t!("projector_align.mean_error", error = error), theme::OK));
                } else {
                    let tolerance = format!("{:.1}", self.options.tolerance);
                    lines.push((projekt_i18n::t!("projector_align.mean_error_high", error = error, tolerance = tolerance), theme::WARNING));
                }
                if let Some(i) = self.suspect() {
                    lines.push((projekt_i18n::t!("projector_align.suspect", point = i + 1), theme::WARNING));
                }
            }
        }
        lines
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use projekt_graph::camera::CameraSettings;
    use projekt_graph::projector_solve::project;

    /// The corners of a cube of side 2, seen by a projector.
    pub fn cube(projector: &CameraSettings, aspect: f64) -> Vec<AlignPoint> {
        (0..8)
            .map(|k| {
                let model = [0, 1, 2].map(|b| if k >> b & 1 == 0 { -1.0 } else { 1.0 });
                AlignPoint { model, place: project(projector, aspect, model), off: false }
            })
            .collect()
    }

    /// The status once the computation asked is over.
    pub fn settled(solver: &mut Solver, points: &[AlignPoint], options: SolveOptions) -> Status {
        solver.status(points, options);
        while solver.is_busy() {
            std::thread::sleep(std::time::Duration::from_millis(1));
            solver.status(points, options);
        }
        solver.status(points, options)
    }

    fn projector() -> CameraSettings {
        CameraSettings { azimuth: 25.0, elevation: 12.0, distance: 6.0, fov: 35.0, ..Default::default() }
    }

    #[test]
    fn the_missing_points_are_counted_until_there_are_enough() {
        let (mut solver, options) = (Solver::default(), SolveOptions::default());
        let mut points = cube(&projector(), 16.0 / 9.0);
        assert_eq!(solver.status(&[], options).missing, 6);
        points[0].place = None;
        points[1].off = true;
        points[2].off = true;
        assert_eq!(solver.status(&points, options).missing, 1);
        let known = SolveOptions { shift: Some([0.0; 2]), ..options };
        let s = settled(&mut solver, &points, known);
        assert_eq!(s.missing, 0);
        assert!(s.solution().unwrap().mean_error < 0.01);
        assert_eq!((s.error(0), s.error(1)), (None, None));
        assert!(s.error(3).is_some());
    }

    #[test]
    fn the_suspect_is_named_by_its_number_in_the_list() {
        let (mut solver, options) = (Solver::default(), SolveOptions::default());
        let mut points = cube(&projector(), 16.0 / 9.0);
        points.insert(0, AlignPoint { model: [9.0; 3], place: None, off: false });
        points[6].place.as_mut().unwrap()[0] += 0.03;
        let s = settled(&mut solver, &points, options);
        assert_eq!(s.suspect(), Some(6), "{:?}", s.result);
        assert!(s.lines().iter().any(|(t, c)| t.contains('7') && *c == theme::WARNING), "{:?}", s.lines());
        // Set aside: the others agree.
        points[6].off = true;
        let s = settled(&mut solver, &points, options);
        assert_eq!(s.suspect(), None);
        assert!(s.solution().unwrap().valid);
    }

    #[test]
    fn a_result_is_never_shown_for_other_points() {
        let (mut solver, options) = (Solver::default(), SolveOptions::default());
        let mut points = cube(&projector(), 16.0 / 9.0);
        settled(&mut solver, &points, options);
        points[3].place.as_mut().unwrap()[0] += 0.001;
        assert!(solver.status(&points, options).result.is_some(), "moved: the last result meanwhile");
        points.remove(3);
        assert!(solver.status(&points, options).result.is_none(), "another set");
    }
}
