//! Minimal Photoshop (PSD) reader and layer compositor of `texture.image_layers`
//! (docs/dev/td/psd.md).
//!
//! Every byte of the file is read through a bounds-checked cursor and every size is limited
//! before it is allocated: a damaged file gives a readable error, never a panic. RGB and
//! grayscale documents of 8 or 16 bits are read, with raw, RLE and ZIP channels. PSB, the other
//! color modes and the other depths are refused.

use std::cell::Cell;
use std::collections::HashMap;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};

use crate::files::FileStamp;

/// Largest image composited or decoded, in pixels (8192 x 8192).
const MAX_PIXELS: usize = 1 << 26;
/// Largest file read, in bytes: the PSD format itself stops at 2 GB.
const MAX_FILE: u64 = 2 << 30;
/// Deepest nesting of groups (each isolated group holds its own image while it is composited).
const MAX_DEPTH: usize = 16;
/// Largest memory held at once while one document is decoded: image buffers, decompressed
/// planes and the picture. Checked before each allocation, so that a damaged file with deep
/// groups on a large canvas is refused instead of exhausting the memory (see docs/dev/td/psd.md).
const MAX_MEMORY: usize = 3 << 30;

/// A layer or a group of a document, as listed to the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayerEntry {
    /// `Group/Layer`: the value to write in the `layer` parameter.
    pub path: String,
    pub group: bool,
    /// False if the layer itself is hidden in the document.
    pub visible: bool,
}

/// What to extract from a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Request {
    /// Empty: the merged image. Otherwise a path (`Group/Layer`) or a name.
    pub layer: String,
    /// Crop to the content instead of keeping the position in the document.
    pub crop: bool,
    /// Largest side accepted (the GPU limit).
    pub max_side: u32,
}

/// The extracted image: straight alpha, values of the file without color conversion.
pub(crate) struct Picture {
    pub width: u32,
    pub height: u32,
    /// Rgba16Float texels (16-bit document), otherwise Rgba8.
    pub wide: bool,
    pub bytes: Vec<u8>,
}

/// Result of [`load`]: the layers are listed even when the requested one cannot be given.
pub(crate) struct Loaded {
    pub width: u32,
    pub height: u32,
    pub depth: u16,
    pub layers: Arc<Vec<LayerEntry>>,
    pub picture: Result<Picture, String>,
}

/// Layers of the last read of each file, for the node details (MCP).
static LAYERS: Mutex<Option<HashMap<PathBuf, Arc<Vec<LayerEntry>>>>> = Mutex::new(None);

/// Layers of `path` (top to bottom) as last read by a node, without touching the disk.
pub fn cached_layers(path: &Path) -> Option<Arc<Vec<LayerEntry>>> {
    LAYERS.lock().unwrap_or_else(PoisonError::into_inner).as_ref()?.get(path).cloned()
}

fn damaged() -> String {
    projekt_i18n::t!("node.texture.image_layers.error.damaged")
}

/// Reads `path` and extracts what `request` asks for. Blocking: not for the render thread.
pub(crate) fn load(path: &Path, request: &Request) -> Result<Loaded, String> {
    let read_error = |e: std::io::Error| projekt_i18n::t!("node.texture.image_layers.error.read", path = path.display(), e = e);
    let file = std::fs::File::open(path).map_err(read_error)?;
    let size = file.metadata().map_err(read_error)?.len();
    if size > MAX_FILE {
        return Err(projekt_i18n::t!("node.texture.image_layers.error.file_too_large"));
    }
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(size as usize).map_err(|_| projekt_i18n::t!("node.texture.image_layers.error.memory"))?;
    file.take(MAX_FILE).read_to_end(&mut bytes).map_err(read_error)?;
    let document = Document::parse(&bytes)?;
    let mut layers = Vec::new();
    list(&document.layers, "", &mut layers);
    let layers = Arc::new(layers);
    LAYERS.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(HashMap::new).insert(path.to_path_buf(), layers.clone());
    let picture = document.extract(request);
    Ok(Loaded { width: document.width, height: document.height, depth: document.depth, layers, picture })
}

/// Key of a decoded image: the file, its stamp and the request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Key {
    pub path: PathBuf,
    pub stamp: FileStamp,
    pub request: Request,
}

/// Bounds-checked big-endian reader: a read past the end is an error.
#[derive(Clone, Copy)]
struct Cursor<'a> {
    data: &'a [u8],
}

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        if n > self.data.len() {
            return Err(damaged());
        }
        let (head, tail) = self.data.split_at(n);
        self.data = tail;
        Ok(head)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], String> {
        self.take(N)?.try_into().map_err(|_| damaged())
    }

    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.array::<1>()?[0])
    }

    fn u16(&mut self) -> Result<u16, String> {
        Ok(u16::from_be_bytes(self.array()?))
    }

    fn i16(&mut self) -> Result<i16, String> {
        Ok(i16::from_be_bytes(self.array()?))
    }

    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_be_bytes(self.array()?))
    }

    fn i32(&mut self) -> Result<i32, String> {
        Ok(i32::from_be_bytes(self.array()?))
    }

    /// A section preceded by its length on 4 bytes.
    fn section(&mut self) -> Result<Cursor<'a>, String> {
        let n = self.u32()? as usize;
        Ok(Cursor { data: self.take(n)? })
    }

    /// Next "additional layer information" block: `(key, data)`, `None` at the end.
    fn block(&mut self) -> Result<Option<([u8; 4], &'a [u8])>, String> {
        // Blocks are padded to 2 or 4 bytes depending on the writer: skip up to 3 bytes.
        let Some(start) = (0..4).find(|&i| matches!(self.data.get(i..i + 4), Some(b"8BIM" | b"8B64"))) else {
            return Ok(None);
        };
        self.take(start + 4)?;
        let key = self.array()?;
        let n = self.u32()? as usize;
        Ok(Some((key, self.take(n)?)))
    }
}

/// Rectangle in document coordinates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Rect {
    left: i64,
    top: i64,
    width: usize,
    height: usize,
}

impl Rect {
    /// From the `top, left, bottom, right` fields of the file.
    fn read(c: &mut Cursor<'_>) -> Result<Self, String> {
        let (top, left, bottom, right) = (i64::from(c.i32()?), i64::from(c.i32()?), i64::from(c.i32()?), i64::from(c.i32()?));
        if bottom < top || right < left {
            return Err(damaged());
        }
        Ok(Rect { left, top, width: (right - left) as usize, height: (bottom - top) as usize })
    }

    fn right(self) -> i64 {
        self.left + self.width as i64
    }

    fn bottom(self) -> i64 {
        self.top + self.height as i64
    }

    fn area(self) -> Result<usize, String> {
        self.width.checked_mul(self.height).filter(|&n| n <= MAX_PIXELS).ok_or_else(|| projekt_i18n::t!("node.texture.image_layers.error.memory"))
    }

    fn intersect(self, o: Rect) -> Rect {
        let (left, top) = (self.left.max(o.left), self.top.max(o.top));
        let (right, bottom) = (self.right().min(o.right()), self.bottom().min(o.bottom()));
        Rect { left, top, width: (right - left).max(0) as usize, height: (bottom - top).max(0) as usize }
    }

    fn union(self, o: Rect) -> Rect {
        if self.width == 0 || self.height == 0 {
            return o;
        }
        if o.width == 0 || o.height == 0 {
            return self;
        }
        let (left, top) = (self.left.min(o.left), self.top.min(o.top));
        let (right, bottom) = (self.right().max(o.right()), self.bottom().max(o.bottom()));
        Rect { left, top, width: (right - left) as usize, height: (bottom - top) as usize }
    }
}

struct Mask<'a> {
    rect: Rect,
    /// Value outside the rectangle.
    outside: u8,
    data: &'a [u8],
}

struct Layer<'a> {
    name: String,
    hidden: bool,
    /// Opacity times fill opacity.
    opacity: f32,
    blend: [u8; 4],
    clipped: bool,
    rect: Rect,
    /// `(channel id, compression and data)`.
    channels: Vec<(i16, &'a [u8])>,
    mask: Option<Mask<'a>>,
    /// `Some` for a group, bottom to top.
    children: Option<Vec<Layer<'a>>>,
}

/// Role of a record in the group structure.
enum Section {
    Layer,
    GroupStart,
    GroupEnd,
}

struct Document<'a> {
    width: u32,
    height: u32,
    depth: u16,
    gray: bool,
    channels: usize,
    /// Bottom to top.
    layers: Vec<Layer<'a>>,
    /// The merged image has a transparency channel.
    merged_alpha: bool,
    merged: Cursor<'a>,
    budget: Budget,
}

impl<'a> Document<'a> {
    fn parse(bytes: &'a [u8]) -> Result<Self, String> {
        Self::parse_within(bytes, MAX_MEMORY)
    }

    /// Like [`Document::parse`], with `limit` bytes of memory for the whole decoding.
    fn parse_within(bytes: &'a [u8], limit: usize) -> Result<Self, String> {
        let mut c = Cursor { data: bytes };
        if c.take(4).ok() != Some(b"8BPS") {
            return Err(projekt_i18n::t!("node.texture.image_layers.error.not_psd"));
        }
        match c.u16()? {
            1 => {}
            2 => return Err(projekt_i18n::t!("node.texture.image_layers.error.psb")),
            _ => return Err(damaged()),
        }
        c.take(6)?;
        let channels = usize::from(c.u16()?);
        let (height, width) = (c.u32()?, c.u32()?);
        let depth = c.u16()?;
        let mode = c.u16()?;
        let gray = match mode {
            1 => true,
            3 => false,
            _ => {
                let name = match mode {
                    0 => "Bitmap",
                    2 => "Indexed",
                    4 => "CMYK",
                    7 => "Multichannel",
                    8 => "Duotone",
                    9 => "Lab",
                    _ => "?",
                };
                return Err(projekt_i18n::t!("node.texture.image_layers.error.color_mode", mode = name));
            }
        };
        if !matches!(depth, 8 | 16) {
            return Err(projekt_i18n::t!("node.texture.image_layers.error.depth", depth = depth));
        }
        if width == 0 || height == 0 || channels < if gray { 1 } else { 3 } || channels > 56 {
            return Err(damaged());
        }
        c.section()?; // color mode data
        c.section()?; // image resources
        let mut layer_and_mask = c.section()?;
        let mut layers = Vec::new();
        let mut merged_alpha = false;
        if !layer_and_mask.data.is_empty() {
            let info = layer_and_mask.section()?;
            if !info.data.is_empty() {
                (layers, merged_alpha) = read_layers(info)?;
            }
            if !layer_and_mask.data.is_empty() {
                layer_and_mask.section()?; // global layer mask
                // 16-bit documents keep their layers in an `Lr16` block.
                while let Some((key, data)) = layer_and_mask.block()? {
                    if matches!(&key, b"Lr16" | b"Layr") && layers.is_empty() {
                        (layers, merged_alpha) = read_layers(Cursor { data })?;
                    }
                }
            }
        }
        Ok(Document { width, height, depth, gray, channels, layers, merged_alpha, merged: c, budget: Budget::new(limit) })
    }

    fn row_bytes(&self, width: usize) -> usize {
        width * usize::from(self.depth / 8)
    }

    /// Sample `i` of a decompressed plane, from 0 to 1.
    fn sample(&self, plane: &[u8], i: usize) -> f32 {
        if self.depth == 8 {
            plane.get(i).map_or(0.0, |&v| f32::from(v) / 255.0)
        } else {
            plane.get(2 * i..2 * i + 2).map_or(0.0, |b| f32::from(u16::from_be_bytes([b[0], b[1]])) / 65535.0)
        }
    }

    /// Decompressed plane of one channel of a layer (compression code first).
    fn plane(&self, data: &[u8], width: usize, height: usize) -> Result<Vec<u8>, String> {
        let mut c = Cursor { data };
        match c.u16()? {
            1 => {
                let counts = c.take(height * 2)?;
                unpack(counts, &mut c, self.row_bytes(width), height)
            }
            compression => self.unpacked_plane(compression, c.data, width, height),
        }
    }

    /// Raw or ZIP data of `height` rows.
    fn unpacked_plane(&self, compression: u16, data: &[u8], width: usize, height: usize) -> Result<Vec<u8>, String> {
        let row = self.row_bytes(width);
        let size = row.checked_mul(height).ok_or_else(damaged)?;
        match compression {
            0 => Ok(data.get(..size).ok_or_else(damaged)?.to_vec()),
            2 | 3 => {
                let mut out = alloc(size, 0u8)?;
                flate2::read::ZlibDecoder::new(data).read_exact(&mut out).map_err(|_| damaged())?;
                if compression == 3 && row > 0 {
                    for line in out.chunks_exact_mut(row) {
                        if self.depth == 8 {
                            for i in 1..line.len() {
                                line[i] = line[i].wrapping_add(line[i - 1]);
                            }
                        } else {
                            let mut previous = 0u16;
                            for v in line.chunks_exact_mut(2) {
                                previous = previous.wrapping_add(u16::from_be_bytes([v[0], v[1]]));
                                v.copy_from_slice(&previous.to_be_bytes());
                            }
                        }
                    }
                }
                Ok(out)
            }
            _ => Err(damaged()),
        }
    }

    /// Pixels of a layer inside `clip`.
    fn pixels(&self, layer: &Layer<'a>, clip: Rect) -> Result<Buffer, String> {
        let rect = layer.rect.intersect(clip);
        let mut buffer = Buffer::new(&self.budget, rect)?;
        if rect.width == 0 || rect.height == 0 {
            return Ok(buffer);
        }
        layer.rect.area()?;
        let (w, h) = (layer.rect.width, layer.rect.height);
        // Every channel is decompressed as a whole plane, kept until the pixels are copied.
        let _planes = self.budget.charge(layer.channels.len() * self.row_bytes(w) * h)?;
        let color = |id: i16| {
            let data = layer.channels.iter().find(|(i, _)| *i == id).map(|(_, d)| *d);
            data.map(|d| self.plane(d, w, h)).transpose()
        };
        let red = color(0)?.ok_or_else(damaged)?;
        let (green, blue) = if self.gray { (None, None) } else { (Some(color(1)?.ok_or_else(damaged)?), Some(color(2)?.ok_or_else(damaged)?)) };
        let alpha = color(-1)?;
        for y in 0..rect.height {
            let source = (rect.top - layer.rect.top) as usize + y;
            for x in 0..rect.width {
                let i = source * w + (rect.left - layer.rect.left) as usize + x;
                let r = self.sample(&red, i);
                buffer.px[y * rect.width + x] = [
                    r,
                    green.as_ref().map_or(r, |p| self.sample(p, i)),
                    blue.as_ref().map_or(r, |p| self.sample(p, i)),
                    alpha.as_ref().map_or(1.0, |p| self.sample(p, i)),
                ];
            }
        }
        Ok(buffer)
    }

    /// Multiplies the alpha of `buffer` by the mask of `layer`.
    fn apply_mask(&self, layer: &Layer<'a>, buffer: &mut Buffer) -> Result<(), String> {
        let Some(mask) = &layer.mask else { return Ok(()) };
        mask.rect.area()?;
        let _plane = self.budget.charge(self.row_bytes(mask.rect.width) * mask.rect.height)?;
        let plane = self.plane(mask.data, mask.rect.width, mask.rect.height)?;
        let outside = f32::from(mask.outside) / 255.0;
        let (rect, m) = (buffer.rect, mask.rect);
        for y in 0..rect.height {
            let my = rect.top + y as i64 - m.top;
            for x in 0..rect.width {
                let mx = rect.left + x as i64 - m.left;
                let v = if mx >= 0 && my >= 0 && (mx as usize) < m.width && (my as usize) < m.height {
                    self.sample(&plane, my as usize * m.width + mx as usize)
                } else {
                    outside
                };
                buffer.px[y * rect.width + x][3] *= v;
            }
        }
        Ok(())
    }

    /// Image of a layer or group alone, masked, before its opacity and blend mode.
    fn render(&self, layer: &Layer<'a>, canvas: Rect) -> Result<Buffer, String> {
        let mut buffer = match &layer.children {
            Some(children) => {
                let mut b = Buffer::new(&self.budget, canvas)?;
                self.composite(children, &mut b)?;
                b
            }
            None => self.pixels(layer, canvas)?,
        };
        self.apply_mask(layer, &mut buffer)?;
        Ok(buffer)
    }

    /// Draws `layer`, with the layers clipped to it, over `target`.
    fn draw(&self, layer: &Layer<'a>, clipped: &[Layer<'a>], target: &mut Buffer) -> Result<(), String> {
        match &layer.children {
            // Pass through: the children blend with what is below the group.
            Some(children) if &layer.blend == b"pass" && clipped.is_empty() => {
                let mut through = target.duplicate(&self.budget)?;
                self.composite(children, &mut through)?;
                let mut weight = Buffer::new(&self.budget, target.rect)?;
                weight.px.fill([0.0, 0.0, 0.0, layer.opacity]);
                self.apply_mask(layer, &mut weight)?;
                for ((below, above), w) in target.px.iter_mut().zip(&through.px).zip(&weight.px) {
                    *below = mix(*below, *above, w[3]);
                }
            }
            _ => {
                let mut source = self.render(layer, target.rect)?;
                for c in clipped.iter().filter(|c| !c.hidden) {
                    let above = self.render(c, source.rect)?;
                    source.blend(&above, c.opacity, c.blend, true);
                }
                target.blend(&source, layer.opacity, layer.blend, false);
            }
        }
        Ok(())
    }

    /// Visible layers of `layers` (bottom to top) over `target`.
    fn composite(&self, layers: &[Layer<'a>], target: &mut Buffer) -> Result<(), String> {
        let mut i = 0;
        while i < layers.len() {
            let mut end = i + 1;
            while end < layers.len() && layers[end].clipped {
                end += 1;
            }
            if !layers[i].hidden {
                self.draw(&layers[i], &layers[i + 1..end], target)?;
            }
            i = end;
        }
        Ok(())
    }

    /// The merged image stored at the end of the file.
    fn merged(&self) -> Result<Buffer, String> {
        let rect = self.rect();
        let mut buffer = Buffer::new(&self.budget, rect)?;
        let (w, h) = (rect.width, rect.height);
        let colors = if self.gray { 1 } else { 3 };
        let used = colors + usize::from(self.merged_alpha && self.channels > colors);
        let mut c = self.merged;
        let compression = c.u16()?;
        let row = self.row_bytes(w);
        // All the planes of the merged image are decoded at once.
        let _planes = self.budget.charge(used * row * h)?;
        let planes: Vec<Vec<u8>> = if compression == 1 {
            let counts = c.take(self.channels * h * 2)?;
            counts.chunks_exact(h * 2).take(used).map(|counts| unpack(counts, &mut c, row, h)).collect::<Result<_, _>>()?
        } else if compression == 0 {
            (0..used).map(|_| c.take(row * h).map(<[u8]>::to_vec)).collect::<Result<_, _>>()?
        } else {
            // ZIP: one stream holding every channel.
            let rows = h.checked_mul(used).ok_or_else(damaged)?;
            let all = self.unpacked_plane(compression, c.data, w, rows)?;
            all.chunks_exact(row * h).map(<[u8]>::to_vec).collect()
        };
        for (i, px) in buffer.px.iter_mut().enumerate() {
            let value = |p: usize| planes.get(p).map_or(0.0, |plane| self.sample(plane, i));
            let alpha = if used > colors { value(colors) } else { 1.0 };
            let mut rgb = if self.gray { [value(0); 3] } else { [value(0), value(1), value(2)] };
            // Photoshop stores the transparent merged image matted on white: undo it.
            if alpha > 0.0 && alpha < 1.0 {
                rgb = rgb.map(|v| ((v - (1.0 - alpha)) / alpha).clamp(0.0, 1.0));
            }
            *px = [rgb[0], rgb[1], rgb[2], alpha];
        }
        Ok(buffer)
    }

    fn rect(&self) -> Rect {
        Rect { left: 0, top: 0, width: self.width as usize, height: self.height as usize }
    }

    fn check_size(&self, rect: Rect, max_side: u32) -> Result<(), String> {
        let max = max_side as usize;
        if rect.width > max || rect.height > max || rect.area().is_err() {
            return Err(projekt_i18n::t!("node.texture.image_layers.error.too_large", width = rect.width, height = rect.height, max = max));
        }
        Ok(())
    }

    fn extract(&self, request: &Request) -> Result<Picture, String> {
        let buffer = if request.layer.is_empty() {
            self.check_size(self.rect(), request.max_side)?;
            self.merged()?
        } else {
            let layer = find(&self.layers, &request.layer)
                .ok_or_else(|| projekt_i18n::t!("node.texture.image_layers.error.missing_layer", name = request.layer))?;
            let canvas = if request.crop { content(layer) } else { self.rect() };
            self.check_size(canvas, request.max_side)?;
            let mut buffer = Buffer::new(&self.budget, canvas)?;
            // Chosen explicitly: drawn even when hidden in the document.
            self.draw(layer, &[], &mut buffer)?;
            buffer
        };
        let rect = if request.crop { buffer.opaque_bounds() } else { buffer.rect };
        self.picture(&buffer, rect)
    }

    /// Texels of the part `rect` of `buffer` (one transparent pixel when `rect` is empty).
    fn picture(&self, buffer: &Buffer, rect: Rect) -> Result<Picture, String> {
        let wide = self.depth == 16;
        let (width, height) = (rect.width.max(1), rect.height.max(1));
        let texel = if wide { 8 } else { 4 };
        let _picture = self.budget.charge(width * height * texel)?;
        let mut bytes = alloc(width * height * texel, 0u8)?;
        for y in 0..rect.height {
            let start = (rect.top - buffer.rect.top) as usize + y;
            let start = start * buffer.rect.width + (rect.left - buffer.rect.left) as usize;
            for (x, px) in buffer.px[start..start + rect.width].iter().enumerate() {
                let out = &mut bytes[(y * width + x) * texel..][..texel];
                if wide {
                    for (o, v) in out.chunks_exact_mut(2).zip(px) {
                        o.copy_from_slice(&crate::splat_render::f32_to_f16(*v).to_le_bytes());
                    }
                } else {
                    for (o, v) in out.iter_mut().zip(px) {
                        *o = (v.clamp(0.0, 1.0) * 255.0).round() as u8;
                    }
                }
            }
        }
        Ok(Picture { width: width as u32, height: height as u32, wide, bytes })
    }
}

/// Memory of one decoding: the bytes held by its buffers and planes, and the limit.
#[derive(Clone)]
struct Budget {
    limit: usize,
    used: Rc<Cell<usize>>,
}

/// Bytes of a [`Budget`] held until it is dropped.
struct Charge {
    used: Rc<Cell<usize>>,
    bytes: usize,
}

impl Budget {
    fn new(limit: usize) -> Self {
        Budget { limit, used: Rc::new(Cell::new(0)) }
    }

    /// Holds `bytes` more, or refuses them before anything is allocated.
    fn charge(&self, bytes: usize) -> Result<Charge, String> {
        let total = self.used.get().checked_add(bytes).filter(|&t| t <= self.limit);
        let total = total.ok_or_else(|| projekt_i18n::t!("node.texture.image_layers.error.budget", max = self.limit >> 30))?;
        self.used.set(total);
        Ok(Charge { used: self.used.clone(), bytes })
    }
}

impl Drop for Charge {
    fn drop(&mut self) {
        self.used.set(self.used.get() - self.bytes);
    }
}

fn alloc<T: Clone>(n: usize, value: T) -> Result<Vec<T>, String> {
    let mut v = Vec::new();
    v.try_reserve_exact(n).map_err(|_| projekt_i18n::t!("node.texture.image_layers.error.memory"))?;
    v.resize(n, value);
    Ok(v)
}

/// PackBits rows: `counts` gives the compressed size of each row, read from `c`.
fn unpack(counts: &[u8], c: &mut Cursor<'_>, row: usize, height: usize) -> Result<Vec<u8>, String> {
    let size = row.checked_mul(height).ok_or_else(damaged)?;
    let mut out = Vec::new();
    out.try_reserve_exact(size).map_err(|_| projekt_i18n::t!("node.texture.image_layers.error.memory"))?;
    for count in counts.chunks_exact(2) {
        let mut packed = Cursor { data: c.take(usize::from(u16::from_be_bytes([count[0], count[1]])))? };
        let end = out.len() + row;
        while out.len() < end {
            let n = packed.u8()? as i8;
            if n >= 0 {
                out.extend_from_slice(packed.take(n as usize + 1)?);
            } else if n != -128 {
                let value = packed.u8()?;
                out.resize(out.len() + 1 + n.unsigned_abs() as usize, value);
            }
            if out.len() > end {
                return Err(damaged());
            }
        }
    }
    if out.len() != size {
        return Err(damaged());
    }
    Ok(out)
}

/// Layer records then their channel data. Returns the tree (bottom to top) and whether the
/// merged image has a transparency channel (negative layer count).
fn read_layers(mut c: Cursor<'_>) -> Result<(Vec<Layer<'_>>, bool), String> {
    let count = c.i16()?;
    let mut records = Vec::new();
    for _ in 0..count.unsigned_abs() {
        records.push(read_record(&mut c)?);
    }
    for record in &mut records {
        for k in 0..record.lengths.len() {
            let (id, length) = record.lengths[k];
            let data = c.take(length)?;
            match id {
                -2 => {
                    if let Some(mask) = &mut record.layer.mask {
                        mask.data = data;
                    }
                }
                -1..=2 => record.layer.channels.push((id, data)),
                _ => {}
            }
        }
        // A mask without its channel is ignored.
        if record.layer.mask.as_ref().is_some_and(|m| m.data.is_empty()) {
            record.layer.mask = None;
        }
    }
    let mut stack: Vec<Vec<Layer<'_>>> = vec![Vec::new()];
    for record in records {
        let mut layer = record.layer;
        match record.section {
            // The hidden divider at the bottom of a group opens it.
            Section::GroupEnd => {
                if stack.len() > MAX_DEPTH {
                    return Err(projekt_i18n::t!("node.texture.image_layers.error.too_deep", max = MAX_DEPTH));
                }
                stack.push(Vec::new());
                continue;
            }
            Section::GroupStart => {
                if stack.len() < 2 {
                    return Err(damaged());
                }
                layer.children = stack.pop();
            }
            Section::Layer => {}
        }
        stack.last_mut().ok_or_else(damaged)?.push(layer);
    }
    match (stack.pop(), stack.is_empty()) {
        (Some(layers), true) => Ok((layers, count < 0)),
        _ => Err(damaged()),
    }
}

struct Record<'a> {
    layer: Layer<'a>,
    section: Section,
    lengths: Vec<(i16, usize)>,
}

fn read_record<'a>(c: &mut Cursor<'a>) -> Result<Record<'a>, String> {
    let rect = Rect::read(c)?;
    let channel_count = c.u16()?;
    if channel_count > 56 {
        return Err(damaged());
    }
    let mut lengths = Vec::new();
    for _ in 0..channel_count {
        lengths.push((c.i16()?, c.u32()? as usize));
    }
    if &c.array::<4>()? != b"8BIM" {
        return Err(damaged());
    }
    let mut blend: [u8; 4] = c.array()?;
    let opacity = c.u8()?;
    let clipped = c.u8()? != 0;
    let flags = c.u8()?;
    c.u8()?;
    let mut extra = c.section()?;

    let mut mask = None;
    let mut mask_data = extra.section()?;
    if mask_data.data.len() >= 18 {
        let rect = Rect::read(&mut mask_data)?;
        let outside = mask_data.u8()?;
        if mask_data.u8()? & 2 == 0 {
            mask = Some(Mask { rect, outside, data: &[] });
        }
    }
    extra.section()?; // blending ranges
    let length = usize::from(extra.u8()?);
    let mut name = String::from_utf8_lossy(extra.take(length)?).into_owned();
    // The Pascal string is padded to 4 bytes, length byte included.
    let padding = (4 - (length + 1) % 4) % 4;
    extra.take(padding.min(extra.data.len()))?;

    let mut section = Section::Layer;
    let mut fill = 255;
    while let Some((key, data)) = extra.block()? {
        let mut d = Cursor { data };
        match &key {
            b"luni" => {
                let n = d.u32()? as usize;
                let units = d.take(n.checked_mul(2).ok_or_else(damaged)?)?;
                let units: Vec<u16> = units.chunks_exact(2).map(|b| u16::from_be_bytes([b[0], b[1]])).collect();
                name = String::from_utf16_lossy(&units).trim_end_matches('\0').to_string();
            }
            b"lsct" | b"lsdk" => {
                section = match d.u32()? {
                    1 | 2 => Section::GroupStart,
                    3 => Section::GroupEnd,
                    _ => Section::Layer,
                };
                // The blend mode of a group is here ("pass" for pass through).
                if d.data.len() >= 8 {
                    d.take(4)?;
                    blend = d.array()?;
                }
            }
            b"iOpa" => fill = d.u8()?,
            _ => {}
        }
    }
    let layer = Layer {
        name,
        hidden: flags & 2 != 0,
        opacity: f32::from(opacity) / 255.0 * f32::from(fill) / 255.0,
        blend,
        clipped,
        rect,
        channels: Vec::new(),
        mask,
        children: None,
    };
    Ok(Record { layer, section, lengths })
}

fn join(parent: &str, name: &str) -> String {
    if parent.is_empty() { name.to_string() } else { format!("{parent}/{name}") }
}

/// Entries from top to bottom, as in the layers panel of Photoshop.
fn list(layers: &[Layer<'_>], parent: &str, out: &mut Vec<LayerEntry>) {
    for layer in layers.iter().rev() {
        let path = join(parent, &layer.name);
        out.push(LayerEntry { path: path.clone(), group: layer.children.is_some(), visible: !layer.hidden });
        if let Some(children) = &layer.children {
            list(children, &path, out);
        }
    }
}

/// The topmost layer of this path, otherwise the topmost one of this name.
fn find<'l, 'a>(layers: &'l [Layer<'a>], wanted: &str) -> Option<&'l Layer<'a>> {
    fn search<'l, 'a>(layers: &'l [Layer<'a>], parent: &str, matches: &dyn Fn(&str, &str) -> bool) -> Option<&'l Layer<'a>> {
        layers.iter().rev().find_map(|layer| {
            let path = join(parent, &layer.name);
            if matches(&path, &layer.name) {
                return Some(layer);
            }
            search(layer.children.as_deref()?, &path, matches)
        })
    }
    search(layers, "", &|path, _| path == wanted).or_else(|| search(layers, "", &|_, name| name == wanted))
}

/// Rectangle holding what a layer or group can draw.
fn content(layer: &Layer<'_>) -> Rect {
    match &layer.children {
        Some(children) => children.iter().filter(|c| !c.hidden).fold(Rect::default(), |r, c| r.union(content(c))),
        None => layer.rect,
    }
}

/// An image being composited: straight alpha, 0 to 1. Its memory is charged to the budget
/// until it is dropped.
struct Buffer {
    rect: Rect,
    px: Vec<[f32; 4]>,
    _charge: Charge,
}

impl Buffer {
    fn new(budget: &Budget, rect: Rect) -> Result<Self, String> {
        let n = rect.area()?;
        let charge = budget.charge(n * std::mem::size_of::<[f32; 4]>())?;
        Ok(Buffer { rect, px: alloc(n, [0.0; 4])?, _charge: charge })
    }

    fn duplicate(&self, budget: &Budget) -> Result<Self, String> {
        let mut copy = Buffer::new(budget, self.rect)?;
        copy.px.copy_from_slice(&self.px);
        Ok(copy)
    }

    /// Composites `source` over this image. `atop`: clipping, the alpha of this image is kept.
    fn blend(&mut self, source: &Buffer, opacity: f32, mode: [u8; 4], atop: bool) {
        let overlap = self.rect.intersect(source.rect);
        for y in overlap.top..overlap.bottom() {
            for x in overlap.left..overlap.right() {
                let i = (y - self.rect.top) as usize * self.rect.width + (x - self.rect.left) as usize;
                let j = (y - source.rect.top) as usize * source.rect.width + (x - source.rect.left) as usize;
                let (below, above) = (self.px[i], source.px[j]);
                let source_alpha = above[3] * opacity;
                let below_alpha = below[3];
                if source_alpha <= 0.0 || (atop && below_alpha <= 0.0) {
                    continue;
                }
                let alpha = if atop { below_alpha } else { source_alpha + below_alpha * (1.0 - source_alpha) };
                let mut out = [0.0, 0.0, 0.0, alpha];
                for c in 0..3 {
                    let (b, s) = (below[c], above[c]);
                    out[c] = if atop {
                        b + (blend_channel(mode, b, s) - b) * source_alpha
                    } else {
                        let mixed = s + (blend_channel(mode, b, s) - s) * below_alpha;
                        (mixed * source_alpha + b * below_alpha * (1.0 - source_alpha)) / alpha
                    };
                }
                self.px[i] = out;
            }
        }
    }

    /// Smallest rectangle holding every pixel that is not fully transparent.
    fn opaque_bounds(&self) -> Rect {
        let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
        for (i, px) in self.px.iter().enumerate() {
            if px[3] > 0.0 {
                let (x, y) = (i % self.rect.width, i / self.rect.width);
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
            }
        }
        if x1 == 0 {
            return Rect { left: self.rect.left, top: self.rect.top, width: 0, height: 0 };
        }
        Rect { left: self.rect.left + x0 as i64, top: self.rect.top + y0 as i64, width: x1 - x0, height: y1 - y0 }
    }
}

/// Linear interpolation of two straight alpha colors.
fn mix(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let alpha = a[3] + (b[3] - a[3]) * t;
    if alpha <= 0.0 {
        return [0.0; 4];
    }
    let c = |i: usize| (a[i] * a[3] * (1.0 - t) + b[i] * b[3] * t) / alpha;
    [c(0), c(1), c(2), alpha]
}

/// Blend modes of Photoshop on one channel; the modes not listed blend as normal.
fn blend_channel(mode: [u8; 4], b: f32, s: f32) -> f32 {
    let screen = |b: f32, s: f32| b + s - b * s;
    let hard_light = |b: f32, s: f32| if s <= 0.5 { 2.0 * b * s } else { screen(b, 2.0 * s - 1.0) };
    match &mode {
        b"mul " => b * s,
        b"scrn" => screen(b, s),
        b"over" => hard_light(s, b),
        b"hLit" => hard_light(b, s),
        b"sLit" => {
            if s <= 0.5 {
                b - (1.0 - 2.0 * s) * b * (1.0 - b)
            } else {
                let d = if b <= 0.25 { ((16.0 * b - 12.0) * b + 4.0) * b } else { b.sqrt() };
                b + (2.0 * s - 1.0) * (d - b)
            }
        }
        b"dark" => b.min(s),
        b"lite" => b.max(s),
        b"div " => {
            if b <= 0.0 { 0.0 } else if s >= 1.0 { 1.0 } else { (b / (1.0 - s)).min(1.0) }
        }
        b"idiv" => {
            if b >= 1.0 { 1.0 } else if s <= 0.0 { 0.0 } else { 1.0 - ((1.0 - b) / s).min(1.0) }
        }
        b"lddg" => (b + s).min(1.0),
        b"lbrn" => (b + s - 1.0).max(0.0),
        b"diff" => (b - s).abs(),
        b"smud" => b + s - 2.0 * b * s,
        b"fsub" => (b - s).max(0.0),
        b"fdiv" => {
            if s <= 0.0 { 1.0 } else { (b / s).min(1.0) }
        }
        _ => s,
    }
}

/// PSD files built byte by byte for the tests.
#[cfg(test)]
pub(crate) mod fixtures {
    use std::io::Write as _;

    /// One layer of a test file, or a group boundary.
    #[derive(Clone)]
    pub struct TestLayer {
        pub name: &'static str,
        /// `left, top, width, height`.
        pub rect: (i32, i32, u32, u32),
        pub color: [u8; 4],
        pub opacity: u8,
        pub hidden: bool,
        pub blend: &'static [u8; 4],
        pub clipped: bool,
        /// Section divider type (1: group, 3: end of group).
        pub section: Option<u32>,
    }

    pub fn layer(name: &'static str, rect: (i32, i32, u32, u32), color: [u8; 4]) -> TestLayer {
        TestLayer { name, rect, color, opacity: 255, hidden: false, blend: b"norm", clipped: false, section: None }
    }

    pub fn group_end() -> TestLayer {
        TestLayer { section: Some(3), ..layer("</Layer group>", (0, 0, 0, 0), [0; 4]) }
    }

    pub fn group(name: &'static str, blend: &'static [u8; 4]) -> TestLayer {
        TestLayer { section: Some(1), blend, ..layer(name, (0, 0, 0, 0), [0; 4]) }
    }

    #[derive(Clone, Copy)]
    pub struct Format {
        pub depth: u16,
        /// 0 raw, 1 RLE, 2 ZIP, 3 ZIP with prediction.
        pub compression: u16,
    }

    pub const RLE8: Format = Format { depth: 8, compression: 1 };

    fn samples(v: u8, n: usize, depth: u16) -> Vec<u8> {
        // In 16 bits, `v * 257` has its two bytes equal to `v`.
        vec![v; n * usize::from(depth / 8)]
    }

    /// Compressed rows of a uniform plane: `(RLE row sizes, data)`.
    fn compress(v: u8, width: usize, height: usize, f: Format) -> (Vec<u8>, Vec<u8>) {
        let row = samples(v, width, f.depth);
        match f.compression {
            1 => {
                let mut packed = Vec::new();
                for chunk in row.chunks(128) {
                    if chunk.len() == 1 {
                        packed.extend([0, v]);
                    } else {
                        packed.extend([(1i16 - chunk.len() as i16) as u8, v]);
                    }
                }
                let counts = (packed.len() as u16).to_be_bytes().repeat(height);
                (counts, packed.repeat(height))
            }
            0 => (Vec::new(), row.repeat(height)),
            compression => {
                let mut data = row.repeat(height);
                if compression == 3 && !row.is_empty() {
                    for line in data.chunks_mut(row.len()) {
                        if f.depth == 8 {
                            for i in (1..line.len()).rev() {
                                line[i] = line[i].wrapping_sub(line[i - 1]);
                            }
                        } else {
                            // Uniform row: every difference after the first sample is zero.
                            line[2..].fill(0);
                        }
                    }
                }
                let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
                encoder.write_all(&data).unwrap();
                (Vec::new(), encoder.finish().unwrap())
            }
        }
    }

    fn section(out: &mut Vec<u8>, body: &[u8]) {
        out.extend((body.len() as u32).to_be_bytes());
        out.extend(body);
    }

    fn layer_info(layers: &[TestLayer], f: Format) -> Vec<u8> {
        let mut info = Vec::new();
        // Negative: the merged image has a transparency channel.
        info.extend((-(layers.len() as i16)).to_be_bytes());
        let mut pixels = Vec::new();
        for l in layers {
            let (left, top, width, height) = l.rect;
            for v in [top, left, top + height as i32, left + width as i32] {
                info.extend(v.to_be_bytes());
            }
            info.extend(4u16.to_be_bytes());
            for (id, v) in [(0i16, l.color[0]), (1, l.color[1]), (2, l.color[2]), (-1, l.color[3])] {
                let (counts, data) = compress(v, width as usize, height as usize, f);
                info.extend(id.to_be_bytes());
                info.extend((2 + counts.len() as u32 + data.len() as u32).to_be_bytes());
                pixels.extend(f.compression.to_be_bytes());
                pixels.extend(counts);
                pixels.extend(data);
            }
            info.extend(b"8BIM");
            info.extend(l.blend);
            info.extend([l.opacity, u8::from(l.clipped), if l.hidden { 2 } else { 0 }, 0]);
            let mut extra = vec![0; 8]; // no mask, no blending ranges
            let mut name = vec![l.name.len() as u8];
            name.extend(l.name.as_bytes());
            name.resize(name.len().next_multiple_of(4), 0);
            extra.extend(name);
            let mut unicode = Vec::new();
            unicode.extend((l.name.encode_utf16().count() as u32).to_be_bytes());
            unicode.extend(l.name.encode_utf16().flat_map(u16::to_be_bytes));
            extra.extend(b"8BIMluni");
            section(&mut extra, &unicode);
            if let Some(kind) = l.section {
                let mut divider = kind.to_be_bytes().to_vec();
                divider.extend(b"8BIM");
                divider.extend(l.blend);
                extra.extend(b"8BIMlsct");
                section(&mut extra, &divider);
            }
            section(&mut info, &extra);
        }
        info.extend(pixels);
        info.resize(info.len().next_multiple_of(4), 0);
        info
    }

    /// A RGB document: `layers` from bottom to top, a merged image of one color.
    pub fn psd(width: u32, height: u32, f: Format, layers: &[TestLayer], merged: [u8; 4]) -> Vec<u8> {
        let mut out = b"8BPS\x00\x01\0\0\0\0\0\0".to_vec();
        out.extend(4u16.to_be_bytes());
        out.extend(height.to_be_bytes());
        out.extend(width.to_be_bytes());
        out.extend(f.depth.to_be_bytes());
        out.extend(3u16.to_be_bytes());
        section(&mut out, &[]);
        section(&mut out, &[]);
        let mut body = Vec::new();
        if f.depth == 16 {
            section(&mut body, &[]);
            section(&mut body, &[]);
            body.extend(b"8BIMLr16");
            section(&mut body, &layer_info(layers, f));
        } else {
            section(&mut body, &layer_info(layers, f));
            section(&mut body, &[]);
        }
        section(&mut out, &body);
        out.extend(f.compression.to_be_bytes());
        let planes = merged.map(|v| compress(v, width as usize, height as usize, f));
        match f.compression {
            0 | 1 => {
                planes.iter().for_each(|(counts, _)| out.extend(counts));
                planes.iter().for_each(|(_, data)| out.extend(data));
            }
            _ => {
                let all: Vec<u8> = merged.iter().flat_map(|&v| samples(v, (width * height) as usize, f.depth)).collect();
                let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
                if f.compression == 3 {
                    out.truncate(out.len() - 2);
                    out.extend(2u16.to_be_bytes());
                }
                encoder.write_all(&all).unwrap();
                out.extend(encoder.finish().unwrap());
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::*;
    use super::*;

    const RED: [u8; 4] = [255, 0, 0, 255];
    const GREEN: [u8; 4] = [0, 255, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];

    /// 8x4 document: red background, a group of a green square (left) and a hidden blue one.
    fn sample(f: Format) -> Vec<u8> {
        let layers = [
            layer("Background", (0, 0, 8, 4), RED),
            group_end(),
            layer("Green", (1, 1, 2, 2), GREEN),
            TestLayer { hidden: true, ..layer("Blue", (4, 0, 2, 2), BLUE) },
            group("Décor", b"pass"),
        ];
        psd(8, 4, f, &layers, [10, 20, 30, 255])
    }

    fn get(bytes: &[u8], layer: &str, crop: bool) -> Result<Picture, String> {
        Document::parse(bytes)?.extract(&Request { layer: layer.into(), crop, max_side: 8192 })
    }

    fn pixel(p: &Picture, x: u32, y: u32) -> [u8; 4] {
        let texel = if p.wide { 8 } else { 4 };
        let t = &p.bytes[((y * p.width + x) * texel) as usize..][..texel as usize];
        if p.wide {
            std::array::from_fn(|c| (crate::f16_to_f32(u16::from_le_bytes([t[2 * c], t[2 * c + 1]])) * 255.0).round() as u8)
        } else {
            [t[0], t[1], t[2], t[3]]
        }
    }

    #[test]
    fn every_depth_and_compression_is_read() {
        for depth in [8, 16] {
            for compression in 0..4 {
                let f = Format { depth, compression };
                let bytes = sample(f);
                let merged = get(&bytes, "", false).unwrap_or_else(|e| panic!("{depth}/{compression}: {e}"));
                assert_eq!((merged.width, merged.height, merged.wide), (8, 4, depth == 16));
                assert_eq!(pixel(&merged, 7, 3), [10, 20, 30, 255], "{depth}/{compression}");
                let green = get(&bytes, "Décor/Green", false).unwrap();
                assert_eq!(pixel(&green, 1, 1), GREEN, "{depth}/{compression}");
                assert_eq!(pixel(&green, 0, 0), [0; 4]);
            }
        }
    }

    #[test]
    fn layers_are_listed_and_found_by_name_or_path() {
        let bytes = sample(RLE8);
        let document = Document::parse(&bytes).unwrap();
        let mut entries = Vec::new();
        list(&document.layers, "", &mut entries);
        let paths: Vec<&str> = entries.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(paths, ["Décor", "Décor/Blue", "Décor/Green", "Background"]);
        assert!(entries[0].group && !entries[1].visible && entries[2].visible);
        assert!(get(&bytes, "Green", false).is_ok());
        let error = get(&bytes, "Décor/Absent", false).err().unwrap();
        assert!(error.contains("Décor/Absent"), "{error}");
    }

    #[test]
    fn group_respects_visibility_and_crop_follows_the_content() {
        let bytes = sample(RLE8);
        let kept = get(&bytes, "Décor", false).unwrap();
        assert_eq!((kept.width, kept.height), (8, 4));
        assert_eq!(pixel(&kept, 2, 2), GREEN);
        assert_eq!(pixel(&kept, 4, 0), [0; 4], "hidden child");
        let cropped = get(&bytes, "Décor", true).unwrap();
        assert_eq!((cropped.width, cropped.height), (2, 2));
        assert_eq!(pixel(&cropped, 0, 0), GREEN);
        // A hidden layer chosen by name is shown.
        assert_eq!(pixel(&get(&bytes, "Blue", true).unwrap(), 0, 0), BLUE);
    }

    #[test]
    fn opacity_blend_modes_and_clipping() {
        let layers = [
            group_end(),
            layer("Base", (0, 0, 2, 1), [200, 100, 50, 255]),
            TestLayer { blend: b"mul ", ..layer("Multiply", (0, 0, 1, 1), [128, 128, 128, 255]) },
            TestLayer { opacity: 128, ..layer("Half", (1, 0, 1, 1), [0, 0, 0, 255]) },
            layer("Outside", (2, 0, 1, 1), [0; 4]),
            TestLayer { clipped: true, ..layer("Clipped", (0, 0, 3, 1), BLUE) },
            group("G", b"norm"),
        ];
        let bytes = psd(3, 1, RLE8, &layers, [0; 4]);
        let p = get(&bytes, "G", false).unwrap();
        // The clipped layer only shows where its (transparent) base is opaque: nowhere.
        assert_eq!(pixel(&p, 0, 0), [100, 50, 25, 255]);
        assert_eq!(pixel(&p, 1, 0), [100, 50, 25, 255]);
        assert_eq!(pixel(&p, 2, 0), [0; 4]);
    }

    #[test]
    fn unsupported_and_damaged_files_give_an_error() {
        let good = sample(RLE8);
        let with = |offset: usize, value: u16| {
            let mut b = good.clone();
            b[offset..offset + 2].copy_from_slice(&value.to_be_bytes());
            get(&b, "", false).err().unwrap()
        };
        assert!(with(4, 2).contains("PSB"));
        assert!(with(22, 32).contains("32"));
        assert!(with(24, 4).contains("CMYK"));
        assert!(get(b"not a psd at all", "", false).is_err());
        // Truncated anywhere: never a panic. The merged image is at the end of the file, so it
        // is always an error; a layer may still be whole.
        for f in [RLE8, Format { depth: 16, compression: 3 }] {
            let good = sample(f);
            for n in 0..good.len() {
                let cut = get(&good[..n], "", true);
                // A ZIP stream short of its end marker and checksum still holds every pixel.
                assert!(cut.is_err() || (f.compression > 1 && n + 8 >= good.len()), "cut at {n} of {}", good.len());
                let _ = get(&good[..n], "Décor", true);
            }
        }
        // Any damaged byte: an error or an image, never a panic.
        for i in 0..good.len() {
            for value in [0x00, 0x7f, 0x80, 0xff] {
                let mut b = good.clone();
                b[i] = value;
                for layer in ["", "Décor"] {
                    let _ = get(&b, layer, true);
                }
            }
        }
    }

    fn get_within(bytes: &[u8], layer: &str, crop: bool, limit: usize) -> Result<Picture, String> {
        Document::parse_within(bytes, limit)?.extract(&Request { layer: layer.into(), crop, max_side: 8192 })
    }

    fn over_budget() -> String {
        projekt_i18n::t!("node.texture.image_layers.error.budget", max = 0)
    }

    /// Outer > Mid > Inner > Leaf, three pass-through groups around a 2 x 2 layer.
    fn nested_groups() -> Vec<TestLayer> {
        vec![
            group_end(),
            group_end(),
            group_end(),
            layer("Leaf", (0, 0, 2, 2), GREEN),
            group("Inner", b"pass"),
            group("Mid", b"pass"),
            group("Outer", b"pass"),
        ]
    }

    /// Decoding a pass-through group holds the canvas, then a copy per group: four canvases of
    /// 64 x 64 x 16 bytes here. The budget is injected small, so nothing large is allocated.
    #[test]
    fn deep_pass_through_groups_are_refused_by_the_budget() {
        let bytes = psd(64, 64, RLE8, &nested_groups(), [0; 4]);
        let canvas = 64 * 64 * std::mem::size_of::<[f32; 4]>();
        assert_eq!(get_within(&bytes, "Outer", false, 3 * canvas).err().unwrap(), over_budget());
        let within = get_within(&bytes, "Outer", false, 8 * canvas).unwrap();
        let unlimited = get(&bytes, "Outer", false).unwrap();
        assert_eq!((within.width, within.height), (64, 64));
        assert!(within.bytes == unlimited.bytes, "same image within the budget");
    }

    /// The header of a 4096 x 4096 document: a layer on this canvas is refused before its
    /// 256 MB are allocated.
    #[test]
    fn large_canvas_is_refused_before_it_is_allocated() {
        let mut bytes = psd(64, 64, RLE8, &nested_groups(), [0; 4]);
        // Height and width, big-endian u32, after the signature, version, reserved bytes and channels.
        bytes[14..18].copy_from_slice(&4096u32.to_be_bytes());
        bytes[18..22].copy_from_slice(&4096u32.to_be_bytes());
        assert_eq!(get_within(&bytes, "Leaf", false, 1 << 20).err().unwrap(), over_budget());
        // The same layer, cropped to its pixels, needs only a small canvas.
        assert!(get_within(&bytes, "Leaf", true, 1 << 20).is_ok());
    }

    /// A charge is given back when it is dropped (a buffer freed, a plane decoded).
    #[test]
    fn budget_is_given_back_when_a_charge_is_dropped() {
        let budget = Budget::new(100);
        let first = budget.charge(60).unwrap();
        assert!(budget.charge(60).is_err());
        drop(first);
        assert!(budget.charge(60).is_ok());
    }
}
