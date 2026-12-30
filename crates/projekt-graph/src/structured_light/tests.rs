//! Simulated captures: a projector and a camera look at a wall `z = shape(x)`, in metres.

use super::*;

/// Deterministic numbers in -1..1.
struct Noise(u64);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 40) as f32 / (1u64 << 23) as f32 - 1.0
    }

    /// Roughly normal, of standard deviation 1.
    fn normal(&mut self) -> f32 {
        (self.next() + self.next() + self.next()) * 1.0
    }
}

type Shape = fn(f64) -> f64;

/// Flat wall seen at an angle.
const WALL: Shape = |x| 3.0 + 0.35 * x;
/// Outer corner of two walls, on the axis of the projector.
const CORNER: Shape = |x| 2.8 + 0.6 * x.abs();
/// Curved wall.
const CURVE: Shape = |x| 3.2 - 0.3 * x * x;

#[derive(Clone)]
struct Scene {
    settings: PatternSettings,
    size: [usize; 2],
    shape: Shape,
    /// Rotation of the camera around its axis, in degrees.
    roll: f64,
    /// Levels given by the ambient light and by the projector on a white wall.
    ambient: f32,
    light: f32,
    /// Radius of the blur, in camera pixels.
    blur: usize,
    noise: f32,
    /// Part of the image hidden from the projector (a rectangle: left, top, right, bottom).
    hidden: [f64; 4],
}

impl Scene {
    fn new(shape: Shape) -> Self {
        Self {
            settings: PatternSettings { width: 640, height: 400, min_stripe: 8, step_seconds: 0.4 },
            size: [320, 240],
            shape,
            roll: 0.0,
            ambient: 40.0,
            light: 130.0,
            blur: 1,
            noise: 2.0,
            hidden: [0.0; 4],
        }
    }

    /// Projector position lit at a camera position.
    fn truth(&self, x: f64, y: f64) -> Option<[f64; 2]> {
        let [w, h] = self.size.map(|s| s as f64);
        if (self.hidden[0]..self.hidden[2]).contains(&(x / w)) && (self.hidden[1]..self.hidden[3]).contains(&(y / h)) {
            return None;
        }
        // Camera on the right of the projector, turned towards the wall.
        let (eye, focal) = ([0.9, 0.15, 0.1], 1.15 * w.max(h));
        let (a, b) = ((x - w / 2.0) / focal, (y - h / 2.0) / focal);
        let (sin, cos) = self.roll.to_radians().sin_cos();
        let (a, b) = (a * cos - b * sin, a * sin + b * cos);
        let (sin, cos) = 0.3f64.sin_cos();
        let ray = [a * cos - sin, b - 0.04, a * sin + cos];
        let gap = |t: f64| eye[2] + t * ray[2] - (self.shape)(eye[0] + t * ray[0]);
        let mut near = 0.0;
        while gap(near + 0.1) < 0.0 {
            near += 0.1;
            if near > 12.0 {
                return None;
            }
        }
        let mut far = near + 0.1;
        for _ in 0..30 {
            let middle = (near + far) / 2.0;
            if gap(middle) < 0.0 { near = middle } else { far = middle }
        }
        let point = [0, 1, 2].map(|k| eye[k] + near * ray[k]);
        let [pw, ph] = [f64::from(self.settings.width), f64::from(self.settings.height)];
        let u = pw / 2.0 + 1.3 * pw * point[0] / point[2];
        let v = ph / 2.0 + 1.3 * pw * point[1] / point[2];
        ((0.0..pw).contains(&u) && (0.0..ph).contains(&v)).then_some([u, v])
    }

    fn truths(&self) -> Vec<Option<[f64; 2]>> {
        let [w, h] = self.size;
        (0..w * h).map(|i| self.truth((i % w) as f64 + 0.5, (i / w) as f64 + 0.5)).collect()
    }
}

/// The camera in front of the scene.
struct Studio {
    scene: Scene,
    sequence: Vec<Pattern>,
    /// Projector pixels seen by the parts of each camera pixel.
    places: Vec<Option<[u32; 2]>>,
    noise: Noise,
}

/// Parts of a camera pixel, across and down.
const FINE: usize = 3;

impl Studio {
    fn new(scene: Scene) -> Self {
        let [w, h] = scene.size;
        let places: Vec<Option<[u32; 2]>> = (0..w * h * FINE * FINE)
            .map(|i| {
                let (pixel, part) = (i / (FINE * FINE), i % (FINE * FINE));
                let offset = |k: usize| (k as f64 + 0.5) / FINE as f64;
                let place = scene.truth((pixel % w) as f64 + offset(part % FINE), (pixel / w) as f64 + offset(part / FINE));
                place.map(|p| p.map(|c| c as u32))
            })
            .collect();
        Self { sequence: scene.settings.sequence(), scene, places, noise: Noise(11) }
    }

    /// The light received for a step, without noise nor exposure.
    fn light(&self, step: usize) -> Vec<f32> {
        let scene = &self.scene;
        let [w, h] = scene.size;
        let lit = |p: &Option<[u32; 2]>| p.is_some_and(|p| self.sequence[step].is_lit(&scene.settings, p[0], p[1]));
        let pixels = self.places.chunks_exact(FINE * FINE).enumerate().map(|(i, places)| {
            // Uneven wall and uneven ambient light.
            let (x, y) = ((i % w) as f32 / w as f32, (i / w) as f32 / h as f32);
            let paint = 0.85 + 0.15 * (x * 9.0).sin() * (y * 7.0).cos();
            let part = places.iter().filter(|p| lit(p)).count() as f32 / (FINE * FINE) as f32;
            paint * (scene.ambient * (0.7 + 0.6 * y) + scene.light * part)
        });
        let mut image = pixels.collect();
        blur(&mut image, scene.size, scene.blur);
        image
    }

    /// A frame: light, moved by some pixels, times the exposure, plus noise.
    fn expose(&mut self, light: impl Fn(usize) -> f32, exposure: f32) -> Vec<u8> {
        let sigma = self.scene.noise;
        let noise = &mut self.noise;
        (0..self.scene.size[0] * self.scene.size[1]).map(|i| (light(i) * exposure + sigma * noise.normal() + 0.5) as u8).collect()
    }

    /// Decodes two frames per step, without the video. `shift` moves the view and `exposure`
    /// changes with the step.
    fn decode(mut self, options: &DecodeOptions, shift: impl Fn(usize) -> f32, exposure: impl Fn(usize) -> f32) -> Result<CameraMap, Refusal> {
        let [width, height] = self.scene.size;
        let mut decoder = Decoder::new(&self.scene.settings, options, self.scene.size)?;
        for step in 0..self.sequence.len() {
            let image = self.light(step);
            for _ in 0..2 {
                let pixels = self.expose(|i| moved(&image, width, i, shift(step)), exposure(step));
                decoder.push(step, GrayFrame { width, height, pixels: &pixels })?;
            }
        }
        decoder.finish()
    }

    fn map(self) -> Result<CameraMap, Refusal> {
        self.decode(&DecodeOptions::default(), |_| 0.0, |_| 1.0)
    }
}

fn blur(image: &mut Vec<f32>, [w, h]: [usize; 2], radius: usize) {
    for (count, stride, lines, pitch) in [(w, 1, h, w), (h, w, w, 1)] {
        let source = image.clone();
        for line in 0..lines {
            for i in 0..count {
                let range = i.saturating_sub(radius)..(i + radius + 1).min(count);
                let n = range.len() as f32;
                image[line * pitch + i * stride] = range.map(|j| source[line * pitch + j * stride]).sum::<f32>() / n;
            }
        }
    }
}

/// Level seen `shift` pixels to the right.
fn moved(image: &[f32], width: usize, i: usize, shift: f32) -> f32 {
    let column = ((i % width) as f32 + shift).clamp(0.0, width as f32 - 1.001);
    let (row, left, part) = (i / width * width, column as usize, column.fract());
    image[row + left] * (1.0 - part) + image[row + left + 1] * part
}

/// Errors of a map, in projector pixels.
#[derive(Debug)]
struct Errors {
    mean: f64,
    /// 95th percentile and largest.
    p95: f64,
    max: f64,
    rms: f64,
    /// Reliable pixels over those really lit.
    coverage: f64,
}

fn errors(map: &CameraMap, scene: &Scene) -> Errors {
    let mut gaps = Vec::new();
    let mut lit = 0;
    for (i, truth) in scene.truths().iter().enumerate() {
        lit += usize::from(truth.is_some());
        if let Some(p) = map.get(i % map.width, i / map.width) {
            let gap = truth.map_or(f64::INFINITY, |t| (f64::from(p[0]) - t[0]).hypot(f64::from(p[1]) - t[1]));
            // The edge pixels are half lit: their centre may be just outside.
            if gap.is_finite() || !beside_lit(scene, i) {
                gaps.push(gap);
            }
        }
    }
    gaps.sort_by(f64::total_cmp);
    let n = gaps.len() as f64;
    Errors {
        mean: gaps.iter().sum::<f64>() / n,
        p95: gaps[(0.95 * n) as usize],
        max: gaps[gaps.len() - 1],
        rms: (gaps.iter().map(|g| g * g).sum::<f64>() / n).sqrt(),
        coverage: n / lit as f64,
    }
}

fn beside_lit(scene: &Scene, i: usize) -> bool {
    let (x, y) = ((i % scene.size[0]) as f64 + 0.5, (i / scene.size[0]) as f64 + 0.5);
    let reach = scene.blur as f64 + 1.0;
    [-reach, 0.0, reach].iter().any(|dx| [-reach, 0.0, reach].iter().any(|dy| scene.truth(x + dx, y + dy).is_some()))
}

/// A camera that films the sequence with its own clock.
struct Filming {
    /// Time of the first image of the sequence, on the clock of the camera.
    start: f64,
    /// Seconds of the camera per second of the projection.
    speed: f64,
    /// Mean time between frames, and part of it that varies at random.
    interval: f64,
    jitter: f64,
    /// Time of the end of the video.
    end: f64,
    /// Automatic exposure: follows the light with a delay.
    automatic: bool,
    /// Part of the video removed afterwards.
    cut: std::ops::Range<f64>,
    /// Markers not projected.
    no_markers: bool,
}

impl Filming {
    fn of(scene: &Scene) -> Self {
        let start = 1.37;
        Self {
            start,
            speed: 1.0008,
            interval: 1.0 / 24.0,
            jitter: 0.6,
            end: start + scene.settings.duration() + 0.9,
            automatic: false,
            cut: 0.0..0.0,
            no_markers: false,
        }
    }

    /// The frames, with their times.
    fn film(&self, studio: &mut Studio) -> Vec<(f64, Vec<u8>)> {
        let step = studio.scene.settings.step_seconds * self.speed;
        let steps: Vec<Vec<f32>> = (0..studio.sequence.len()).map(|step| studio.light(step)).collect();
        let marker = steps.len() - MARKER.len();
        let black = steps[0].clone();
        let at = |time: f64| -> &[f32] {
            let i = ((time - self.start) / step).floor();
            if i < 0.0 || i >= steps.len() as f64 {
                return &black;
            }
            let i = i as usize;
            if self.no_markers && (i < MARKER.len() || i >= marker) { &black } else { &steps[i] }
        };
        let mut random = Noise(5);
        let (mut time, mut frames, mut exposure) = (0.0, Vec::new(), 1.0f32);
        while time < self.end {
            // The shutter stays open during most of the frame: it may see two images.
            let open = 0.8 * self.interval;
            let (first, second) = (at(time), at(time + open));
            let change = self.start + ((time + open - self.start) / step).floor() * step;
            let part = ((change - time) / open).clamp(0.0, 1.0) as f32;
            if self.automatic {
                let mean = first.iter().sum::<f32>() / first.len() as f32;
                let wanted = (75.0 / mean).clamp(0.4, 2.2);
                exposure += (wanted - exposure) * (self.interval / 0.25) as f32;
            }
            let mixed = |i: usize| if std::ptr::eq(first, second) { first[i] } else { first[i] * part + second[i] * (1.0 - part) };
            let pixels = studio.expose(mixed, exposure);
            if !self.cut.contains(&time) {
                let shown = if time >= self.cut.end { time - (self.cut.end - self.cut.start) } else { time };
                frames.push((shown, pixels));
            }
            time += self.interval * (1.0 + self.jitter * f64::from(random.next()));
        }
        frames
    }
}

fn read(scene: &Scene, frames: &[(f64, Vec<u8>)]) -> Result<CameraMap, Refusal> {
    decode_video(&scene.settings, &DecodeOptions::default(), || frames.iter().map(|(t, p)| (*t, scene.size, p)))
}

/// Small images, for the tests that film the whole sequence.
fn small() -> Scene {
    let settings = PatternSettings { width: 640, height: 400, min_stripe: 16, step_seconds: 0.4 };
    Scene { settings, size: [160, 120], ..Scene::new(WALL) }
}

#[test]
fn the_sequence_covers_any_resolution() {
    for (width, height, min_stripe) in [(1920, 1080, 8), (1280, 800, 2), (3840, 2160, 12), (1081, 1919, 6), (16, 16, 4)] {
        let s = PatternSettings { width, height, min_stripe, ..Default::default() };
        s.validate().unwrap();
        let list = s.sequence();
        let [columns, rows] = s.bits();
        assert_eq!(list.len(), 2 * MARKER.len() + 2 + 2 * (columns + rows) as usize + 4);
        assert_eq!(list[8..10], [Pattern::White, Pattern::Black]);
        // Each cell has its own code, and its neighbour differs by one bit.
        let code = |x: u32| (0..columns).fold(0, |c, bit| c | u32::from(Pattern::Columns { bit, inverse: false }.is_lit(&s, x, 0)) << bit);
        let codes: Vec<u32> = (0..s.cells()[0]).map(|i| code(i * s.cell())).collect();
        assert!(codes.windows(2).all(|c| (c[0] ^ c[1]).count_ones() == 1));
        assert_eq!(codes.iter().collect::<std::collections::HashSet<_>>().len(), codes.len());
        // No inner stripe is thinner than asked.
        let row = &Pattern::Columns { bit: 0, inverse: false }.render(&s)[..width as usize];
        let runs: Vec<usize> = row.chunk_by(|a, b| a == b).map(<[u8]>::len).collect();
        assert!(runs[1..runs.len() - 1].iter().all(|r| *r as u32 == 2 * s.cell()), "{runs:?}");
    }
    let s = PatternSettings::default();
    assert_eq!(s.pattern_at(-0.1), None);
    assert_eq!(s.pattern_at(0.5), Some(Pattern::White));
    assert_eq!(s.pattern_at(s.duration() + 0.01), None);
    for wrong in [
        PatternSettings { width: 0, ..s },
        PatternSettings { height: 20_000, ..s },
        PatternSettings { min_stripe: 1, ..s },
        PatternSettings { min_stripe: 500, ..s },
        PatternSettings { step_seconds: f64::NAN, ..s },
    ] {
        assert_eq!(wrong.validate(), Err(Refusal::InvalidSettings));
        assert!(wrong.sequence().is_empty());
    }
}

#[test]
fn a_wall_a_corner_and_a_curve_are_measured() {
    for shape in [WALL, CORNER, CURVE] {
        let scene = Scene::new(shape);
        let map = Studio::new(scene.clone()).map().unwrap();
        let e = errors(&map, &scene);
        eprintln!("{e:?} {:?}", map.stats);
        assert!(e.mean < 1.0 && e.p95 < 2.5 && e.max < 12.0, "{e:?}");
        assert!(e.coverage > 0.9, "{e:?}");
        // The error announced is the right order of magnitude.
        assert!((0.4..3.0).contains(&(map.stats.estimated_error / e.rms)), "{e:?} {:?}", map.stats);
    }
}

#[test]
fn a_turned_camera_reads_the_same_positions() {
    for roll in [90.0, 180.0, 37.0] {
        let scene = Scene { roll, size: if roll == 90.0 { [240, 320] } else { [320, 240] }, ..Scene::new(CORNER) };
        let map = Studio::new(scene.clone()).map().unwrap();
        let e = errors(&map, &scene);
        assert!(e.mean < 1.0 && e.coverage > 0.9, "{roll} {e:?}");
    }
}

#[test]
fn noise_blur_and_ambient_light_do_not_give_wrong_positions() {
    let base = Scene::new(CURVE);
    for (name, scene) in [
        ("noise", Scene { noise: 6.0, ..base.clone() }),
        ("blur", Scene { blur: 2, ..base.clone() }),
        ("ambient", Scene { ambient: 110.0, light: 60.0, ..base.clone() }),
    ] {
        let map = Studio::new(scene.clone()).map().unwrap();
        let e = errors(&map, &scene);
        eprintln!("{name} {e:?} {:?}", map.stats);
        assert!(e.mean < 1.6 && e.p95 < 4.0 && e.coverage > 0.8, "{name} {e:?}");
    }
}

#[test]
fn hidden_and_unlit_pixels_are_not_measured() {
    let scene = Scene { hidden: [0.35, 0.3, 0.55, 0.6], ..Scene::new(WALL) };
    let map = Studio::new(scene.clone()).map().unwrap();
    let e = errors(&map, &scene);
    assert!(e.max.is_finite() && e.mean < 1.0, "no position away from the light: {e:?}");
    assert_eq!(map.state(144, 108), PixelState::Unlit);
    assert_eq!(map.get(144, 108), None);
    assert_eq!(map.locate([144.0, 108.0]), Err(Refusal::NotMeasured));
    assert!(map.stats.projector_coverage < 0.95 && map.stats.image_coverage < 0.95);
}

#[test]
fn a_changing_exposure_does_not_matter() {
    // Strong ambient light: comparing the levels directly would read the exposure, not the image.
    let scene = Scene { ambient: 90.0, light: 60.0, ..Scene::new(CORNER) };
    let exposure = |step: usize| [1.0, 0.7, 1.25, 0.85, 1.1][step % 5];
    let map = Studio::new(scene.clone()).decode(&DecodeOptions::default(), |_| 0.0, exposure).unwrap();
    let e = errors(&map, &scene);
    assert!(e.mean < 1.2 && e.coverage > 0.85, "{e:?} {:?}", map.stats);
}

#[test]
fn a_moved_camera_is_refused() {
    let scene = Scene::new(WALL);
    let steps = scene.settings.sequence().len();
    let options = DecodeOptions::default();
    let moved_from = |from: usize, by: f32| Studio::new(scene.clone()).decode(&options, |s| if s >= from { by } else { 0.0 }, |_| 1.0);
    for (from, by) in [(steps / 2, 1.5), (steps / 2, 4.0), (steps / 4, 2.0), (steps - 16, 3.0)] {
        let refused = moved_from(from, by);
        let Err(Refusal::CameraMoved { pixels }) = refused else { panic!("{from} {by} {:?}", refused.map(|m| m.stats)) };
        assert!((0.5 * f64::from(by)..1.6 * f64::from(by)).contains(&pixels), "{by} {pixels}");
    }
    let still = moved_from(0, 0.0).unwrap();
    assert!(still.stats.motion < 0.2, "{:?}", still.stats);
}

#[test]
fn a_camera_shaken_for_a_moment_gives_no_wrong_position() {
    // Back in place at the end: the control images see nothing.
    let scene = Scene::new(WALL);
    let shaken = |steps: std::ops::Range<usize>, by: f32| {
        Studio::new(scene.clone()).decode(&DecodeOptions::default(), |s| if steps.contains(&s) { by } else { 0.0 }, |_| 1.0)
    };
    for by in [6.0, 12.0] {
        assert_eq!(shaken(18..22, by).map(|m| m.stats), Err(Refusal::Incoherent));
    }
    for (steps, by) in [(12..14, 6.0), (14..18, 3.0), (19..20, 6.0), (28..32, 6.0)] {
        let map = shaken(steps.clone(), by).unwrap();
        let e = errors(&map, &scene);
        assert!(e.p95 < 2.0 && e.max < 10.0 && e.coverage > 0.85, "{steps:?} {by} {e:?}");
    }
}

#[test]
fn two_walls_at_different_depths_are_measured() {
    let scene = Scene::new(|x| if x < 0.2 { 3.0 } else { 2.5 });
    let map = Studio::new(scene.clone()).map().unwrap();
    let e = errors(&map, &scene);
    assert!(e.p95 < 2.0 && e.coverage > 0.85, "{e:?} {:?}", map.stats);
}

#[test]
fn a_bad_light_is_refused() {
    let scene = |ambient, light| Scene { ambient, light, ..Scene::new(WALL) };
    assert_eq!(Studio::new(scene(60.0, 2.0)).map().map(|m| m.stats), Err(Refusal::TooDark));
    assert_eq!(Studio::new(scene(60.0, 400.0)).map().map(|m| m.stats), Err(Refusal::Overexposed));
    // Stripes narrower than the blur.
    let mut fine = Scene { blur: 5, ..Scene::new(WALL) };
    fine.settings.min_stripe = 4;
    assert_eq!(Studio::new(fine).map().map(|m| m.stats), Err(Refusal::StripesTooFine));
}

#[test]
fn an_unsynchronized_video_is_cut_into_its_steps() {
    let scene = small();
    for (interval, automatic) in [(1.0 / 24.0, false), (1.0 / 30.0, true), (1.0 / 12.0, false)] {
        let mut studio = Studio::new(scene.clone());
        let filming = Filming { interval, automatic, ..Filming::of(&scene) };
        let frames = filming.film(&mut studio);
        let mut scan = VideoScan::new(&scene.settings).unwrap();
        for (time, pixels) in &frames {
            scan.push(*time, GrayFrame { width: 160, height: 120, pixels }).unwrap();
        }
        let plan = scan.finish().unwrap();
        assert!((plan.start - filming.start).abs() < 0.08, "{} {}", plan.start, filming.start);
        // Every frame chosen shows one image only, the right one.
        let step = scene.settings.step_seconds * filming.speed;
        for planned in &plan.frames {
            let time = frames[planned.frame].0;
            for t in [time, time + 0.8 * interval] {
                assert_eq!(((t - filming.start) / step) as usize, planned.step, "{planned:?} {interval} {automatic}");
            }
        }
        let map = read(&scene, &frames).unwrap();
        let e = errors(&map, &scene);
        assert!(e.mean < 2.0 && e.coverage > 0.85, "{interval} {automatic} {e:?}");
    }
}

#[test]
fn an_incomplete_video_is_refused() {
    let scene = small();
    let film = |filming: Filming| filming.film(&mut Studio::new(scene.clone()));
    let refused = |frames: &[(f64, Vec<u8>)]| read(&scene, frames).map(|m| m.stats).unwrap_err();
    let whole = film(Filming::of(&scene));
    let duration = scene.settings.duration();

    let end = whole.partition_point(|f| f.0 < 1.37 + 0.7 * duration);
    assert_eq!(refused(&whole[..end]), Refusal::EndMissing);
    assert_eq!(refused(&whole[end / 2..]), Refusal::StartMissing);
    assert_eq!(refused(&whole[end / 2..end]), Refusal::MarkerNotFound);
    assert_eq!(refused(&film(Filming { no_markers: true, ..Filming::of(&scene) })), Refusal::MarkerNotFound);
    // Removed in the middle: one step, or several.
    for length in [0.4, 0.8, 3.0] {
        let cut = film(Filming { cut: 8.1..8.1 + length, ..Filming::of(&scene) });
        assert!(matches!(refused(&cut), Refusal::Interrupted { .. } | Refusal::MissingFrames { .. }), "{length} {:?}", refused(&cut));
    }
    // The camera stopped for a while, or kept showing the same image.
    let mut stopped = whole.clone();
    stopped.retain(|f| !(8.0..9.0).contains(&f.0));
    assert!(matches!(refused(&stopped), Refusal::Interrupted { .. } | Refusal::MissingFrames { .. }));
    let mut frozen = whole.clone();
    let from = frozen.partition_point(|f| f.0 < 8.0);
    let image = frozen[from].1.clone();
    frozen.iter_mut().filter(|f| (8.0..9.2).contains(&f.0)).for_each(|f| f.1.clone_from(&image));
    assert!(matches!(refused(&frozen), Refusal::Interrupted { .. } | Refusal::MissingFrames { .. }));
    // Nothing on the wall at all.
    let still: Vec<_> = whole.iter().map(|f| (f.0, whole[0].1.clone())).collect();
    assert_eq!(refused(&still), Refusal::NothingSeen);
    assert_eq!(refused(&[]), Refusal::NothingSeen);
}

#[test]
fn malformed_frames_are_refused() {
    let settings = PatternSettings::default();
    let pixels = [0u8; 32 * 20];
    let frame = |width, height| GrayFrame { width, height, pixels: &pixels };
    let mut scan = VideoScan::new(&settings).unwrap();
    scan.push(1.0, frame(32, 20)).unwrap();
    assert_eq!(scan.push(1.1, frame(20, 32)), Err(Refusal::SizeChanged));
    assert_eq!(scan.push(1.1, frame(32, 21)), Err(Refusal::InvalidFrame));
    assert_eq!(scan.push(0.9, frame(32, 20)), Err(Refusal::InvalidTimes));
    assert_eq!(scan.push(f64::NAN, frame(32, 20)), Err(Refusal::InvalidTimes));
    let mut decoder = Decoder::new(&settings, &DecodeOptions::default(), [32, 20]).unwrap();
    assert_eq!(decoder.push(10, frame(32, 20)), Err(Refusal::MissingFrames { step: 8 }));
    assert_eq!(decoder.finish(), Err(Refusal::MissingFrames { step: 8 }));
}

#[test]
fn the_memory_does_not_grow_with_the_video() {
    // A 4K video, as long as accepted.
    let settings = PatternSettings { width: 3840, height: 2160, min_stripe: 8, step_seconds: 0.4 };
    let mut decoder = Decoder::new(&settings, &DecodeOptions::default(), [3840, 2160]).unwrap();
    let before = decoder.memory_bytes();
    assert!(before < 230 << 20, "{before}");
    let image = vec![90u8; 3840 * 2160];
    for step in [8, 8, 9, 10] {
        decoder.push(step, GrayFrame { width: 3840, height: 2160, pixels: &image }).unwrap();
    }
    assert!(decoder.memory_bytes() < before + (1 << 20));

    let mut scan = VideoScan::new(&settings).unwrap();
    for i in 0..VideoScan::MAX_FRAMES {
        scan.push(i as f64, GrayFrame { width: 3840, height: 2160, pixels: &image }).unwrap();
    }
    assert_eq!(scan.push(1e9, GrayFrame { width: 3840, height: 2160, pixels: &image }), Err(Refusal::TooLong));
    assert!(scan.memory_bytes() < 64 << 20, "{}", scan.memory_bytes());
}

#[test]
fn the_inverse_map_finds_the_camera_pixel() {
    let scene = Scene::new(CURVE);
    let map = Studio::new(scene.clone()).map().unwrap();
    let inverse = map.inverse();
    let (mut worst, mut count, mut sum) = (0.0f64, 0, 0.0);
    for (i, truth) in scene.truths().iter().enumerate() {
        let (x, y) = ((i % 320) as f64 + 0.5, (i / 320) as f64 + 0.5);
        if let Some(p) = truth.and_then(|t| inverse.locate(t)) {
            let gap = (p[0] - x).hypot(p[1] - y);
            worst = worst.max(gap);
            sum += gap;
            count += 1;
        }
    }
    assert!(count > 40_000 && sum / f64::from(count) < 0.6 && worst < 6.0, "{count} {} {worst}", sum / f64::from(count));
    assert_eq!(inverse.locate([-1.0, 5.0]), None);
    assert_eq!(inverse.get(9999, 0), None);
}

#[test]
fn points_and_polygons_of_the_photo_are_converted() {
    let scene = Scene { hidden: [0.4, 0.3, 0.55, 0.6], ..Scene::new(WALL) };
    let map = Studio::new(scene.clone()).map().unwrap();
    // Without the window: the hidden part follows the same wall.
    let wall = Scene { hidden: [0.0; 4], ..scene };
    let close = |p: [f64; 2], camera: [f64; 2], limit: f64| {
        let t = wall.truth(camera[0], camera[1]).unwrap();
        assert!((p[0] - t[0]).hypot(p[1] - t[1]) < limit, "{camera:?} {p:?} {t:?}");
    };
    close(map.locate([90.25, 120.75]).unwrap(), [90.25, 120.75], 2.0);
    let around = [[80.0, 50.0], [220.0, 55.0], [215.0, 180.0], [85.0, 175.0]];
    for (p, c) in map.locate_polygon(&around).unwrap().iter().zip(around) {
        close(*p, c, 2.0);
    }
    // One corner inside the window: deduced from the wall.
    let corner = [[80.0, 50.0], [145.0, 55.0], [140.0, 80.0], [85.0, 175.0]];
    assert_eq!(map.locate(corner[2]), Err(Refusal::NotMeasured));
    for (p, c) in map.locate_polygon(&corner).unwrap().iter().zip(corner) {
        close(*p, c, 3.0);
    }
    // Entirely inside the window, or outside the image.
    let window = [[135.0, 80.0], [168.0, 80.0], [168.0, 135.0], [135.0, 135.0]];
    assert_eq!(map.locate_polygon(&window), Err(Refusal::NotMeasured));
    assert_eq!(map.homography(&window), Err(Refusal::NotMeasured));
    assert_eq!(map.locate([-3.0, 10.0]), Err(Refusal::NotMeasured));
    assert_eq!(map.locate([f64::NAN, 10.0]), Err(Refusal::InvalidRegion));
    assert_eq!(map.locate_polygon(&around[..2]), Err(Refusal::InvalidRegion));
    assert_eq!(map.homography(&[[5.0, 5.0], [50.0, 50.0], [90.0, 90.0]]), Err(Refusal::InvalidRegion));
}

#[test]
fn a_homography_resists_wrong_pixels_and_refuses_a_corner() {
    let region = [[80.0, 50.0], [240.0, 55.0], [240.0, 180.0], [80.0, 175.0]];
    let scene = Scene::new(WALL);
    let mut map = Studio::new(scene.clone()).map().unwrap();
    // A quarter of the region reads something else.
    for i in 0..map.positions_mut().len() {
        if i % 320 < 115 {
            let p = &mut map.positions_mut()[i];
            *p = [p[1] * 0.5 + 30.0, p[0] * 0.3];
        }
    }
    let h = map.homography(&region).unwrap();
    assert!((0.7..0.85).contains(&h.inliers) && h.coverage > 0.95 && h.error < 1.5, "{h:?}");
    for c in region {
        let (p, t) = (h.apply(c).unwrap(), scene.truth(c[0], c[1]).unwrap());
        assert!((p[0] - t[0]).hypot(p[1] - t[1]) < 1.0, "{c:?} {p:?} {t:?}");
    }
    let corner = Studio::new(Scene::new(CORNER)).map().unwrap();
    assert_eq!(corner.homography(&region), Err(Refusal::NotFlat));
}

#[test]
fn every_refusal_is_explained() {
    for refusal in [
        Refusal::MarkerNotFound,
        Refusal::Interrupted { step: None },
        Refusal::Interrupted { step: Some(3) },
        Refusal::MissingFrames { step: 3 },
        Refusal::CameraMoved { pixels: 2.34 },
        Refusal::TooLong,
    ] {
        let text = refusal.to_string();
        assert!(text.len() > 20 && !text.contains("structured_light") && !text.contains('{'), "{text}");
    }
    assert!(Refusal::MissingFrames { step: 3 }.to_string().contains('4'));
}

fn hd(shape: Shape) -> Scene {
    Scene { settings: PatternSettings::default(), size: [1920, 1080], ..Scene::new(shape) }
}

/// Figures of `docs/dev/td/calibrage-camera.md`:
/// `cargo test --release -p projekt-graph structured_light::tests::measure -- --ignored --nocapture`
#[test]
#[ignore = "measurement, slow without optimization"]
fn measure_errors() {
    let cases = [
        ("wall", hd(WALL)),
        ("corner", hd(CORNER)),
        ("curve", hd(CURVE)),
        ("wall, 4 px stripes", Scene { settings: PatternSettings { min_stripe: 4, ..Default::default() }, ..hd(WALL) }),
        ("wall, 16 px stripes", Scene { settings: PatternSettings { min_stripe: 16, ..Default::default() }, ..hd(WALL) }),
        ("curve, noise 6", Scene { noise: 6.0, ..hd(CURVE) }),
        ("curve, blur 7 px", Scene { blur: 3, ..hd(CURVE) }),
        ("curve, ambient 110, light 60", Scene { ambient: 110.0, light: 60.0, ..hd(CURVE) }),
        ("corner, camera turned 90", Scene { roll: 90.0, size: [1080, 1920], ..hd(CORNER) }),
        ("wall, 1280x720 camera", Scene { size: [1280, 720], ..hd(WALL) }),
    ];
    let measured = |name: &str, scene: Scene| {
        let duration = scene.settings.duration();
        match Studio::new(scene.clone()).map() {
            Ok(map) => println!("{name}: {duration:.1} s, {:.3?}, {:.3?}", errors(&map, &scene), map.stats),
            Err(e) => println!("{name}: {duration:.1} s, {e:?}"),
        }
    };
    std::thread::scope(|scope| {
        for (name, scene) in cases {
            scope.spawn(move || measured(name, scene));
        }
    });
}

/// Time and memory of a 4K camera.
#[test]
#[ignore = "measurement, slow without optimization"]
fn measure_4k() {
    let scene = Scene { size: [3840, 2160], ..hd(CURVE) };
    let mut studio = Studio::new(scene.clone());
    let mut decoder = Decoder::new(&scene.settings, &DecodeOptions::default(), scene.size).unwrap();
    let mut spent = std::time::Duration::ZERO;
    for step in 0..studio.sequence.len() {
        let image = studio.light(step);
        for _ in 0..2 {
            let pixels = studio.expose(|i| image[i], 1.0);
            let start = std::time::Instant::now();
            decoder.push(step, GrayFrame { width: 3840, height: 2160, pixels: &pixels }).unwrap();
            spent += start.elapsed();
        }
    }
    let memory = decoder.memory_bytes();
    let start = std::time::Instant::now();
    let map = decoder.finish().unwrap();
    println!("4K: frames {spent:.2?}, end {:.2?}, {} MB, {:.3?} {:.3?}", start.elapsed(), memory >> 20, errors(&map, &scene), map.stats);
}
