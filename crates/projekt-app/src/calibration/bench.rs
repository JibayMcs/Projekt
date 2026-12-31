//! A simulated wall, projector and camera, for the tests and for the interface tests: nothing
//! here is used in a normal launch.

use std::sync::{Arc, Mutex};

use projekt_graph::structured_light::PatternSettings;
use projekt_video::camera::{self, FormatOption, PixelFormat};

use super::projection::{Slide, Stage};

/// Name of the simulated camera.
pub const CAMERA: &str = "Simulated camera";

/// The camera sees all the projected image, a little from the side, on a brick wall.
#[derive(Debug, Clone, Copy)]
pub struct Scene {
    pub camera: [u32; 2],
}

impl Scene {
    /// Point of the projected image (0 to 1) seen at a point of the camera image (0 to 1).
    pub fn projected(x: f64, y: f64) -> [f64; 2] {
        let depth = 1.0 + 0.08 * x + 0.05 * y;
        [(1.25 * x + 0.06 * y - 0.14) / depth, (0.05 * x + 1.22 * y - 0.13) / depth]
    }

    /// What the camera sees, in gray levels.
    pub fn film(&self, slide: Slide, settings: &PatternSettings) -> Vec<u8> {
        const SAMPLES: [[f64; 2]; 4] = [[0.25, 0.25], [0.75, 0.25], [0.25, 0.75], [0.75, 0.75]];
        let [w, h] = self.camera;
        let mut image = Vec::with_capacity((w * h) as usize);
        for y in 0..h {
            for x in 0..w {
                let mut light = 0.0;
                for [dx, dy] in SAMPLES {
                    let [u, v] = Self::projected((f64::from(x) + dx) / f64::from(w), (f64::from(y) + dy) / f64::from(h));
                    if (0.0..1.0).contains(&u) && (0.0..1.0).contains(&v) {
                        let at = [u * f64::from(settings.width), v * f64::from(settings.height)].map(|p| p as u32);
                        light += f64::from(slide.level(settings, at[0], at[1])) / 255.0 / SAMPLES.len() as f64;
                    }
                }
                let row = y * 12 / h;
                let mortar = (y * 12 % h) < h / 10 || ((x * 10 + (row % 2) * w / 2) % w) < w / 14;
                let paint = if mortar { 0.75 } else { 1.0 };
                image.push((18.0 + paint * (12.0 + 165.0 * light)) as u8);
            }
        }
        image
    }
}

/// Adds the simulated camera, which films what is on `stage`.
pub fn install(name: &str, scene: Scene, fps: f32, stage: Arc<Stage>) {
    let format = FormatOption { format: PixelFormat::Nv12, width: scene.camera[0], height: scene.camera[1], rates: vec![fps] };
    let last: Mutex<Option<(Slide, PatternSettings, Vec<u8>)>> = Mutex::new(None);
    camera::add_virtual_device(
        name,
        vec![format],
        Arc::new(move |_, _| {
            let (slide, settings) = stage.on_screen().unwrap_or((Slide::Black, PatternSettings::default()));
            let mut last = last.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((s, p, bytes)) = &*last
                && (*s, *p) == (slide, settings)
            {
                return bytes.clone();
            }
            let mut bytes: Vec<u8> = scene.film(slide, &settings).iter().map(|v| (16.0 + f32::from(*v) * 219.0 / 255.0).round() as u8).collect();
            let chroma = bytes.len() / 4;
            bytes.extend([122, 134].repeat(chroma));
            *last = Some((slide, settings, bytes.clone()));
            bytes
        }),
    );
}
