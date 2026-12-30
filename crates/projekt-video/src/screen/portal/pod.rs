//! Minimal SPA pods: just what the negotiation of a raw video stream needs. The formats offered
//! to the compositor, the buffers and metadata asked for, and the reading of the chosen format.
//!
//! A pod is `{ u32 size, u32 type }` followed by its body, padded to 8 bytes, in native byte
//! order (`spa/pod/pod.h`). The numbers below come from the SPA headers and are part of the
//! stable ABI of libpipewire-0.3.

use super::super::PixelLayout;

const TYPE_ID: u32 = 3;
const TYPE_INT: u32 = 4;
const TYPE_RECTANGLE: u32 = 10;
const TYPE_FRACTION: u32 = 11;
const TYPE_OBJECT: u32 = 15;
const TYPE_CHOICE: u32 = 19;

const CHOICE_RANGE: u32 = 1;
const CHOICE_ENUM: u32 = 3;
const CHOICE_FLAGS: u32 = 4;

const OBJECT_FORMAT: u32 = 0x40003;
const OBJECT_PARAM_BUFFERS: u32 = 0x40004;
const OBJECT_PARAM_META: u32 = 0x40005;

const PARAM_ENUM_FORMAT: u32 = 3;
pub const PARAM_FORMAT: u32 = 4;
const PARAM_BUFFERS: u32 = 5;
const PARAM_META: u32 = 6;

const FORMAT_MEDIA_TYPE: u32 = 1;
const FORMAT_MEDIA_SUBTYPE: u32 = 2;
const FORMAT_VIDEO_FORMAT: u32 = 0x20001;
const FORMAT_VIDEO_SIZE: u32 = 0x20003;
const FORMAT_VIDEO_FRAMERATE: u32 = 0x20004;
const MEDIA_TYPE_VIDEO: u32 = 2;
const MEDIA_SUBTYPE_RAW: u32 = 1;

const BUFFERS_BUFFERS: u32 = 1;
const BUFFERS_BLOCKS: u32 = 2;
const BUFFERS_DATA_TYPE: u32 = 6;
const META_TYPE: u32 = 1;
const META_SIZE: u32 = 2;

pub const META_HEADER: u32 = 1;
pub const META_VIDEO_CROP: u32 = 2;
pub const META_CURSOR: u32 = 5;
/// Sizes of `spa_meta_header`, `spa_meta_region`, `spa_meta_cursor` and `spa_meta_bitmap`.
pub const HEADER_SIZE: usize = 32;
pub const REGION_SIZE: usize = 16;
pub const CURSOR_SIZE: usize = 28;
pub const BITMAP_SIZE: usize = 20;

const DATA_MEM_PTR: u32 = 1;
const DATA_MEM_FD: u32 = 2;

/// Largest side accepted for an image.
const MAX_SIDE: u32 = 16384;

/// Pixel formats accepted, all 32 bits per pixel (`SPA_VIDEO_FORMAT_*`: the order of the bytes
/// in memory).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelFormat {
    Bgrx,
    Bgra,
    Rgbx,
    Rgba,
}

impl PixelFormat {
    /// In order of preference: BGRA orders need no swizzle.
    pub const ALL: [PixelFormat; 4] = [PixelFormat::Bgrx, PixelFormat::Bgra, PixelFormat::Rgbx, PixelFormat::Rgba];

    pub fn spa_id(self) -> u32 {
        match self {
            PixelFormat::Rgbx => 7,
            PixelFormat::Bgrx => 8,
            PixelFormat::Rgba => 11,
            PixelFormat::Bgra => 12,
        }
    }

    pub fn from_spa_id(id: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.spa_id() == id)
    }

    /// Layout for `to_bgra` (the alpha of a screen is always ignored).
    pub fn layout(self) -> PixelLayout {
        match self {
            PixelFormat::Bgrx | PixelFormat::Bgra => PixelLayout::BGRX,
            PixelFormat::Rgbx | PixelFormat::Rgba => {
                PixelLayout { little_endian: true, red_mask: 0x0000_00ff, green_mask: 0x0000_ff00, blue_mask: 0x00ff_0000 }
            }
        }
    }
}

/// Format chosen by the negotiation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VideoFormat {
    pub pixels: PixelFormat,
    pub width: u32,
    pub height: u32,
}

/// A finished pod, aligned on 8 bytes as PipeWire expects.
pub struct Pod(Vec<u64>);

impl Pod {
    pub fn as_ptr(&self) -> *const u64 {
        self.0.as_ptr()
    }

    #[cfg(test)]
    pub fn bytes(&self) -> Vec<u8> {
        self.0.iter().flat_map(|w| w.to_ne_bytes()).collect()
    }
}

fn push(out: &mut Vec<u8>, words: &[u32]) {
    for w in words {
        out.extend_from_slice(&w.to_ne_bytes());
    }
}

fn pad(out: &mut Vec<u8>) {
    out.resize(out.len().next_multiple_of(8), 0);
}

/// Object pod under construction.
struct Object(Vec<u8>);

impl Object {
    fn new(kind: u32, id: u32) -> Self {
        let mut out = Vec::with_capacity(256);
        push(&mut out, &[0, TYPE_OBJECT, kind, id]);
        Self(out)
    }

    /// Property holding one value.
    fn value(mut self, key: u32, kind: u32, value: &[u32]) -> Self {
        push(&mut self.0, &[key, 0, value.len() as u32 * 4, kind]);
        push(&mut self.0, value);
        pad(&mut self.0);
        self
    }

    /// Property holding a choice: the default value first, then the alternatives or the bounds.
    fn choice(mut self, key: u32, choice: u32, kind: u32, values: &[&[u32]]) -> Self {
        let child = values[0].len() as u32 * 4;
        push(&mut self.0, &[key, 0, 16 + child * values.len() as u32, TYPE_CHOICE, choice, 0, child, kind]);
        for v in values {
            push(&mut self.0, v);
        }
        pad(&mut self.0);
        self
    }

    fn finish(mut self) -> Pod {
        let size = self.0.len() as u32 - 8;
        self.0[..4].copy_from_slice(&size.to_ne_bytes());
        Pod(self.0.as_chunks::<8>().0.iter().map(|c| u64::from_ne_bytes(*c)).collect())
    }
}

/// Formats offered to the compositor. No modifier is offered: the compositor then has to send
/// shared memory, never DMA-BUF.
pub fn offered_format() -> Pod {
    let ids = PixelFormat::ALL.map(|f| [f.spa_id()]);
    let mut formats: Vec<&[u32]> = vec![&ids[0]];
    formats.extend(ids.iter().map(|i| i.as_slice()));
    Object::new(OBJECT_FORMAT, PARAM_ENUM_FORMAT)
        .value(FORMAT_MEDIA_TYPE, TYPE_ID, &[MEDIA_TYPE_VIDEO])
        .value(FORMAT_MEDIA_SUBTYPE, TYPE_ID, &[MEDIA_SUBTYPE_RAW])
        .choice(FORMAT_VIDEO_FORMAT, CHOICE_ENUM, TYPE_ID, &formats)
        .choice(FORMAT_VIDEO_SIZE, CHOICE_RANGE, TYPE_RECTANGLE, &[&[1920, 1080], &[1, 1], &[MAX_SIDE, MAX_SIDE]])
        // 0/1: variable rate, frames come when the screen changes.
        .choice(FORMAT_VIDEO_FRAMERATE, CHOICE_RANGE, TYPE_FRACTION, &[&[60, 1], &[0, 1], &[1000, 1]])
        .finish()
}

/// Buffers and metadata asked once the format is known.
pub fn wanted_params() -> Vec<Pod> {
    let cursor = |side: u32| (CURSOR_SIZE + BITMAP_SIZE) as u32 + side * side * 4;
    let meta = |kind: u32| Object::new(OBJECT_PARAM_META, PARAM_META).value(META_TYPE, TYPE_ID, &[kind]);
    vec![
        Object::new(OBJECT_PARAM_BUFFERS, PARAM_BUFFERS)
            .choice(BUFFERS_BUFFERS, CHOICE_RANGE, TYPE_INT, &[&[4], &[2], &[16]])
            .value(BUFFERS_BLOCKS, TYPE_INT, &[1])
            .choice(BUFFERS_DATA_TYPE, CHOICE_FLAGS, TYPE_INT, &[&[(1 << DATA_MEM_PTR) | (1 << DATA_MEM_FD)]])
            .finish(),
        meta(META_HEADER).value(META_SIZE, TYPE_INT, &[HEADER_SIZE as u32]).finish(),
        meta(META_VIDEO_CROP).value(META_SIZE, TYPE_INT, &[REGION_SIZE as u32]).finish(),
        meta(META_CURSOR).choice(META_SIZE, CHOICE_RANGE, TYPE_INT, &[&[cursor(64)], &[cursor(1)], &[cursor(1024)]]).finish(),
    ]
}

/// 32-bit word at byte `at`.
pub fn word(data: &[u8], at: usize) -> Option<u32> {
    let bytes = data.get(at..at.checked_add(4)?)?;
    Some(u32::from_ne_bytes(bytes.try_into().ok()?))
}

/// Reads the format chosen by the negotiation (whole pod, header included). `None` when it is
/// not one of the formats offered.
pub fn parse_format(pod: &[u8]) -> Option<VideoFormat> {
    let size = word(pod, 0)? as usize;
    if word(pod, 4)? != TYPE_OBJECT || word(pod, 8)? != OBJECT_FORMAT {
        return None;
    }
    let end = size.checked_add(8)?.min(pod.len());
    let (mut media, mut subtype, mut pixels, mut dimensions) = (None, None, None, None);
    let mut at = 16;
    while at + 16 <= end {
        let (key, length, mut kind) = (word(pod, at)?, word(pod, at + 8)? as usize, word(pod, at + 12)?);
        let mut value = at + 16;
        if kind == TYPE_CHOICE {
            // A fixed value may still be wrapped in a choice: its first value counts.
            kind = word(pod, value + 12)?;
            value += 16;
        }
        match (key, kind) {
            (FORMAT_MEDIA_TYPE, TYPE_ID) => media = word(pod, value),
            (FORMAT_MEDIA_SUBTYPE, TYPE_ID) => subtype = word(pod, value),
            (FORMAT_VIDEO_FORMAT, TYPE_ID) => pixels = PixelFormat::from_spa_id(word(pod, value)?),
            (FORMAT_VIDEO_SIZE, TYPE_RECTANGLE) => dimensions = Some((word(pod, value)?, word(pod, value + 4)?)),
            _ => {}
        }
        at = (at + 16).checked_add(length)?.next_multiple_of(8);
    }
    let (width, height) = dimensions?;
    let sized = (1..=MAX_SIDE).contains(&width) && (1..=MAX_SIDE).contains(&height);
    (media == Some(MEDIA_TYPE_VIDEO) && subtype == Some(MEDIA_SUBTYPE_RAW) && sized).then_some(VideoFormat { pixels: pixels?, width, height })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chosen(format: u32, width: u32, height: u32) -> Pod {
        Object::new(OBJECT_FORMAT, PARAM_FORMAT)
            .value(FORMAT_MEDIA_TYPE, TYPE_ID, &[MEDIA_TYPE_VIDEO])
            .value(FORMAT_MEDIA_SUBTYPE, TYPE_ID, &[MEDIA_SUBTYPE_RAW])
            .value(FORMAT_VIDEO_FORMAT, TYPE_ID, &[format])
            .value(FORMAT_VIDEO_SIZE, TYPE_RECTANGLE, &[width, height])
            .value(FORMAT_VIDEO_FRAMERATE, TYPE_FRACTION, &[0, 1])
            .finish()
    }

    #[test]
    fn negotiated_format_is_read() {
        for f in PixelFormat::ALL {
            let read = parse_format(&chosen(f.spa_id(), 2560, 1600).bytes());
            assert_eq!(read, Some(VideoFormat { pixels: f, width: 2560, height: 1600 }));
        }
        // Values wrapped in choices: the default (first) values are read.
        assert_eq!(parse_format(&offered_format().bytes()), Some(VideoFormat { pixels: PixelFormat::Bgrx, width: 1920, height: 1080 }));
    }

    #[test]
    fn unusable_formats_are_refused() {
        assert_eq!(parse_format(&chosen(2, 640, 480).bytes()), None, "I420 was not offered");
        assert_eq!(parse_format(&chosen(8, 0, 480).bytes()), None);
        assert_eq!(parse_format(&chosen(8, 640, MAX_SIDE + 1).bytes()), None);
        assert_eq!(parse_format(&wanted_params()[0].bytes()), None, "not a format");
        // Truncated anywhere: no panic.
        let whole = chosen(8, 640, 480).bytes();
        for n in 0..whole.len() {
            let _ = parse_format(&whole[..n]);
        }
    }

    #[test]
    fn pods_are_padded_and_sized() {
        for pod in wanted_params().iter().chain([&offered_format()]) {
            let bytes = pod.bytes();
            assert_eq!(word(&bytes, 0).unwrap() as usize + 8, bytes.len());
        }
    }
}
