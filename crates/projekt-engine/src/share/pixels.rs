//! Frames exchanged with the sharing threads, and the CPU side of the pixel conversions.
//!
//! The GPU does the conversions of the outputs (see [`super::readback`]); the functions here
//! are their CPU reference (tests) and the repacking of received rows (strides, BGRA).

/// Layout of the bytes of a [`Frame`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PixelLayout {
    /// 4 bytes per pixel: R, G, B, A.
    Rgba,
    /// 4 bytes per pixel: B, G, R, A (DX11 and Spout textures).
    Bgra,
    /// 2 bytes per pixel, two pixels per group: Y0, U, Y1, V (v4l2loopback, webcams).
    Yuyv,
}

impl PixelLayout {
    /// Bytes of one row of `width` pixels, without padding.
    pub fn row_bytes(self, width: u32) -> usize {
        match self {
            PixelLayout::Rgba | PixelLayout::Bgra => width as usize * 4,
            PixelLayout::Yuyv => width as usize * 2,
        }
    }

    /// Size in texels of the RGBA8 texture that holds a frame of `width` x `height` pixels
    /// (one texel per YUYV group).
    pub fn texels(self, width: u32, height: u32) -> (u32, u32) {
        match self {
            PixelLayout::Rgba | PixelLayout::Bgra => (width, height),
            PixelLayout::Yuyv => (width.div_ceil(2), height),
        }
    }
}

/// One image: tight rows (no padding), top row first.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub layout: PixelLayout,
    /// The alpha bytes are meaningless (RGBX / BGRX sources): show the image opaque.
    pub opaque: bool,
    pub data: Vec<u8>,
}

impl Frame {
    /// Bytes of one row.
    pub fn row_bytes(&self) -> usize {
        self.layout.row_bytes(self.width)
    }

    /// True if `data` holds the whole image.
    pub fn complete(&self) -> bool {
        self.data.len() >= self.row_bytes() * self.height as usize
    }
}

/// Copies `height` rows of `row_bytes` bytes, spaced by `stride` bytes in `src`, into tight rows.
/// Returns `None` if `src` is too short or the stride smaller than a row.
pub fn compact_rows(src: &[u8], row_bytes: usize, stride: usize, height: usize) -> Option<Vec<u8>> {
    if stride < row_bytes || height == 0 {
        return (height == 0).then(Vec::new);
    }
    if src.len() < stride * (height - 1) + row_bytes {
        return None;
    }
    if stride == row_bytes {
        return Some(src[..row_bytes * height].to_vec());
    }
    let mut out = Vec::with_capacity(row_bytes * height);
    for y in 0..height {
        out.extend_from_slice(&src[y * stride..y * stride + row_bytes]);
    }
    Some(out)
}

/// Swaps R and B of 4-byte pixels in place (RGBA <-> BGRA).
pub fn swap_red_blue(data: &mut [u8]) {
    for px in data.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
}

/// Luma coefficients (Kr, Kb) used for a YUV image of `height` lines: BT.709 from 720 lines,
/// BT.601 below (what webcams and video calls expect).
pub fn yuv_coefficients(height: u32) -> (f32, f32) {
    if height >= 720 { (0.2126, 0.0722) } else { (0.299, 0.114) }
}

/// CPU reference of the GPU YUYV conversion: limited range, chroma averaged over the pair.
/// `rgba` holds `width` x `height` tight RGBA pixels; an odd last column is paired with itself.
pub fn rgba_to_yuyv(rgba: &[u8], width: u32, height: u32) -> Vec<u8> {
    let (kr, kb) = yuv_coefficients(height);
    let kg = 1.0 - kr - kb;
    let (w, h) = (width as usize, height as usize);
    let luma = |c: [f32; 3]| kr * c[0] + kg * c[1] + kb * c[2];
    let px = |x: usize, y: usize| {
        let i = (y * w + x.min(w - 1)) * 4;
        [rgba[i] as f32 / 255.0, rgba[i + 1] as f32 / 255.0, rgba[i + 2] as f32 / 255.0]
    };
    let byte = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
    let mut out = Vec::with_capacity(w.div_ceil(2) * 4 * h);
    for y in 0..h {
        for x in (0..w).step_by(2) {
            let (c0, c1) = (px(x, y), px(x + 1, y));
            let (y0, y1) = (luma(c0), luma(c1));
            let c = [(c0[0] + c1[0]) * 0.5, (c0[1] + c1[1]) * 0.5, (c0[2] + c1[2]) * 0.5];
            let ya = luma(c);
            let cb = (c[2] - ya) / (2.0 * (1.0 - kb));
            let cr = (c[0] - ya) / (2.0 * (1.0 - kr));
            out.extend_from_slice(&[
                byte(16.0 / 255.0 + y0 * 219.0 / 255.0),
                byte(128.0 / 255.0 + cb * 224.0 / 255.0),
                byte(16.0 / 255.0 + y1 * 219.0 / 255.0),
                byte(128.0 / 255.0 + cr * 224.0 / 255.0),
            ]);
        }
    }
    out
}

/// Output size for a sharing node: `width` / `height` parameters (0: the input's size),
/// clamped to 1..=8192, rounded down to an even width for YUYV.
pub fn output_size(input: (u32, u32), width: i32, height: i32, layout: PixelLayout) -> (u32, u32) {
    let pick = |p: i32, i: u32| if p > 0 { p as u32 } else { i }.clamp(1, 8192);
    let (mut w, h) = (pick(width, input.0), pick(height, input.1));
    if layout == PixelLayout::Yuyv && w > 1 {
        w &= !1;
    }
    (w.max(if layout == PixelLayout::Yuyv { 2 } else { 1 }), h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_compacted_and_short_buffers_refused() {
        // 2 rows of 3 bytes, stride 5.
        let src = [1, 2, 3, 0, 0, 4, 5, 6];
        assert_eq!(compact_rows(&src, 3, 5, 2), Some(vec![1, 2, 3, 4, 5, 6]));
        assert_eq!(compact_rows(&src, 3, 3, 2), Some(vec![1, 2, 3, 0, 0, 4]));
        assert_eq!(compact_rows(&src[..7], 3, 5, 2), None);
        assert_eq!(compact_rows(&src, 4, 3, 2), None);
        assert_eq!(compact_rows(&src, 3, 5, 0), Some(vec![]));
    }

    #[test]
    fn red_and_blue_are_swapped() {
        let mut d = vec![1, 2, 3, 4, 5, 6, 7, 8];
        swap_red_blue(&mut d);
        assert_eq!(d, [3, 2, 1, 4, 7, 6, 5, 8]);
    }

    #[test]
    fn yuyv_of_known_colors() {
        // White, black: Y 235 / 16, chroma neutral.
        let rgba = [255, 255, 255, 255, 0, 0, 0, 255];
        assert_eq!(rgba_to_yuyv(&rgba, 2, 1), [235, 128, 16, 128]);
        // Pure red pair, BT.601: Y = 16 + 219 * 0.299 = 81, Cr = 240, Cb = 90.
        let red = [255, 0, 0, 255, 255, 0, 0, 255];
        assert_eq!(rgba_to_yuyv(&red, 2, 1), [81, 90, 81, 240]);
        // Odd width: the last pixel is paired with itself.
        assert_eq!(rgba_to_yuyv(&[255, 255, 255, 255], 1, 1), [235, 128, 235, 128]);
        assert_eq!(yuv_coefficients(1080), (0.2126, 0.0722));
    }

    #[test]
    fn sizes_and_layouts() {
        assert_eq!(output_size((1920, 1080), 0, 0, PixelLayout::Rgba), (1920, 1080));
        assert_eq!(output_size((1920, 1080), 1281, 720, PixelLayout::Yuyv), (1280, 720));
        assert_eq!(output_size((1, 1), 0, 0, PixelLayout::Yuyv), (2, 1));
        assert_eq!(output_size((64, 36), 99999, -3, PixelLayout::Bgra), (8192, 36));
        assert_eq!(PixelLayout::Yuyv.texels(1280, 720), (640, 720));
        assert_eq!(PixelLayout::Yuyv.row_bytes(1280), 2560);
        let f = Frame { width: 2, height: 2, layout: PixelLayout::Rgba, opaque: false, data: vec![0; 15] };
        assert!(!f.complete());
    }
}
