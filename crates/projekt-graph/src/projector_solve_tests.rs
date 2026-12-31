use super::*;

/// Deterministic numbers in -1..1.
struct Noise(u64);

impl Noise {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as f64 / (1u64 << 30) as f64 - 1.0
    }

    fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * (self.next() + 1.0) / 2.0
    }
}

const ASPECT: f64 = 16.0 / 9.0;

/// A building: a facade 12 wide and 8 high, with a balcony and a roof in relief.
const BUILDING: [Vec3; 10] = [
    [-6.0, 0.0, 0.0],
    [6.0, 0.0, 0.0],
    [6.0, 8.0, 0.0],
    [-6.0, 8.0, 0.0],
    [-2.0, 4.0, 1.5],
    [2.0, 4.0, 1.5],
    [0.0, 10.0, -3.0],
    [-3.0, 2.0, 0.4],
    [3.0, 6.0, -0.4],
    [4.0, 1.0, 2.5],
];
const FACADE: [Vec3; 6] = [[-6.0, 0.0, 0.0], [6.0, 0.0, 0.0], [6.0, 8.0, 0.0], [-6.0, 8.0, 0.0], [-2.0, 3.0, 0.0], [3.0, 5.5, 0.0]];

/// Projector in front of the building, a little aside, below its middle.
fn projector() -> CameraSettings {
    CameraSettings { azimuth: 18.0, elevation: -6.0, distance: 20.0, fov: 36.0, target_x: 0.5, target_y: 4.0, target_z: 0.0, roll: 1.5, ..Default::default() }
}

/// Pairs seen by `settings`, moved by up to `noise` pixels of a 1920 x 1080 image.
fn seen(settings: &CameraSettings, points: &[Vec3], noise: f64) -> Vec<AlignPair> {
    let mut n = Noise(7);
    points
        .iter()
        .map(|p| {
            let [u, v] = project(settings, ASPECT, *p).expect("in front of the projector");
            AlignPair { x: p[0], y: p[1], z: p[2], u: u + noise * n.next() / 1920.0, v: v + noise * n.next() / 1080.0 }
        })
        .collect()
}

fn eye(s: &CameraSettings) -> Vec3 {
    let (az, el, d) = (f64::from(s.azimuth).to_radians(), f64::from(s.elevation).to_radians(), f64::from(s.distance));
    [
        f64::from(s.target_x) + d * el.cos() * az.sin(),
        f64::from(s.target_y) + d * el.sin(),
        f64::from(s.target_z) + d * el.cos() * az.cos(),
    ]
}

fn gap(a: Vec3, b: Vec3) -> f64 {
    dot(sub(a, b), sub(a, b)).sqrt()
}

/// Largest distance in pixels between the images of `points` by two projectors.
fn worst(a: &CameraSettings, b: &CameraSettings, points: &[Vec3]) -> f64 {
    let at = |s: &CameraSettings, p: Vec3| project(s, ASPECT, p).expect("in front");
    points.iter().map(|p| ((at(a, *p)[0] - at(b, *p)[0]) * 1920.0).hypot((at(a, *p)[1] - at(b, *p)[1]) * 1080.0)).fold(0.0, f64::max)
}

#[test]
fn the_pairs_round_trip() {
    let pairs = seen(&projector(), &FACADE, 0.0);
    assert_eq!(parse_pairs(&write_pairs(&pairs)).unwrap(), pairs);
    assert!(parse_pairs(" ").unwrap().is_empty());
    assert_eq!(write_pairs(&[]), "");
    assert!(parse_pairs("[{").is_err());
    assert!(parse_pairs(r#"[{"x":1,"y":2,"z":3,"u":0.5}]"#).is_err(), "a position needs u and v");
    assert!(parse_pairs(&write_pairs(&vec![pairs[0]; MAX_PAIRS + 1])).is_err());
}

#[test]
fn a_projector_is_found_with_and_without_lens_shift() {
    for (shift_x, shift_y) in [(0.0, 0.0), (0.0, 0.5), (-0.15, 0.6), (0.2, -0.45)] {
        let truth = CameraSettings { shift_x, shift_y, ..projector() };
        let s = solve(&seen(&truth, &BUILDING, 0.0), &SolveOptions::default()).unwrap();
        assert!(s.valid && s.suspect.is_none() && s.errors.iter().all(|e| *e < 0.05), "{s:?}");
        assert!(gap(s.position, eye(&truth)) < 0.01, "{:?}", s.position);
        assert!(worst(&truth, &s.settings, &[[-9.0, -3.0, 6.0], [9.0, 12.0, -8.0]]) < 0.5, "exact away from the pairs too");
        assert!((s.settings.shift_x - shift_x).abs() < 1e-3 && (s.settings.shift_y - shift_y).abs() < 1e-3);
        assert!((s.settings.fov - truth.fov).abs() < 0.01);
    }
}

#[test]
fn a_known_focal_length_or_shift_needs_fewer_pairs() {
    let truth = CameraSettings { shift_y: 0.4, ..projector() };
    let points = [BUILDING[0], BUILDING[2], BUILDING[4], BUILDING[6], BUILDING[9]];
    let pairs = seen(&truth, &points, 0.0);
    let known_fov = SolveOptions { fov: Some(f64::from(truth.fov)), ..Default::default() };
    let known_shift = SolveOptions { shift: Some([0.0, f64::from(truth.shift_y)]), ..Default::default() };
    for (options, count) in [(known_fov, 5), (known_shift, 5), (SolveOptions { shift: known_shift.shift, ..known_fov }, 4)] {
        let s = solve(&pairs[..count], &options).unwrap();
        assert!(gap(s.position, eye(&truth)) < 0.01, "{options:?} {s:?}");
    }
    assert_eq!(solve(&pairs, &SolveOptions::default()), Err(SolveError::NotEnough { count: 5, needed: 6 }));
    assert_eq!(solve(&pairs[..4], &known_fov), Err(SolveError::NotEnough { count: 4, needed: 5 }));
    assert_eq!(solve(&pairs[..3], &known_shift), Err(SolveError::NotEnough { count: 3, needed: 4 }));
    // The same point pointed twice counts once.
    let twice = [pairs[0], pairs[1], pairs[2], pairs[2]];
    assert_eq!(solve(&twice, &known_shift), Err(SolveError::NotEnough { count: 3, needed: 4 }));
}

#[test]
fn a_flat_facade_needs_the_focal_length_or_the_shift() {
    let truth = CameraSettings { azimuth: 32.0, shift_y: 0.5, ..projector() };
    let pairs = seen(&truth, &FACADE, 0.0);
    assert_eq!(solve(&pairs, &SolveOptions::default()), Err(SolveError::FlatNeedsLock));
    for options in [
        SolveOptions { fov: Some(f64::from(truth.fov)), ..Default::default() },
        SolveOptions { shift: Some([0.0, 0.5]), ..Default::default() },
    ] {
        let s = solve(&pairs, &options).unwrap();
        assert!(s.valid && gap(s.position, eye(&truth)) < 0.05, "{s:?}");
    }
    // Its four corners are enough with the shift.
    let s = solve(&pairs[..4], &SolveOptions { shift: Some([0.0, 0.5]), ..Default::default() }).unwrap();
    assert!(gap(s.position, eye(&truth)) < 0.05, "{s:?}");
}

#[test]
fn a_facade_seen_face_on_cannot_tell_the_focal_length_from_the_distance() {
    let truth = CameraSettings { azimuth: 0.0, elevation: 0.0, roll: 0.0, ..projector() };
    let pairs = seen(&truth, &FACADE, 0.0);
    let free = SolveOptions { shift: Some([0.0; 2]), ..Default::default() };
    assert_eq!(solve(&pairs, &free), Err(SolveError::Undetermined));
    let s = solve(&pairs, &SolveOptions { fov: Some(36.0), ..free }).unwrap();
    assert!(gap(s.position, eye(&truth)) < 0.05, "{s:?}");
}

#[test]
fn one_pixel_of_noise_moves_the_projector_a_little() {
    let truth = CameraSettings { shift_y: 0.5, ..projector() };
    let s = solve(&seen(&truth, &BUILDING, 1.0), &SolveOptions::default()).unwrap();
    assert!(s.valid && s.mean_error < 1.0 && s.suspect.is_none(), "{s:?}");
    assert!(gap(s.position, eye(&truth)) < 0.5, "{:?} {:?}", s.position, eye(&truth));
    assert!(worst(&truth, &s.settings, &BUILDING) < 2.0);
}

#[test]
fn a_wrong_pair_is_pointed_out() {
    let truth = CameraSettings { shift_y: 0.3, ..projector() };
    for wrong in [0, 4, 6, 9] {
        for offset in [0.02, 0.2] {
            let mut pairs = seen(&truth, &BUILDING, 0.5);
            pairs[wrong].u += offset;
            match solve(&pairs, &SolveOptions::default()) {
                Ok(s) => assert!(s.suspect == Some(wrong) && s.mean_error > 1.0, "{wrong} {offset} {s:?}"),
                // So wrong that the best fit is not a projector.
                Err(e) => assert_eq!(e, SolveError::WrongPair(wrong), "{offset}"),
            }
        }
    }
}

#[test]
fn unusable_pairs_are_refused_with_a_reason() {
    let fixed = SolveOptions { fov: Some(36.0), shift: Some([0.0; 2]), ..Default::default() };
    let pair = |x: f64, y: f64, z: f64, u: f64, v: f64| AlignPair { x, y, z, u, v };
    assert_eq!(solve(&[], &fixed), Err(SolveError::NotEnough { count: 0, needed: 4 }));
    let line: Vec<Vec3> = (0..6).map(|i| [f64::from(i) * 2.0 - 5.0, f64::from(i), 0.0]).collect();
    assert_eq!(solve(&seen(&projector(), &line, 0.3), &fixed), Err(SolveError::AlignedPoints));
    let mut same = seen(&projector(), &BUILDING, 0.0);
    same.iter_mut().for_each(|p| (p.u, p.v) = (0.4, 0.6));
    assert_eq!(solve(&same, &fixed), Err(SolveError::AlignedPositions));
    let mut row = seen(&projector(), &BUILDING, 0.0);
    row.iter_mut().for_each(|p| p.v = 0.3);
    assert_eq!(solve(&row, &fixed), Err(SolveError::AlignedPositions));
    let bad = [pair(f64::NAN, 0.0, 0.0, 0.0, 0.0), pair(1.0, 0.0, 0.0, 1.0, 0.0), pair(0.0, 1.0, 0.0, 0.0, 1.0), pair(1.0, 1.0, 0.0, 1.0, 1.0)];
    assert_eq!(solve(&bad, &fixed), Err(SolveError::InvalidValue));
    assert_eq!(solve(&seen(&projector(), &BUILDING, 0.0), &SolveOptions { height: 0.0, ..fixed }), Err(SolveError::InvalidValue));
    // Every refusal has its own text.
    let all = [
        SolveError::NotEnough { count: 1, needed: 4 },
        SolveError::InvalidValue,
        SolveError::AlignedPoints,
        SolveError::AlignedPositions,
        SolveError::FlatNeedsLock,
        SolveError::Undetermined,
        SolveError::Ambiguous,
        SolveError::Behind,
        SolveError::OutOfRange,
        SolveError::NoFit,
        SolveError::WrongPair(2),
    ];
    let mut texts: Vec<String> = all.iter().map(ToString::to_string).collect();
    texts.sort();
    texts.dedup();
    assert!(texts.len() == all.len() && texts.iter().all(|t| !t.starts_with("engine.")), "{texts:?}");
}

#[test]
fn a_scene_behind_the_projector_or_a_mirrored_image_is_refused() {
    let truth = CameraSettings { shift_y: 0.3, ..projector() };
    let front = seen(&truth, &BUILDING, 0.3);
    let mirrored: Vec<AlignPair> = front.iter().map(|p| AlignPair { u: 1.0 - p.u, ..*p }).collect();
    assert_eq!(solve(&mirrored, &SolveOptions::default()), Err(SolveError::Behind));
    // The projection of points behind the lens: turned upside down around the axis of the lens.
    let axis = [0.5, 0.5 + 0.3];
    let behind: Vec<AlignPair> = front.iter().map(|p| AlignPair { u: 2.0 * axis[0] - p.u, v: 2.0 * axis[1] - p.v, x: -p.x, z: -p.z, y: 8.0 - p.y }).collect();
    assert_eq!(solve(&behind, &SolveOptions::default()), Err(SolveError::Behind));
}

#[test]
fn pairs_that_fit_nothing_are_never_valid() {
    let mut n = Noise(3);
    for _ in 0..20 {
        let pairs: Vec<AlignPair> =
            (0..9).map(|_| AlignPair { x: 5.0 * n.next(), y: 5.0 * n.next(), z: 5.0 * n.next(), u: n.range(0.0, 1.0), v: n.range(0.0, 1.0) }).collect();
        if let Ok(s) = solve(&pairs, &SolveOptions::default()) {
            assert!(!s.valid && s.mean_error > 5.0, "{s:?}");
        }
    }
}

/// Many projectors all around, straight above and below included, near and far, with any
/// orientation, units and origin: every pose is found and expressed exactly.
#[test]
fn projectors_all_around_are_found() {
    let mut n = Noise(11);
    let (mut refused, mut total) = (0, 0);
    for i in 0..150 {
        let shift = if i % 3 == 0 { [0.0, 0.0] } else { [n.range(-0.3, 0.3), n.range(-0.65, 0.65)] };
        let fov = n.range(12.0, 60.0);
        let unit = [1.0, 0.01, 100.0][i % 3];
        let elevation = match i % 5 {
            0 => 90.0,
            1 => -90.0,
            _ => n.range(-89.9, 89.9),
        };
        let origin = [n.next() * 5.0 * unit, n.next() * 5.0 * unit, n.next() * 5.0 * unit];
        let truth = CameraSettings {
            azimuth: n.range(-180.0, 180.0) as f32,
            elevation: elevation as f32,
            // The whole building fills about the height of the image.
            distance: (unit * n.range(0.7, 1.2) * 7.0 / (fov / 2.0).to_radians().tan() + unit * 3.0) as f32,
            fov: fov as f32,
            target_x: origin[0] as f32,
            target_y: (origin[1] + 4.0 * unit) as f32,
            target_z: origin[2] as f32,
            roll: n.range(-180.0, 180.0) as f32,
            shift_x: shift[0] as f32,
            shift_y: shift[1] as f32,
        };
        let points: Vec<Vec3> = BUILDING.iter().map(|p| std::array::from_fn(|k| p[k] * unit + origin[k])).collect();
        let pairs = seen(&truth, &points, 0.0);
        total += 1;
        match solve(&pairs, &SolveOptions::default()) {
            Ok(s) => {
                assert!(s.errors.iter().all(|e| *e < 0.5), "{i} {truth:?} {s:?}");
                assert!(gap(s.position, eye(&truth)) < 0.01 * f64::from(truth.distance), "{i} {truth:?} {s:?}");
            }
            Err(SolveError::Undetermined) => refused += 1,
            Err(e) => panic!("{i} {truth:?} {e:?}"),
        }
    }
    assert!(refused * 5 < total, "{refused} of {total} refused");
}

#[test]
fn a_point_not_placed_or_set_aside_keeps_its_number_and_does_not_count() {
    let point = |x: f64, place: Option<[f64; 2]>, off: bool| AlignPoint { model: [x, 0.5, -2.0], place, off };
    let points = vec![point(1.0, None, false), point(2.0, Some([0.25, 0.5]), true), point(3.0, Some([0.75, 0.125]), false)];
    let text = write_points(&points);
    assert_eq!(parse_points(&text).unwrap(), points);
    assert_eq!(text, r#"[{"x":1.0,"y":0.5,"z":-2.0},{"x":2.0,"y":0.5,"z":-2.0,"u":0.25,"v":0.5,"off":true},{"x":3.0,"y":0.5,"z":-2.0,"u":0.75,"v":0.125}]"#);
    let (pairs, numbers) = active_pairs(&points);
    assert_eq!((pairs.len(), pairs[0].x, numbers.as_slice()), (1, 3.0, [2].as_slice()));
    assert_eq!(parse_pairs(&text).unwrap(), pairs);
    assert_eq!(SolveError::WrongPair(0).renumbered(&numbers), SolveError::WrongPair(2));
}
