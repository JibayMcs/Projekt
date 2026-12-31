//! Video decoding for Projekt.
//!
//! Without the `ffmpeg` cargo feature, the crate only exposes the types (frames, accelerators,
//! errors). With the feature, the [`decoder`] module opens a file, picks a hardware accelerator
//! (NVDEC, D3D11VA, VAAPI), decodes, brings the frames back to memory and converts them
//! to RGBA or NV12. Zero-copy to wgpu is out of scope (see docs/video-v3.md). The [`camera`]
//! module captures cameras and HDMI capture cards (V4L2, Media Foundation), see docs/camera.md.

use std::fmt;
use std::str::FromStr;

/// Bounded cache of decoded frames, in system memory (always compiled, ffmpeg not needed).
pub mod cache;
pub use cache::{DEFAULT_CACHE_BYTES, FrameCache};
/// Live capture from cameras and capture cards (always compiled, ffmpeg not needed).
pub mod camera;
/// Screen and window capture (always compiled, ffmpeg not needed).
pub mod screen;
#[cfg(feature = "ffmpeg")]
pub mod decoder;
/// Video file writing: codecs, encoders, PNG sequences, recording thread (docs/export-video.md).
pub mod export;
#[cfg(feature = "ffmpeg")]
pub mod encoder;
/// 10-bit greyscale writer with exact timestamps, for computed depth.
#[cfg(feature = "ffmpeg")]
pub mod depth;
#[cfg(feature = "ffmpeg")]
pub mod player;
#[cfg(feature = "ffmpeg")]
pub use player::Player;
#[cfg(feature = "ffmpeg")]
pub use decoder::{DecodeStage, DecoderOptions, StreamInfo, VideoDecoder};

/// Hardware accelerator requested for decoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HwBackend {
    /// Picks the best available one for the platform, then software.
    Auto,
    /// NVDEC through CUDA (NVIDIA cards, Linux and Windows).
    Cuda,
    /// Direct3D 11 Video Acceleration (Windows).
    D3d11va,
    /// VA-API (Linux : Intel, AMD).
    Vaapi,
    /// Software decoding only.
    Software,
}

impl HwBackend {
    /// Short name used on the command line and in reports.
    pub fn name(self) -> &'static str {
        match self {
            HwBackend::Auto => "auto",
            HwBackend::Cuda => "cuda",
            HwBackend::D3d11va => "d3d11va",
            HwBackend::Vaapi => "vaapi",
            HwBackend::Software => "aucun",
        }
    }
}

impl fmt::Display for HwBackend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for HwBackend {
    type Err = VideoError;
    fn from_str(s: &str) -> Result<Self, VideoError> {
        match s.to_ascii_lowercase().as_str() {
            "auto" => Ok(HwBackend::Auto),
            "cuda" | "nvdec" => Ok(HwBackend::Cuda),
            "d3d11va" | "d3d11" => Ok(HwBackend::D3d11va),
            "vaapi" => Ok(HwBackend::Vaapi),
            "aucun" | "none" | "logiciel" | "cpu" => Ok(HwBackend::Software),
            autre => Err(VideoError::UnknownAccelerator(autre.to_string())),
        }
    }
}

/// Pixel format of a [`VideoFrame`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameFormat {
    /// 4 bytes per pixel (R, G, B, A), rows without padding.
    Rgba,
    /// Y plane (width x height) followed by the interleaved UV plane (width x height/2, rounded
    /// up), rows without padding.
    Nv12,
    /// «Wide» video: more than 8 bits per component (10-bit HEVC, ProRes), or chroma at full
    /// resolution or at half resolution in width only (4:2:2, 4:4:4). Y plane (width x height
    /// 16-bit little-endian samples), followed by the **interleaved** UV plane (U then V for
    /// each chroma position, see [`VideoFrame::uv_width`] and
    /// [`VideoFrame::uv_height`]), always 16-bit little-endian, without row padding.
    /// [`VideoFrame::unit`] gives the raw value that represents 1.0.
    Yuv16,
}

impl FrameFormat {
    /// Size in bytes of a frame of this format.
    pub fn byte_size(self, width: u32, height: u32) -> usize {
        let (l, h) = (width as usize, height as usize);
        match self {
            FrameFormat::Rgba => l * h * 4,
            FrameFormat::Nv12 => l * h + (l.div_ceil(2) * 2) * h.div_ceil(2),
            // Upper bound (4:4:4): the exact size depends on the frame's chroma.
            FrameFormat::Yuv16 => l * h * 2 * 3,
        }
    }
}

/// A decoded frame in system memory.
#[derive(Clone, Debug)]
pub struct VideoFrame {
    pub width: u32,
    pub height: u32,
    pub format: FrameFormat,
    /// Presentation timestamp in seconds, if known.
    pub pts_seconds: Option<f64>,
    /// True if the YUV values use the whole 0 to 255 range (otherwise limited range, 16 to
    /// 235 for Y and 16 to 240 for UV). No effect for RGBA.
    pub full_range: bool,
    /// Pixels, contiguous rows (see [`FrameFormat`]).
    pub data: Vec<u8>,
    /// Dimensions of the chroma plane (YUV formats: NV12 and `Yuv16`).
    pub uv_width: u32,
    pub uv_height: u32,
    /// `Yuv16` only: raw value (16-bit sample) that represents 1.0:
    /// `1 << depth` for right-aligned values (yuv420p10: 1024), `65536` for
    /// left-aligned values (P010). Meaningless for the other formats (256).
    pub unit: f32,
    /// Motion vectors of the frame (software decoding with the option requested).
    pub motion: Option<Box<MotionField>>,
    /// YUV to RGB conversion matrix announced by the stream (BT.709 if it does not say).
    pub matrix: YuvMatrix,
}

/// Matrice de conversion YUV vers RGB.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum YuvMatrix {
    /// BT.601 (standard definition).
    Bt601,
    /// BT.709 (HD, SDR UHD): default value when the stream says nothing.
    #[default]
    Bt709,
    /// BT.2020 (UHD HDR, couleurs larges).
    Bt2020,
}

impl YuvMatrix {
    /// Coefficients (Kr, Kb) of the matrix.
    pub fn coefficients(self) -> (f32, f32) {
        match self {
            YuvMatrix::Bt601 => (0.299, 0.114),
            YuvMatrix::Bt709 => (0.2126, 0.0722),
            YuvMatrix::Bt2020 => (0.2627, 0.0593),
        }
    }
}

/// Side, in pixels, of a cell of a [`MotionField`].
pub const MOTION_CELL: u32 = 8;

/// Per-block displacement of a frame, spread over a grid of cells of
/// [`MOTION_CELL`] pixels covering the whole frame (a block fills all the cells
/// it covers; a cell outside any block, or intra, is zero).
#[derive(Clone, Debug, PartialEq)]
pub struct MotionField {
    /// Dimensions of the grid, in cells.
    pub width: u32,
    pub height: u32,
    /// (dx, dy) in video pixels per cell, row by row: `2 * width * height`
    /// values. Positive towards the right and the bottom: this is the displacement of the content from
    /// its reference frame to this frame.
    pub vectors: Vec<f32>,
}

impl MotionField {
    /// Zero field for a frame of `width` x `height` pixels.
    pub fn zero(width: u32, height: u32) -> Self {
        let (l, h) = (width.div_ceil(MOTION_CELL).max(1), height.div_ceil(MOTION_CELL).max(1));
        Self { width: l, height: h, vectors: vec![0.0; (l * h * 2) as usize] }
    }

    /// Fills the cells covered by the block with corner (`x`, `y`) and size `l` x `h`.
    pub fn fill(&mut self, x: i32, y: i32, l: i32, h: i32, dx: f32, dy: f32) {
        let c = MOTION_CELL as i32;
        let (x0, y0) = (x.div_euclid(c).max(0), y.div_euclid(c).max(0));
        let (x1, y1) = (((x + l + c - 1).div_euclid(c)).min(self.width as i32), ((y + h + c - 1).div_euclid(c)).min(self.height as i32));
        for cy in y0..y1 {
            for cx in x0..x1 {
                let i = ((cy as u32 * self.width + cx as u32) * 2) as usize;
                self.vectors[i] = dx;
                self.vectors[i + 1] = dy;
            }
        }
    }

    /// The vectors as 16-bit floats (RG16Float), ready for a GPU upload.
    pub fn to_f16(&self) -> Vec<u8> {
        self.vectors.iter().flat_map(|v| f32_to_f16(*v).to_le_bytes()).collect()
    }
}

/// f32 to f16 conversion (rounds down, saturates to infinity).
pub fn f32_to_f16(v: f32) -> u16 {
    let b = v.to_bits();
    let sign = ((b >> 16) & 0x8000) as u16;
    let exp = ((b >> 23) & 0xff) as i32;
    let mant = b & 0x007f_ffff;
    if exp == 0xff {
        return sign | 0x7c00 | if mant != 0 { 0x200 } else { 0 };
    }
    let e = exp - 127 + 15;
    if e >= 0x1f {
        sign | 0x7c00
    } else if e <= 0 {
        if e < -10 {
            sign
        } else {
            let m = (mant | 0x0080_0000) >> (14 - e);
            sign | m as u16
        }
    } else {
        sign | ((e as u16) << 10) | (mant >> 13) as u16
    }
}

/// Video decoding errors.
#[derive(Debug)]
pub enum VideoError {
    UnknownAccelerator(String),
    NoVideoStream,
    AcceleratorUnavailable(HwBackend, String),
    Ffmpeg(String),
}

impl std::fmt::Display for VideoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownAccelerator(name) => f.write_str(&projekt_i18n::t!("video.error.unknown_accelerator", name = name)),
            Self::NoVideoStream => f.write_str(&projekt_i18n::t!("video.error.no_video_stream")),
            Self::AcceleratorUnavailable(backend, reason) => {
                f.write_str(&projekt_i18n::t!("video.error.accelerator_unavailable", backend = backend, reason = reason))
            }
            Self::Ffmpeg(message) => write!(f, "ffmpeg : {message}"),
        }
    }
}

impl std::error::Error for VideoError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accelerator_parsing() {
        assert_eq!("cuda".parse::<HwBackend>().unwrap(), HwBackend::Cuda);
        assert_eq!("AUCUN".parse::<HwBackend>().unwrap(), HwBackend::Software);
        assert!("xyz".parse::<HwBackend>().is_err());
    }

    #[test]
    fn f16_conversion() {
        assert_eq!(f32_to_f16(0.0), 0);
        assert_eq!(f32_to_f16(1.0), 0x3c00);
        assert_eq!(f32_to_f16(-2.0), 0xc000);
        assert_eq!(f32_to_f16(-3.5), 0xc300);
        assert_eq!(f32_to_f16(1e9), 0x7c00);
    }

    #[test]
    fn motion_block_spreads_over_cells() {
        let mut c = MotionField::zero(64, 32);
        assert_eq!((c.width, c.height), (8, 4));
        c.fill(16, 8, 16, 16, 3.0, -2.0);
        let v = |c: &MotionField, cx: usize, cy: usize| (c.vectors[(cy * 8 + cx) * 2], c.vectors[(cy * 8 + cx) * 2 + 1]);
        assert_eq!(v(&c, 2, 1), (3.0, -2.0));
        assert_eq!(v(&c, 3, 2), (3.0, -2.0));
        assert_eq!(v(&c, 4, 1), (0.0, 0.0));
        assert_eq!(v(&c, 2, 3), (0.0, 0.0));
        // Outside the frame: clipped without panicking.
        c.fill(56, 24, 32, 32, 1.0, 1.0);
        assert_eq!(v(&c, 7, 3), (1.0, 1.0));
    }

    #[test]
    fn format_sizes() {
        assert_eq!(FrameFormat::Rgba.byte_size(4, 2), 32);
        assert_eq!(FrameFormat::Nv12.byte_size(4, 2), 8 + 4);
    }
}
