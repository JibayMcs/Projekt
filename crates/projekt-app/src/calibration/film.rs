//! Reads the video of a projection, from a phone or from a file, and gives the measurement.
//! Everything here runs on a thread of its own and may be cancelled at each frame.

use std::sync::atomic::{AtomicBool, Ordering};

use projekt_graph::structured_light::{CameraMap, Refusal};
use projekt_i18n::t;

use super::measurement::Photo;

/// Why there is no measurement.
#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    Cancelled,
    /// The images were read, and do not allow it.
    Refused(Refusal),
    /// The video or the camera cannot be read: message for the user.
    Source(String),
}

impl From<Refusal> for Failure {
    fn from(refusal: Refusal) -> Self {
        Self::Refused(refusal)
    }
}

impl Failure {
    pub fn text(&self) -> String {
        match self {
            Self::Cancelled => t!("calibration.error.cancelled"),
            Self::Refused(refusal) => refusal.to_string(),
            Self::Source(message) => message.clone(),
        }
    }
}

/// What a measure gives.
#[derive(Debug, Clone)]
pub struct Measured {
    pub map: CameraMap,
    pub photo: Photo,
}

/// Follows a measure and stops it.
pub struct Watch<'a> {
    pub cancel: &'a AtomicBool,
    /// Part done, 0 to 1.
    pub progress: &'a dyn Fn(f32),
}

impl Watch<'_> {
    pub fn check(&self) -> Result<(), Failure> {
        if self.cancel.load(Ordering::Relaxed) { Err(Failure::Cancelled) } else { Ok(()) }
    }
}

/// Without the video feature, no file can be read.
#[cfg(not(feature = "video"))]
pub fn measure(
    _path: &std::path::Path,
    _settings: &projekt_graph::structured_light::PatternSettings,
    _watch: &Watch,
) -> Result<Measured, Failure> {
    Err(Failure::Source(t!("calibration.error.no_video")))
}

#[cfg(feature = "video")]
pub use reading::measure;

#[cfg(feature = "video")]
mod reading {
    use std::path::Path;

    use projekt_graph::structured_light::{DecodeOptions, Decoder, GrayFrame, Pattern, PatternSettings, VideoScan};
    use projekt_i18n::t;
    use projekt_video::{DecoderOptions, FrameFormat, VideoDecoder, VideoFrame};

    use super::{Failure, Measured, Photo, Watch};

    /// Level 0 to 255 of a sample `value` (1.0: all the range), from the limited range if needed.
    fn level(value: f32, full_range: bool) -> f32 {
        if full_range { value * 255.0 } else { (value * 256.0 - 16.0) * (255.0 / 219.0) }
    }

    /// Brightness of a frame.
    fn gray(frame: &VideoFrame) -> Vec<u8> {
        let count = frame.width as usize * frame.height as usize;
        match frame.format {
            FrameFormat::Nv12 | FrameFormat::Rgba => {
                let table: [u8; 256] = std::array::from_fn(|v| level(v as f32 / if frame.full_range { 255.0 } else { 256.0 }, frame.full_range) as u8);
                frame.data[..count].iter().map(|v| table[usize::from(*v)]).collect()
            }
            FrameFormat::Yuv16 => {
                let samples = frame.data[..2 * count].as_chunks::<2>().0;
                samples.iter().map(|s| level(f32::from(u16::from_le_bytes(*s)) / frame.unit, frame.full_range) as u8).collect()
            }
        }
    }

    /// Colors of a frame. Nearest chroma: good enough for a photo to look at.
    fn colors(frame: &VideoFrame) -> Vec<u8> {
        let (w, h) = (frame.width as usize, frame.height as usize);
        let (uv_w, uv_h) = (frame.uv_width.max(1) as usize, frame.uv_height.max(1) as usize);
        let wide = frame.format == FrameFormat::Yuv16;
        let sample = |i: usize| {
            if wide {
                f32::from(u16::from_le_bytes([frame.data[2 * i], frame.data[2 * i + 1]])) / frame.unit
            } else {
                f32::from(frame.data[i]) / 256.0
            }
        };
        let (kr, kb) = frame.matrix.coefficients();
        let chroma_scale = if frame.full_range { 256.0 } else { 256.0 * 255.0 / 224.0 };
        let luma = gray(frame);
        let mut rgb = Vec::with_capacity(w * h * 3);
        for y in 0..h {
            for x in 0..w {
                let uv = w * h + 2 * ((y * uv_h / h) * uv_w + x * uv_w / w);
                let (cb, cr) = ((sample(uv) - 0.5) * chroma_scale, (sample(uv + 1) - 0.5) * chroma_scale);
                let l = f32::from(luma[y * w + x]);
                let (r, b) = (l + 2.0 * (1.0 - kr) * cr, l + 2.0 * (1.0 - kb) * cb);
                let g = (l - kr * r - kb * b) / (1.0 - kr - kb);
                rgb.extend([r, g, b].map(|c| c.clamp(0.0, 255.0) as u8));
            }
        }
        rgb
    }

    /// Turns an image of `N` bytes per pixel counter-clockwise, as the phone asks to show it.
    pub(super) fn turn<const N: usize>([w, h]: [usize; 2], data: Vec<u8>, degrees: i32) -> ([usize; 2], Vec<u8>) {
        let pixels = data.as_chunks::<N>().0;
        match degrees {
            90 => ([h, w], (0..w).rev().flat_map(|x| (0..h).flat_map(move |y| pixels[y * w + x])).collect()),
            180 => ([w, h], pixels.iter().rev().flatten().copied().collect()),
            270 => ([h, w], (0..w).flat_map(|x| (0..h).rev().flat_map(move |y| pixels[y * w + x])).collect()),
            _ => ([w, h], data),
        }
    }

    /// The frames of a video with their times.
    struct Reading {
        decoder: VideoDecoder,
        fps: f64,
        count: usize,
    }

    impl Reading {
        fn open(path: &Path) -> Result<Self, Failure> {
            let decoder = VideoDecoder::open(path, DecoderOptions::default()).map_err(failed)?;
            let fps = Some(decoder.info().fps).filter(|f| f.is_finite() && *f > 0.0).unwrap_or(30.0);
            Ok(Self { decoder, fps, count: 0 })
        }

        /// Goes to the next frame and gives its time, without bringing its pixels back.
        fn advance(&mut self) -> Result<Option<f64>, Failure> {
            if !self.decoder.advance().map_err(failed)? {
                return Ok(None);
            }
            self.count += 1;
            Ok(Some(self.decoder.current_pts().unwrap_or((self.count - 1) as f64 / self.fps)))
        }
    }

    fn failed(e: projekt_video::VideoError) -> Failure {
        Failure::Source(t!("calibration.error.video", e = e))
    }

    /// Reads the video twice: to find the images of the sequence, then to decode them.
    pub fn measure(path: &Path, settings: &PatternSettings, watch: &Watch) -> Result<Measured, Failure> {
        let mut scan = VideoScan::new(settings)?;
        let mut reading = Reading::open(path)?;
        let duration = Some(reading.decoder.info().duration).filter(|d| *d > 0.0).unwrap_or(settings.duration() + 10.0);
        while let Some(time) = reading.advance()? {
            watch.check()?;
            let frame = reading.decoder.convert().map_err(failed)?;
            let pixels = gray(&frame);
            scan.push(time, GrayFrame { width: frame.width as usize, height: frame.height as usize, pixels: &pixels })?;
            (watch.progress)((time / duration).clamp(0.0, 1.0) as f32 * 0.5);
        }
        let plan = scan.finish()?;
        watch.check()?;

        let mut reading = Reading::open(path)?;
        let rotation = reading.decoder.info().rotation;
        let size = if rotation % 180 == 0 { plan.size } else { [plan.size[1], plan.size[0]] };
        let mut decoder = Decoder::new(settings, &DecodeOptions::default(), size)?;
        let sequence = settings.sequence();
        let mut photo = None;
        let mut index = 0;
        let mut done = 0;
        while done < plan.frames.len() && reading.advance()?.is_some() {
            watch.check()?;
            let planned = plan.frames[done];
            if planned.frame == index {
                let frame = reading.decoder.convert().map_err(failed)?;
                let raw = [frame.width as usize, frame.height as usize];
                if photo.is_none() && sequence[planned.step] == Pattern::White {
                    let ([width, height], rgb) = turn::<3>(raw, colors(&frame), rotation);
                    photo = Some(Photo { width, height, rgb });
                }
                let ([width, height], pixels) = turn::<1>(raw, gray(&frame), rotation);
                decoder.push(planned.step, GrayFrame { width, height, pixels: &pixels })?;
                done += 1;
                (watch.progress)(0.5 + 0.45 * done as f32 / plan.frames.len() as f32);
            }
            index += 1;
        }
        watch.check()?;
        let map = decoder.finish()?;
        let photo = photo.ok_or_else(|| Failure::Source(t!("calibration.error.no_photo")))?;
        Ok(Measured { map, photo })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn images_are_turned_counter_clockwise() {
            // 1 2 3
            // 4 5 6
            let image = || vec![1, 2, 3, 4, 5, 6];
            assert_eq!(turn::<1>([3, 2], image(), 0), ([3, 2], image()));
            assert_eq!(turn::<1>([3, 2], image(), 90), ([2, 3], vec![3, 6, 2, 5, 1, 4]));
            assert_eq!(turn::<1>([3, 2], image(), 180), ([3, 2], vec![6, 5, 4, 3, 2, 1]));
            assert_eq!(turn::<1>([3, 2], image(), 270), ([2, 3], vec![4, 1, 5, 2, 6, 3]));
            assert_eq!(turn::<3>([2, 1], vec![1, 2, 3, 4, 5, 6], 90), ([1, 2], vec![4, 5, 6, 1, 2, 3]));
        }

        #[test]
        fn a_file_that_is_not_a_video_is_told() {
            let path = std::env::temp_dir().join(format!("projekt-calibration-not-a-video-{}", std::process::id()));
            std::fs::write(&path, b"hello").unwrap();
            let watch = Watch { cancel: &Default::default(), progress: &|_| {} };
            assert!(matches!(measure(&path, &PatternSettings::default(), &watch), Err(Failure::Source(_))));
            std::fs::remove_file(path).unwrap();
        }
    }
}
