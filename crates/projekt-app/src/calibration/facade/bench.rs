//! A simulated facade, flat or curved, with its projector and its camera, measured with the real
//! patterns and the real decoder. For the tests only.

use projekt_graph::structured_light::{CameraMap, DecodeOptions, Decoder, GrayFrame, Pattern, PatternSettings};

use super::convert::Point;
use crate::calibration::measurement::{Measurement, Photo};

type Vec3 = [f64; 3];

fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn unit(a: Vec3) -> Vec3 {
    a.map(|v| v / dot(a, a).sqrt())
}

/// A camera, or a projector. In meters: x to the right, y down, z towards the street.
#[derive(Debug, Clone, Copy)]
pub struct Lens {
    pub eye: Vec3,
    /// Point of the wall it looks at.
    pub target: [f64; 2],
    /// Focal length over the width of the image.
    pub focal: f64,
    pub size: [u32; 2],
}

impl Lens {
    fn axes(&self) -> [Vec3; 3] {
        let forward = unit([self.target[0] - self.eye[0], self.target[1] - self.eye[1], -self.eye[2]]);
        let right = unit(cross(forward, [0.0, 1.0, 0.0]));
        [right, cross(right, forward), forward]
    }

    /// Pixel where a point of the scene is seen.
    pub fn project(&self, p: Vec3) -> Point {
        let [right, down, forward] = self.axes();
        let d = [0, 1, 2].map(|k| p[k] - self.eye[k]);
        let scale = self.focal * f64::from(self.size[0]) / dot(d, forward);
        [f64::from(self.size[0]) / 2.0 + scale * dot(d, right), f64::from(self.size[1]) / 2.0 + scale * dot(d, down)]
    }

    fn ray(&self, [x, y]: Point) -> Vec3 {
        let [right, down, forward] = self.axes();
        let scale = self.focal * f64::from(self.size[0]);
        let (a, b) = ((x - f64::from(self.size[0]) / 2.0) / scale, (y - f64::from(self.size[1]) / 2.0) / scale);
        [0, 1, 2].map(|k| forward[k] + a * right[k] + b * down[k])
    }
}

/// `[left, top, right, bottom]` on the wall.
pub type Opening = [f64; 4];

/// Dark windows, a door, and a light panel: what is worth a surface, in reading order.
pub const OPENINGS: [Opening; 6] = [
    [-2.9, -1.7, -2.0, -0.4],
    [-1.2, -1.7, -0.3, -0.4],
    [0.6, -1.7, 1.5, -0.4],
    [2.1, -1.75, 3.1, -0.9],
    [-2.8, 0.3, -1.9, 1.5],
    [0.9, 0.2, 1.8, 1.9],
];
const LEVELS: [f64; 6] = [0.01, 0.01, 0.01, 1.0, 0.01, 0.22];
/// A round window: not to be proposed.
const ROUND: [f64; 3] = [-0.4, 0.8, 0.42];

#[derive(Debug, Clone, Copy)]
pub struct Site {
    /// Depth lost at a distance x of the middle: `bend * x * x`.
    pub bend: f64,
    pub camera: Lens,
    pub projector: Lens,
}

impl Site {
    pub fn new(bend: f64) -> Self {
        Self {
            bend,
            camera: Lens { eye: [-1.4, 0.5, 8.0], target: [0.05, 0.0], focal: 0.95, size: [640, 480] },
            projector: Lens { eye: [1.6, 0.9, 7.0], target: [0.0, 0.0], focal: 0.92, size: [1280, 720] },
        }
    }

    /// The same projector, pushed and turned.
    pub fn projector_moved(mut self) -> Self {
        self.projector.eye = [0.9, 0.6, 7.3];
        self.projector.target = [0.15, 0.08];
        self
    }

    pub fn camera_moved(mut self) -> Self {
        self.camera.eye = [-0.6, 0.2, 8.4];
        self.camera.target = [-0.1, 0.05];
        self
    }

    pub fn wall(&self, x: f64, y: f64) -> Vec3 {
        [x, y, -self.bend * x * x]
    }

    pub fn seen(&self, x: f64, y: f64) -> Point {
        self.camera.project(self.wall(x, y))
    }

    pub fn lit(&self, x: f64, y: f64) -> Point {
        self.projector.project(self.wall(x, y))
    }

    fn hit(&self, from: Vec3, d: Vec3) -> [f64; 2] {
        // z(t) + bend * x(t)^2 = 0, first crossing.
        let a = self.bend * d[0] * d[0];
        let b = d[2] + 2.0 * self.bend * from[0] * d[0];
        let c = from[2] + self.bend * from[0] * from[0];
        let t = if a < 1e-12 { -c / b } else { 2.0 * c / (-b + (b * b - 4.0 * a * c).max(0.0).sqrt()) };
        [from[0] + t * d[0], from[1] + t * d[1]]
    }

    /// Part of the light the wall sends back.
    fn paint([x, y]: [f64; 2]) -> f64 {
        if let Some(i) = OPENINGS.iter().position(|o| (o[0]..o[2]).contains(&x) && (o[1]..o[3]).contains(&y)) {
            return LEVELS[i];
        }
        if (x - ROUND[0]).hypot(y - ROUND[1]) < ROUND[2] {
            return 0.05;
        }
        let row = (y / 0.12).floor();
        let along = x / 0.3 + 0.5 * row.rem_euclid(2.0);
        let mortar = (y / 0.12).rem_euclid(1.0) < 0.12 || along.rem_euclid(1.0) < 0.05;
        if mortar { 0.6 } else { 0.7 }
    }

    /// What the assistant would measure.
    pub fn measure(&self, name: &str, created: u64) -> Measurement {
        const PARTS: [Point; 4] = [[0.25, 0.25], [0.75, 0.25], [0.25, 0.75], [0.75, 0.75]];
        let settings = PatternSettings { width: self.projector.size[0], height: self.projector.size[1], ..Default::default() };
        let [w, h] = self.camera.size.map(|s| s as usize);
        let samples: Vec<([u32; 2], f64)> = (0..w * h)
            .flat_map(|i| PARTS.map(|p| [(i % w) as f64 + p[0], (i / w) as f64 + p[1]]))
            .map(|pixel| {
                let place = self.hit(self.camera.eye, self.camera.ray(pixel));
                let [u, v] = self.lit(place[0], place[1]);
                let inside = u >= 0.0 && v >= 0.0 && u < f64::from(settings.width) && v < f64::from(settings.height);
                (if inside { [u as u32, v as u32] } else { [u32::MAX; 2] }, Self::paint(place))
            })
            .collect();
        let mut random = 99u64;
        let mut film = |pattern: Pattern| -> Vec<u8> {
            let level = |(at, paint): &([u32; 2], f64)| paint * if at[0] != u32::MAX && pattern.is_lit(&settings, at[0], at[1]) { 230.0 } else { 14.0 };
            let pixel = |four: &[([u32; 2], f64)]| {
                random = random.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                let noise = (random >> 40) as f64 / (1u64 << 24) as f64 * 3.0;
                (6.0 + noise + four.iter().map(level).sum::<f64>() / 4.0) as u8
            };
            samples.chunks_exact(4).map(pixel).collect()
        };
        let sequence = settings.sequence();
        let mut decoder = Decoder::new(&settings, &DecodeOptions::default(), [w, h]).unwrap();
        for step in settings.measured_steps() {
            decoder.push(step, GrayFrame { width: w, height: h, pixels: &film(sequence[step]) }).unwrap();
        }
        let map: CameraMap = decoder.finish().unwrap();
        let rgb = film(Pattern::White).iter().flat_map(|v| [*v, (f64::from(*v) * 0.94) as u8, (f64::from(*v) * 0.84) as u8]).collect();
        Measurement { name: name.into(), created, output: "PROJECTOR".into(), map, photo: Photo { width: w, height: h, rgb } }
    }
}

pub fn corners(o: Opening) -> [[f64; 2]; 4] {
    [[o[0], o[1]], [o[2], o[1]], [o[2], o[3]], [o[0], o[3]]]
}
