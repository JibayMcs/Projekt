//! Structured light: finds which pixel of the projector lights each pixel of a fixed camera. Pure
//! functions, without native dependency and without interface.
//!
//! 1. [`PatternSettings::sequence`] lists the full screen images to project: a start marker, white,
//!    black, the columns and the rows in Gray code (each followed by its inverse), two control
//!    patterns shown again, then an end marker. [`Pattern::render`] draws one.
//! 2. [`VideoScan`] reads the video a first time, keeps a few hundred points per frame, and finds
//!    the frames where each image is stable ([`VideoPlan`]). The two clocks need not agree.
//! 3. [`Decoder`] reads these frames only, one at a time, and gives a [`CameraMap`].
//! 4. [`CameraMap::inverse`], [`CameraMap::locate`], [`CameraMap::locate_polygon`] and
//!    [`CameraMap::homography`] use the result.
//!
//! [`decode_video`] chains the two passes. Anything doubtful is a [`Refusal`] with its reason,
//! never a result. See `docs/dev/td/calibrage-camera.md` for the method and the measured errors.
//!
//! Positions are continuous, for the camera and for the projector: pixel (0, 0) covers 0..1 and
//! its centre is (0.5, 0.5).

mod decode;
mod map;
mod video;

#[cfg(test)]
mod tests;

pub use decode::{DecodeOptions, Decoder};
pub use map::{CameraMap, MapStats, PixelState, ProjectorMap, RegionHomography};
pub use video::{PlannedFrame, VideoPlan, VideoScan, decode_video};

/// Largest side of the projector image, in pixels.
pub const MAX_PROJECTOR_SIDE: u32 = 16_383;
/// Largest side of a camera image, in pixels.
pub const MAX_CAMERA_SIDE: usize = 16_384;

/// Start marker, one letter per step (lit or not). A run of three equal steps never happens in the
/// patterns, where each image is followed by its inverse. The end marker is the same reversed.
const MARKER: [bool; 8] = [false, true, true, true, false, false, true, false];

/// The projected sequence.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PatternSettings {
    /// Size of the projector image, in pixels.
    pub width: u32,
    pub height: u32,
    /// Width of the finest stripes, in projector pixels: a camera does not see an isolated pixel.
    /// Positions are read to half of it, before interpolation.
    pub min_stripe: u32,
    /// Time each image stays on screen.
    pub step_seconds: f64,
}

impl Default for PatternSettings {
    fn default() -> Self {
        Self { width: 1920, height: 1080, min_stripe: 8, step_seconds: 0.4 }
    }
}

/// A full screen image of the sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pattern {
    Black,
    White,
    /// Bit `bit` (0: the finest) of the Gray code of the column.
    Columns { bit: u32, inverse: bool },
    /// Same for the row.
    Rows { bit: u32, inverse: bool },
}

impl PatternSettings {
    pub fn validate(&self) -> Result<(), Refusal> {
        let sides = 16..=MAX_PROJECTOR_SIDE;
        let valid = sides.contains(&self.width)
            && sides.contains(&self.height)
            && (2..=self.width.min(self.height) / 4).contains(&self.min_stripe)
            && (0.1..=10.0).contains(&self.step_seconds);
        if valid { Ok(()) } else { Err(Refusal::InvalidSettings) }
    }

    /// Side of the squares told apart by the codes, in projector pixels. The finest stripes of a
    /// Gray code are two of them wide.
    pub fn cell(&self) -> u32 {
        (self.min_stripe / 2).max(1)
    }

    /// Number of cells across and down.
    pub fn cells(&self) -> [u32; 2] {
        [self.width.div_ceil(self.cell()), self.height.div_ceil(self.cell())]
    }

    /// Number of bits of the column and row codes.
    pub fn bits(&self) -> [u32; 2] {
        self.cells().map(|n| u32::BITS - (n - 1).leading_zeros())
    }

    /// Bits shown first, and again at the end, to check that the camera did not move.
    fn control_bits(&self) -> [u32; 2] {
        self.bits().map(|n| (n - 1).min(2))
    }

    /// Images to project, each for [`Self::step_seconds`]. Empty if the settings are not valid.
    pub fn sequence(&self) -> Vec<Pattern> {
        if self.validate().is_err() {
            return Vec::new();
        }
        let flat = |lit: &bool| if *lit { Pattern::White } else { Pattern::Black };
        let mut list: Vec<Pattern> = MARKER.iter().map(flat).collect();
        list.extend([Pattern::White, Pattern::Black]);
        let [columns, rows] = self.bits();
        let control = self.control_bits();
        // The control bits come first: a later move of the camera then shows in their second view.
        let order = |bits: u32, first: u32| std::iter::once(first).chain((0..bits).rev().filter(move |b| *b != first));
        for bit in order(columns, control[0]) {
            list.extend([false, true].map(|inverse| Pattern::Columns { bit, inverse }));
        }
        for bit in order(rows, control[1]) {
            list.extend([false, true].map(|inverse| Pattern::Rows { bit, inverse }));
        }
        list.extend([false, true].map(|inverse| Pattern::Columns { bit: control[0], inverse }));
        list.extend([false, true].map(|inverse| Pattern::Rows { bit: control[1], inverse }));
        list.extend(MARKER.iter().rev().map(flat));
        list
    }

    /// Steps of [`Self::sequence`] that are measured: all but the markers. The first is the white
    /// image, the second the black one.
    pub fn measured_steps(&self) -> std::ops::Range<usize> {
        let count = self.sequence().len();
        MARKER.len().min(count)..count.saturating_sub(MARKER.len())
    }

    /// Length of the whole sequence.
    pub fn duration(&self) -> f64 {
        self.sequence().len() as f64 * self.step_seconds
    }

    /// Image on screen `seconds` after the start of the sequence, `None` before and after it.
    pub fn pattern_at(&self, seconds: f64) -> Option<Pattern> {
        if seconds.is_nan() || seconds < 0.0 {
            return None;
        }
        self.sequence().get((seconds / self.step_seconds) as usize).copied()
    }
}

impl Pattern {
    /// True if the projector pixel is lit.
    pub fn is_lit(self, settings: &PatternSettings, x: u32, y: u32) -> bool {
        let stripe = |position: u32, bit: u32| {
            let cell = position / settings.cell();
            (cell ^ (cell >> 1)) >> bit & 1 == 1
        };
        match self {
            Self::Black => false,
            Self::White => true,
            Self::Columns { bit, inverse } => stripe(x, bit) != inverse,
            Self::Rows { bit, inverse } => stripe(y, bit) != inverse,
        }
    }

    /// The image, one byte per pixel (0 or 255), row by row.
    pub fn render(self, settings: &PatternSettings) -> Vec<u8> {
        let level = |x, y| if self.is_lit(settings, x, y) { 255 } else { 0 };
        (0..settings.height).flat_map(|y| (0..settings.width).map(move |x| level(x, y))).collect()
    }
}

/// A camera image in gray levels, row by row, without padding.
#[derive(Debug, Clone, Copy)]
pub struct GrayFrame<'a> {
    pub width: usize,
    pub height: usize,
    pub pixels: &'a [u8],
}

impl GrayFrame<'_> {
    /// Its size, if it is usable and the same as `expected`.
    fn checked_size(&self, expected: Option<[usize; 2]>) -> Result<[usize; 2], Refusal> {
        let size = [self.width, self.height];
        let usable = size.iter().all(|s| (16..=MAX_CAMERA_SIDE).contains(s)) && self.pixels.len() == self.width * self.height;
        if !usable {
            return Err(Refusal::InvalidFrame);
        }
        if expected.is_some_and(|e| e != size) { Err(Refusal::SizeChanged) } else { Ok(size) }
    }
}

/// Why no result is given.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Refusal {
    /// Size, stripe width or duration of the sequence out of range.
    InvalidSettings,
    /// Image too small, too large, or whose data does not match its size.
    InvalidFrame,
    /// The images do not all have the same size.
    SizeChanged,
    /// The times of the frames go backwards or are not numbers.
    InvalidTimes,
    /// More frames than [`VideoScan::MAX_FRAMES`].
    TooLong,
    /// Nothing changes in the image: the camera does not see the projection.
    NothingSeen,
    /// Neither marker was found.
    MarkerNotFound,
    /// Only the end marker was found.
    StartMissing,
    /// Only the start marker was found.
    EndMissing,
    /// The images do not follow one another as expected, from this step of the sequence (index
    /// from 0) or somewhere between the markers.
    Interrupted { step: Option<usize> },
    /// No stable frame for this step of the sequence (index from 0).
    MissingFrames { step: usize },
    /// The lit part of the image is mostly white.
    Overexposed,
    /// The light of the projector barely shows over the ambient light.
    TooDark,
    /// The camera, or what it films, moved by about this many camera pixels.
    CameraMoved { pixels: f64 },
    /// The camera does not tell the finest stripes apart.
    StripesTooFine,
    /// Most lit pixels read codes that contradict one another.
    Incoherent,
    /// Region with fewer than three corners, without area, or not made of numbers.
    InvalidRegion,
    /// The camera did not measure this place.
    NotMeasured,
    /// The region is not flat enough for one homography.
    NotFlat,
    /// The place is out of reach of the projector.
    OutsideProjector,
}

impl std::error::Error for Refusal {}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use projekt_i18n::t;
        f.write_str(&match self {
            Self::InvalidSettings => t!("engine.structured_light.invalid_settings"),
            Self::InvalidFrame => t!("engine.structured_light.invalid_frame"),
            Self::SizeChanged => t!("engine.structured_light.size_changed"),
            Self::InvalidTimes => t!("engine.structured_light.invalid_times"),
            Self::TooLong => t!("engine.structured_light.too_long", max = VideoScan::MAX_FRAMES),
            Self::NothingSeen => t!("engine.structured_light.nothing_seen"),
            Self::MarkerNotFound => t!("engine.structured_light.marker_not_found"),
            Self::StartMissing => t!("engine.structured_light.start_missing"),
            Self::EndMissing => t!("engine.structured_light.end_missing"),
            Self::Interrupted { step: Some(step) } => t!("engine.structured_light.interrupted_at", step = step + 1),
            Self::Interrupted { step: None } => t!("engine.structured_light.interrupted"),
            Self::MissingFrames { step } => t!("engine.structured_light.missing_frames", step = step + 1),
            Self::Overexposed => t!("engine.structured_light.overexposed"),
            Self::TooDark => t!("engine.structured_light.too_dark"),
            Self::CameraMoved { pixels } => t!("engine.structured_light.camera_moved", pixels = format!("{pixels:.1}")),
            Self::StripesTooFine => t!("engine.structured_light.stripes_too_fine"),
            Self::Incoherent => t!("engine.structured_light.incoherent"),
            Self::InvalidRegion => t!("engine.structured_light.invalid_region"),
            Self::NotMeasured => t!("engine.structured_light.not_measured"),
            Self::NotFlat => t!("engine.structured_light.not_flat"),
            Self::OutsideProjector => t!("engine.structured_light.outside_projector"),
        })
    }
}
