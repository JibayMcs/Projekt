//! A measurement ready to be looked at: the photo, with and without the measured area, and the
//! places where the marks of the control card should be.

use std::path::PathBuf;
use std::sync::Arc;

use egui::{Color32, ColorImage, TextureHandle, TextureOptions};
use projekt_graph::structured_light::PixelState;

use super::measurement::Measurement;
use super::projection::TARGETS;
use crate::theme;

/// Longest side of the image shown.
const SIDE: usize = 1280;

pub struct Review {
    pub measurement: Arc<Measurement>,
    /// Project file open when it was measured, and how many times the project had been replaced.
    pub project: Option<PathBuf>,
    pub generation: u32,
    /// Marks of the control card on the photo (parts of its size), `None` where nothing was
    /// measured.
    pub marks: [Option<[f32; 2]>; TARGETS.len()],
    /// Without, then with the measured area. Images until they are first shown.
    images: [Image; 2],
}

enum Image {
    Ready(ColorImage),
    Shown(TextureHandle),
}

impl Review {
    /// Not immediate for a large photo: to be called from a thread.
    pub fn new(measurement: Measurement) -> Self {
        let (map, photo) = (&measurement.map, &measurement.photo);
        let step = photo.width.max(photo.height).div_ceil(SIDE).max(1);
        let size = [photo.width / step, photo.height / step];
        let mut plain = Vec::with_capacity(size[0] * size[1]);
        let mut marked = Vec::with_capacity(size[0] * size[1]);
        for y in (0..size[1]).map(|y| y * step) {
            for x in (0..size[0]).map(|x| x * step) {
                let i = (y * photo.width + x) * 3;
                let color = Color32::from_rgb(photo.rgb[i], photo.rgb[i + 1], photo.rgb[i + 2]);
                plain.push(color);
                marked.push(match map.state(x, y) {
                    PixelState::Unlit => color,
                    PixelState::Saturated | PixelState::Incoherent => color.lerp_to_gamma(theme::WARNING, 0.7),
                    PixelState::Raw | PixelState::Interpolated => color.lerp_to_gamma(theme::OK, 0.35),
                });
            }
        }
        let inverse = map.inverse();
        let marks = TARGETS.map(|mark| {
            let [x, y] = inverse.locate([mark[0] * f64::from(map.projector[0]), mark[1] * f64::from(map.projector[1])])?;
            Some([x as f32 / map.width as f32, y as f32 / map.height as f32])
        });
        let images = [plain, marked].map(|pixels| Image::Ready(ColorImage::new(size, pixels)));
        Self { measurement: Arc::new(measurement), project: None, generation: 0, marks, images }
    }

    pub fn texture(&mut self, ctx: &egui::Context, area: bool) -> egui::TextureId {
        let image = &mut self.images[usize::from(area)];
        if let Image::Ready(pixels) = image {
            let pixels = std::mem::take(pixels);
            *image = Image::Shown(ctx.load_texture("calibration-photo", pixels, TextureOptions::LINEAR));
        }
        match image {
            Image::Shown(texture) => texture.id(),
            Image::Ready(_) => egui::TextureId::default(),
        }
    }

    pub fn ratio(&self) -> f32 {
        self.measurement.photo.width as f32 / self.measurement.photo.height as f32
    }
}
