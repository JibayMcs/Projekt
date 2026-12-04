//! Generic PLY reader (Stanford polygon format): header, `ascii`, `binary_little_endian` and
//! `binary_big_endian` bodies, every scalar type, list properties, and any extra property
//! readable by name.
//!
//! - [`Ply::parse`] / [`Ply::read`]: the whole file, as one [`Element`] per declared element,
//!   each holding one [`Column`] per property;
//! - [`read_points_or_mesh`] / [`mesh_from_ply`]: a [`Mesh`] (vertices, optional normals,
//!   colors, texture coordinates, faces triangulated as fans); without faces it is a point
//!   cloud;
//! - [`read_gaussian_splats`] / [`splats_from_ply`]: a [`SplatCloud`] from a 3D Gaussian
//!   Splatting file (INRIA layout);
//! - [`ply_is_gaussian_splat`]: tells a 3DGS file from an ordinary one by its header only.
//!
//! Errors are French messages for the user (catalog keys `engine.ply.*`).

use std::io::{BufRead, BufReader};
use std::path::Path;

use crate::geometry::{MAX_VERTICES, Mesh, Vertex, compute_normals};
use crate::splats::{MAX_SPLATS, SplatCloud, degree_of_rest_count, normalize_quaternion, srgb_to_linear};

/// Largest header accepted, in bytes.
const MAX_HEADER: usize = 1 << 20;
/// Largest number of rows of an element (safety limit, above the vertex and splat caps).
const MAX_ROWS: usize = 64_000_000;
/// Largest number of items of one list (a polygon).
const MAX_LIST: usize = 1 << 16;

/// Encoding of the body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Ascii,
    BinaryLittleEndian,
    BinaryBigEndian,
}

/// Scalar type of a property.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScalarType {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    F32,
    F64,
}

impl ScalarType {
    /// Type of a header name (`char`/`int8`, `uchar`/`uint8`, ..., `double`/`float64`).
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "char" | "int8" => Self::I8,
            "uchar" | "uint8" => Self::U8,
            "short" | "int16" => Self::I16,
            "ushort" | "uint16" => Self::U16,
            "int" | "int32" => Self::I32,
            "uint" | "uint32" => Self::U32,
            "float" | "float32" => Self::F32,
            "double" | "float64" => Self::F64,
            _ => return None,
        })
    }

    pub fn size(self) -> usize {
        match self {
            Self::I8 | Self::U8 => 1,
            Self::I16 | Self::U16 => 2,
            Self::I32 | Self::U32 | Self::F32 => 4,
            Self::F64 => 8,
        }
    }

    /// True for the types an `f32` holds exactly.
    fn fits_f32(self) -> bool {
        matches!(self, Self::I8 | Self::U8 | Self::I16 | Self::U16 | Self::F32)
    }

    fn is_integer(self) -> bool {
        !matches!(self, Self::F32 | Self::F64)
    }
}

/// Declared type of a property.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropertyType {
    Scalar(ScalarType),
    /// `property list <count type> <item type> <name>`.
    List { count: ScalarType, item: ScalarType },
}

/// A property of an element, as declared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Property {
    pub name: String,
    pub kind: PropertyType,
}

/// An element as declared by the header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElementDef {
    pub name: String,
    pub count: usize,
    pub properties: Vec<Property>,
}

/// The header of a PLY file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    pub format: Format,
    pub elements: Vec<ElementDef>,
    /// `comment` and `obj_info` lines, without the keyword.
    pub comments: Vec<String>,
}

impl Header {
    pub fn element(&self, name: &str) -> Option<&ElementDef> {
        self.elements.iter().find(|e| e.name == name)
    }
}

impl ElementDef {
    pub fn has(&self, property: &str) -> bool {
        self.properties.iter().any(|p| p.name == property)
    }
}

/// Values of one property for all the rows of an element.
#[derive(Debug, Clone, PartialEq)]
pub enum Column {
    /// Types an `f32` holds exactly (8 and 16 bit integers, `float`).
    F32(Vec<f32>),
    /// 32-bit integers and `double`.
    F64(Vec<f64>),
    /// A list per row: row `r` is `values[offsets[r]..offsets[r + 1]]`.
    List { offsets: Vec<usize>, values: Vec<f64> },
}

impl Column {
    /// Number of rows.
    pub fn len(&self) -> usize {
        match self {
            Self::F32(v) => v.len(),
            Self::F64(v) => v.len(),
            Self::List { offsets, .. } => offsets.len().saturating_sub(1),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Scalar value of row `r` (`None` for a list).
    pub fn get(&self, r: usize) -> Option<f64> {
        match self {
            Self::F32(v) => v.get(r).map(|&x| f64::from(x)),
            Self::F64(v) => v.get(r).copied(),
            Self::List { .. } => None,
        }
    }

    /// Scalar values as `f32` (`None` for a list).
    pub fn to_f32(&self) -> Option<Vec<f32>> {
        match self {
            Self::F32(v) => Some(v.clone()),
            Self::F64(v) => Some(v.iter().map(|&x| x as f32).collect()),
            Self::List { .. } => None,
        }
    }

    /// Items of row `r` of a list (`None` for a scalar).
    pub fn list(&self, r: usize) -> Option<&[f64]> {
        match self {
            Self::List { offsets, values } => Some(&values[*offsets.get(r)?..*offsets.get(r + 1)?]),
            _ => None,
        }
    }
}

/// A read element: its declaration and one column per property (same order).
#[derive(Debug, Clone, PartialEq)]
pub struct Element {
    pub def: ElementDef,
    pub columns: Vec<Column>,
}

impl Element {
    pub fn name(&self) -> &str {
        &self.def.name
    }

    pub fn len(&self) -> usize {
        self.def.count
    }

    pub fn is_empty(&self) -> bool {
        self.def.count == 0
    }

    /// Column of a property by name.
    pub fn column(&self, property: &str) -> Option<&Column> {
        let i = self.def.properties.iter().position(|p| p.name == property)?;
        self.columns.get(i)
    }

    /// Declared type of a property by name.
    pub fn property_type(&self, property: &str) -> Option<PropertyType> {
        self.def.properties.iter().find(|p| p.name == property).map(|p| p.kind)
    }

    /// Scalar column as `f32`, or the error "property missing".
    pub fn require_f32(&self, property: &str) -> Result<Vec<f32>, String> {
        self.column(property).and_then(Column::to_f32).ok_or_else(|| {
            projekt_i18n::t!("engine.ply.missing_property", name = property, element = self.def.name)
        })
    }
}

/// A whole PLY file.
#[derive(Debug, Clone, PartialEq)]
pub struct Ply {
    pub header: Header,
    pub elements: Vec<Element>,
}

impl Ply {
    /// Reads and parses a file.
    pub fn read(path: &Path) -> Result<Ply, String> {
        let bytes = std::fs::read(path).map_err(|e| read_error(path, &e))?;
        Ply::parse(&bytes).map_err(|e| read_error(path, &e))
    }

    /// Parses the bytes of a PLY file.
    pub fn parse(bytes: &[u8]) -> Result<Ply, String> {
        let (header, body) = parse_header(bytes)?;
        let elements = match header.format {
            Format::Ascii => read_ascii(&header, body)?,
            Format::BinaryLittleEndian => read_binary(&header, body, false)?,
            Format::BinaryBigEndian => read_binary(&header, body, true)?,
        };
        Ok(Ply { header, elements })
    }

    pub fn element(&self, name: &str) -> Option<&Element> {
        self.elements.iter().find(|e| e.def.name == name)
    }
}

fn read_error(path: &Path, e: &dyn std::fmt::Display) -> String {
    projekt_i18n::t!("engine.ply.read_failed", path = path.display(), e = e)
}

// ---------------------------------------------------------------------------------------------
// Header

/// Splits the header from the body and parses it.
pub fn parse_header(bytes: &[u8]) -> Result<(Header, &[u8]), String> {
    if !bytes.starts_with(b"ply") || !matches!(bytes.get(3), Some(b'\n' | b'\r')) {
        return Err(projekt_i18n::t!("engine.ply.not_ply"));
    }
    let mut at = 0;
    let mut lines = Vec::new();
    loop {
        if at >= bytes.len() || at > MAX_HEADER {
            return Err(projekt_i18n::t!("engine.ply.no_end_header"));
        }
        let end = bytes[at..].iter().position(|&b| b == b'\n').map_or(bytes.len(), |p| at + p);
        let line = String::from_utf8_lossy(&bytes[at..end]).trim_end_matches('\r').to_string();
        at = (end + 1).min(bytes.len());
        let done = line.trim() == "end_header";
        lines.push(line);
        if done {
            break;
        }
    }
    Ok((header_of_lines(&lines)?, &bytes[at..]))
}

fn header_of_lines(lines: &[String]) -> Result<Header, String> {
    let bad_line = |line: &str| projekt_i18n::t!("engine.ply.bad_header_line", line = line);
    let mut format = None;
    let mut elements: Vec<ElementDef> = Vec::new();
    let mut comments = Vec::new();
    for line in lines.iter().skip(1) {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.as_slice() {
            [] | ["end_header"] => {}
            ["comment" | "obj_info", ..] => {
                let keyword = words[0];
                comments.push(line.trim_start()[keyword.len()..].trim().to_string());
            }
            ["format", name, _version] => {
                format = Some(match *name {
                    "ascii" => Format::Ascii,
                    "binary_little_endian" => Format::BinaryLittleEndian,
                    "binary_big_endian" => Format::BinaryBigEndian,
                    other => return Err(projekt_i18n::t!("engine.ply.bad_format", format = other)),
                });
            }
            ["element", name, count] => {
                let count: usize = count.parse().map_err(|_| bad_line(line))?;
                if count > MAX_ROWS {
                    return Err(projekt_i18n::t!("engine.ply.too_many", element = name, count = count, max = MAX_ROWS));
                }
                elements.push(ElementDef { name: name.to_string(), count, properties: Vec::new() });
            }
            ["property", "list", count, item, name] => {
                let ty = |n: &str| ScalarType::from_name(n).ok_or_else(|| projekt_i18n::t!("engine.ply.unknown_type", name = n));
                let kind = PropertyType::List { count: ty(count)?, item: ty(item)? };
                let e = elements.last_mut().ok_or_else(|| projekt_i18n::t!("engine.ply.property_outside_element"))?;
                e.properties.push(Property { name: name.to_string(), kind });
            }
            ["property", ty, name] => {
                let t = ScalarType::from_name(ty).ok_or_else(|| projekt_i18n::t!("engine.ply.unknown_type", name = ty))?;
                let e = elements.last_mut().ok_or_else(|| projekt_i18n::t!("engine.ply.property_outside_element"))?;
                e.properties.push(Property { name: name.to_string(), kind: PropertyType::Scalar(t) });
            }
            _ => return Err(bad_line(line)),
        }
    }
    let format = format.ok_or_else(|| bad_line("format"))?;
    Ok(Header { format, elements, comments })
}

/// Reads only the header of a file (the body is not loaded).
pub fn read_header(path: &Path) -> Result<Header, String> {
    let file = std::fs::File::open(path).map_err(|e| read_error(path, &e))?;
    let bytes = header_prefix(file).map_err(|e| read_error(path, &e))?;
    parse_header(&bytes).map(|(h, _)| h).map_err(|e| read_error(path, &e))
}

/// The bytes of `source` up to the `end_header` line, and at most `MAX_HEADER + 1` bytes: the
/// limit is applied to the reader itself, so a file without newlines is never loaded whole.
fn header_prefix(source: impl std::io::Read) -> std::io::Result<Vec<u8>> {
    let mut reader = BufReader::new(source.take(MAX_HEADER as u64 + 1));
    let mut bytes = Vec::new();
    loop {
        let before = bytes.len();
        let n = reader.read_until(b'\n', &mut bytes)?;
        let line = String::from_utf8_lossy(&bytes[before..]);
        if n == 0 || line.trim() == "end_header" || bytes.len() > MAX_HEADER {
            break;
        }
    }
    Ok(bytes)
}

// ---------------------------------------------------------------------------------------------
// Bodies

/// Rows to reserve for an element of `count` rows read from a body of `body_len` bytes. Each row
/// takes at least one byte of the body, so a header declaring more rows than the body can hold
/// does not reserve memory it cannot fill: the vectors grow as the rows are read.
fn reserve_rows(count: usize, body_len: usize) -> usize {
    count.min(body_len)
}

/// Column being filled.
enum Builder {
    F32(Vec<f32>),
    F64(Vec<f64>),
    List(Vec<usize>, Vec<f64>),
}

impl Builder {
    fn new(kind: PropertyType, rows: usize) -> Self {
        match kind {
            PropertyType::Scalar(t) if t.fits_f32() => Self::F32(Vec::with_capacity(rows)),
            PropertyType::Scalar(_) => Self::F64(Vec::with_capacity(rows)),
            PropertyType::List { .. } => {
                let mut offsets = Vec::with_capacity(rows + 1);
                offsets.push(0);
                Self::List(offsets, Vec::new())
            }
        }
    }

    fn finish(self) -> Column {
        match self {
            Self::F32(v) => Column::F32(v),
            Self::F64(v) => Column::F64(v),
            Self::List(offsets, values) => Column::List { offsets, values },
        }
    }
}

fn truncated(element: &str, row: usize) -> String {
    projekt_i18n::t!("engine.ply.truncated", element = element, row = row + 1)
}

fn bad_value(element: &str, row: usize, value: &str) -> String {
    projekt_i18n::t!("engine.ply.bad_value", element = element, row = row + 1, value = value)
}

fn read_ascii(header: &Header, body: &[u8]) -> Result<Vec<Element>, String> {
    let text = String::from_utf8_lossy(body);
    let mut tokens = text.split_ascii_whitespace();
    let mut out = Vec::with_capacity(header.elements.len());
    for def in &header.elements {
        let mut builders: Vec<Builder> = def.properties.iter().map(|p| Builder::new(p.kind, reserve_rows(def.count, body.len()))).collect();
        for row in 0..def.count {
            for (p, b) in def.properties.iter().zip(&mut builders) {
                let mut next = |t: ScalarType| -> Result<f64, String> {
                    let token = tokens.next().ok_or_else(|| truncated(&def.name, row))?;
                    parse_ascii(token, t).ok_or_else(|| bad_value(&def.name, row, token))
                };
                match (p.kind, b) {
                    (PropertyType::Scalar(t), Builder::F32(v)) => v.push(next(t)? as f32),
                    (PropertyType::Scalar(t), Builder::F64(v)) => v.push(next(t)?),
                    (PropertyType::List { count, item }, Builder::List(offsets, values)) => {
                        let n = next(count)?;
                        let n = list_len(n).ok_or_else(|| bad_value(&def.name, row, &n.to_string()))?;
                        for _ in 0..n {
                            values.push(next(item)?);
                        }
                        offsets.push(values.len());
                    }
                    _ => unreachable!("builder matches its property"),
                }
            }
        }
        out.push(Element { def: def.clone(), columns: builders.into_iter().map(Builder::finish).collect() });
    }
    Ok(out)
}

fn parse_ascii(token: &str, t: ScalarType) -> Option<f64> {
    let v: f64 = token.parse().ok()?;
    if !v.is_finite() && t.is_integer() {
        return None;
    }
    Some(v)
}

fn list_len(n: f64) -> Option<usize> {
    (n >= 0.0 && n.fract() == 0.0 && n <= MAX_LIST as f64).then_some(n as usize)
}

/// Reads one scalar at `at` (the caller checked the length).
fn read_scalar(bytes: &[u8], t: ScalarType, big: bool) -> f64 {
    macro_rules! num {
        ($ty:ty, $n:expr) => {{
            let a: [u8; $n] = bytes[..$n].try_into().expect("checked length");
            if big { <$ty>::from_be_bytes(a) } else { <$ty>::from_le_bytes(a) }
        }};
    }
    match t {
        ScalarType::I8 => f64::from(bytes[0] as i8),
        ScalarType::U8 => f64::from(bytes[0]),
        ScalarType::I16 => f64::from(num!(i16, 2)),
        ScalarType::U16 => f64::from(num!(u16, 2)),
        ScalarType::I32 => f64::from(num!(i32, 4)),
        ScalarType::U32 => f64::from(num!(u32, 4)),
        ScalarType::F32 => f64::from(num!(f32, 4)),
        ScalarType::F64 => num!(f64, 8),
    }
}

fn read_binary(header: &Header, body: &[u8], big: bool) -> Result<Vec<Element>, String> {
    let mut at = 0usize;
    let mut out = Vec::with_capacity(header.elements.len());
    for def in &header.elements {
        let fixed: Option<Vec<ScalarType>> = def
            .properties
            .iter()
            .map(|p| match p.kind {
                PropertyType::Scalar(t) => Some(t),
                PropertyType::List { .. } => None,
            })
            .collect();
        let columns = match fixed {
            // Scalars only: fixed row size, the block is checked once.
            Some(types) => {
                let row_size: usize = types.iter().map(|t| t.size()).sum();
                let total = row_size.checked_mul(def.count).filter(|&t| at + t <= body.len());
                let Some(total) = total else {
                    let complete = (body.len() - at.min(body.len())) / row_size.max(1);
                    return Err(truncated(&def.name, complete));
                };
                let block = &body[at..at + total];
                at += total;
                let mut columns = Vec::with_capacity(types.len());
                let mut offset = 0;
                for t in &types {
                    let size = t.size();
                    let rows = (0..def.count).map(|r| read_scalar(&block[r * row_size + offset..], *t, big));
                    columns.push(if t.fits_f32() { Column::F32(rows.map(|v| v as f32).collect()) } else { Column::F64(rows.collect()) });
                    offset += size;
                }
                columns
            }
            None => {
                let mut builders: Vec<Builder> = def.properties.iter().map(|p| Builder::new(p.kind, reserve_rows(def.count, body.len()))).collect();
                for row in 0..def.count {
                    for (p, b) in def.properties.iter().zip(&mut builders) {
                        let mut next = |t: ScalarType| -> Result<f64, String> {
                            if at + t.size() > body.len() {
                                return Err(truncated(&def.name, row));
                            }
                            let v = read_scalar(&body[at..], t, big);
                            at += t.size();
                            Ok(v)
                        };
                        match (p.kind, b) {
                            (PropertyType::Scalar(t), Builder::F32(v)) => v.push(next(t)? as f32),
                            (PropertyType::Scalar(t), Builder::F64(v)) => v.push(next(t)?),
                            (PropertyType::List { count, item }, Builder::List(offsets, values)) => {
                                let n = next(count)?;
                                let n = list_len(n).ok_or_else(|| bad_value(&def.name, row, &n.to_string()))?;
                                for _ in 0..n {
                                    values.push(next(item)?);
                                }
                                offsets.push(values.len());
                            }
                            _ => unreachable!("builder matches its property"),
                        }
                    }
                }
                builders.into_iter().map(Builder::finish).collect()
            }
        };
        out.push(Element { def: def.clone(), columns });
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// Meshes and point clouds

/// First property of `names` present in the element.
fn first_column<'a>(e: &'a Element, names: &[&str]) -> Option<(&'a Column, PropertyType)> {
    names.iter().find_map(|n| Some((e.column(n)?, e.property_type(n)?)))
}

/// Color channel in `[0, 1]`: integers are divided by their maximum (255 for `uchar`), floats
/// are taken as they are.
fn channel(c: &Column, kind: PropertyType, r: usize) -> f32 {
    let v = c.get(r).unwrap_or(1.0);
    let max = match kind {
        PropertyType::Scalar(ScalarType::U8 | ScalarType::I8) => 255.0,
        PropertyType::Scalar(ScalarType::U16 | ScalarType::I16) => 65535.0,
        PropertyType::Scalar(ScalarType::U32 | ScalarType::I32) => 4_294_967_295.0,
        _ => 1.0,
    };
    (v / max) as f32
}

/// Reads a PLY file as a mesh, or as a point cloud if it has no face (see [`mesh_from_ply`]).
pub fn read_points_or_mesh(path: &Path) -> Result<Mesh, String> {
    let ply = Ply::read(path)?;
    mesh_from_ply(&ply).map_err(|e| read_error(path, &e))
}

/// Mesh of the `vertex` and `face` elements:
///
/// - positions `x y z` (required);
/// - normals `nx ny nz`, normalized; missing: computed from the faces, or zero (unlit points)
///   for a point cloud;
/// - colors `red green blue [alpha]` (also `r g b a`, `diffuse_red`...): integers are divided
///   by their maximum, the RGB is taken as sRGB and converted to linear, the alpha stays linear;
/// - texture coordinates `s t`, `u v`, `texture_u texture_v` or `texture_s texture_t`, `v`
///   flipped (PLY puts the origin at the bottom left, the engine at the top left);
/// - faces: the list `vertex_indices` (or `vertex_index`) of the `face` element, polygons
///   triangulated as fans.
pub fn mesh_from_ply(ply: &Ply) -> Result<Mesh, String> {
    let v = ply.element("vertex").ok_or_else(|| projekt_i18n::t!("engine.ply.no_vertex"))?;
    let n = v.len();
    if n > MAX_VERTICES {
        return Err(projekt_i18n::t!("engine.ply.too_many", element = "vertex", count = n, max = MAX_VERTICES));
    }
    let (x, y, z) = (v.require_f32("x")?, v.require_f32("y")?, v.require_f32("z")?);
    let normals = match (v.column("nx").and_then(Column::to_f32), v.column("ny").and_then(Column::to_f32), v.column("nz").and_then(Column::to_f32)) {
        (Some(a), Some(b), Some(c)) => Some((a, b, c)),
        _ => None,
    };
    let u = first_column(v, &["s", "u", "texture_u", "texture_s"]);
    let w = first_column(v, &["t", "v", "texture_v", "texture_t"]);
    let mut vertices: Vec<Vertex> = (0..n)
        .map(|i| {
            let normal = normals.as_ref().map_or([0.0; 3], |(a, b, c)| {
                let m = [a[i], b[i], c[i]];
                let len = (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt();
                if len > 1e-12 { m.map(|k| k / len) } else { [0.0; 3] }
            });
            let uv = match (&u, &w) {
                (Some((cu, _)), Some((cv, _))) => [cu.get(i).unwrap_or(0.0) as f32, 1.0 - cv.get(i).unwrap_or(0.0) as f32],
                _ => [0.0; 2],
            };
            Vertex { position: [x[i], y[i], z[i]], normal, uv }
        })
        .collect();

    let red = first_column(v, &["red", "r", "diffuse_red"]);
    let green = first_column(v, &["green", "g", "diffuse_green"]);
    let blue = first_column(v, &["blue", "b", "diffuse_blue"]);
    let alpha = first_column(v, &["alpha", "a", "diffuse_alpha"]);
    let colors = match (red, green, blue) {
        (Some(r), Some(g), Some(b)) => Some(
            (0..n)
                .map(|i| {
                    let a = alpha.map_or(1.0, |(c, k)| channel(c, k, i));
                    [srgb_to_linear(channel(r.0, r.1, i)), srgb_to_linear(channel(g.0, g.1, i)), srgb_to_linear(channel(b.0, b.1, i)), a.clamp(0.0, 1.0)]
                })
                .collect(),
        ),
        _ => None,
    };

    let mut indices = Vec::new();
    if let Some(f) = ply.element("face") {
        let list = f.column("vertex_indices").or_else(|| f.column("vertex_index"));
        if let Some(list) = list {
            for r in 0..f.len() {
                let items = list.list(r).unwrap_or(&[]);
                let mut index = Vec::with_capacity(items.len());
                for &i in items {
                    if i < 0.0 || i >= n as f64 || i.fract() != 0.0 {
                        return Err(projekt_i18n::t!("engine.ply.bad_face_index", index = i));
                    }
                    index.push(i as u32);
                }
                for k in 1..index.len().saturating_sub(1) {
                    indices.extend([index[0], index[k], index[k + 1]]);
                }
            }
        }
    }
    if normals.is_none() && !indices.is_empty() {
        compute_normals(&mut vertices, &indices);
    }
    Ok(Mesh::new(vertices, indices).with_colors(colors))
}

// ---------------------------------------------------------------------------------------------
// Gaussian splats

/// Properties that make a `vertex` element a 3D Gaussian Splatting cloud.
const GAUSSIAN_PROPERTIES: [&str; 4] = ["f_dc_0", "opacity", "scale_0", "rot_0"];

fn is_gaussian(header: &Header) -> bool {
    header.element("vertex").is_some_and(|v| GAUSSIAN_PROPERTIES.iter().all(|p| v.has(p)))
}

/// True if the file is a 3D Gaussian Splatting PLY (its `vertex` element has `f_dc_0`,
/// `opacity`, `scale_0` and `rot_0`). Only the header is read.
pub fn ply_is_gaussian_splat(path: &Path) -> Result<bool, String> {
    Ok(is_gaussian(&read_header(path)?))
}

/// Reads a 3D Gaussian Splatting PLY file (see [`splats_from_ply`]).
pub fn read_gaussian_splats(path: &Path) -> Result<SplatCloud, String> {
    let ply = Ply::read(path)?;
    splats_from_ply(&ply).map_err(|e| read_error(path, &e))
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

/// Splat cloud of a 3DGS `vertex` element (INRIA layout): `x y z`, `f_dc_0..2`,
/// `f_rest_0..N` (N + 1 = 0, 9, 24 or 45 gives the degree), `opacity` (logit: the sigmoid is
/// applied), `scale_0..2` (logarithms: `exp` is applied) and `rot_0..3` (`w x y z`,
/// normalized).
pub fn splats_from_ply(ply: &Ply) -> Result<SplatCloud, String> {
    if !is_gaussian(&ply.header) {
        return Err(projekt_i18n::t!("engine.ply.not_gaussian"));
    }
    let v = ply.element("vertex").ok_or_else(|| projekt_i18n::t!("engine.ply.no_vertex"))?;
    let n = v.len();
    if n > MAX_SPLATS {
        return Err(projekt_i18n::t!("engine.splats.too_many", count = n, max = MAX_SPLATS));
    }
    let get = |name: &str| v.require_f32(name);
    let (x, y, z) = (get("x")?, get("y")?, get("z")?);
    let dc = [get("f_dc_0")?, get("f_dc_1")?, get("f_dc_2")?];
    let opacity = get("opacity")?;
    let scale = [get("scale_0")?, get("scale_1")?, get("scale_2")?];
    let rot = [get("rot_0")?, get("rot_1")?, get("rot_2")?, get("rot_3")?];
    let rest_count = v.def.properties.iter().filter(|p| p.name.starts_with("f_rest_")).count();
    let degree = degree_of_rest_count(rest_count).ok_or_else(|| projekt_i18n::t!("engine.ply.bad_sh_count", count = rest_count))?;
    let rest: Vec<Vec<f32>> = (0..rest_count).map(|k| get(&format!("f_rest_{k}"))).collect::<Result<_, _>>()?;
    let mut cloud = SplatCloud::with_capacity(n, degree);
    let mut coefficients = vec![0.0f32; rest_count];
    for i in 0..n {
        for (c, column) in coefficients.iter_mut().zip(&rest) {
            *c = column[i];
        }
        cloud.push(
            [x[i], y[i], z[i]],
            [scale[0][i].exp(), scale[1][i].exp(), scale[2][i].exp()],
            normalize_quaternion([rot[0][i], rot[1][i], rot[2][i], rot[3][i]]),
            sigmoid(opacity[i]),
            [dc[0][i], dc[1][i], dc[2][i]],
            &coefficients,
        );
    }
    Ok(cloud)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("projekt-ply-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("file.ply");
        std::fs::write(&f, bytes).unwrap();
        f
    }

    const ASCII_MESH: &str = "ply\nformat ascii 1.0\ncomment made by a test\nelement vertex 4\n\
property float x\nproperty float y\nproperty float z\nproperty uchar red\nproperty uchar green\n\
property uchar blue\nproperty float s\nproperty float t\nelement face 1\n\
property list uchar int vertex_indices\nend_header\n\
0 0 0 255 0 0 0 0\n1 0 0 0 255 0 1 0\n1 1 0 0 0 255 1 1\n0 1 0 255 255 255 0 1\n4 0 1 2 3\n";

    #[test]
    fn ascii_mesh_with_colors_uv_and_a_quad() {
        let ply = Ply::parse(ASCII_MESH.as_bytes()).unwrap();
        assert_eq!(ply.header.format, Format::Ascii);
        assert_eq!(ply.header.comments, vec!["made by a test".to_string()]);
        let m = mesh_from_ply(&ply).unwrap();
        assert_eq!(m.vertices.len(), 4);
        assert_eq!(m.indices, vec![0, 1, 2, 0, 2, 3], "the quad is a fan of two triangles");
        assert_eq!(m.vertex_colors().unwrap()[0], [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(m.vertex_colors().unwrap()[3], [1.0; 4]);
        assert_eq!(m.vertices[2].uv, [1.0, 0.0], "v is flipped");
        // Normals computed from the face: +Z.
        assert!(m.vertices.iter().all(|v| (v.normal[2] - 1.0).abs() < 1e-5));
    }

    /// Builds a binary PLY: header lines, then rows written by `write`.
    fn binary(big: bool, header: &str, rows: impl Fn(&mut Vec<u8>, &dyn Fn(&mut Vec<u8>, f32), &dyn Fn(&mut Vec<u8>, u8))) -> Vec<u8> {
        let format = if big { "binary_big_endian" } else { "binary_little_endian" };
        let mut out = format!("ply\r\nformat {format} 1.0\r\n{header}end_header\r\n").into_bytes();
        let float = move |o: &mut Vec<u8>, v: f32| o.extend(if big { v.to_be_bytes() } else { v.to_le_bytes() });
        let byte = |o: &mut Vec<u8>, v: u8| o.push(v);
        rows(&mut out, &float, &byte);
        out
    }

    #[test]
    fn binary_point_cloud_in_both_endiannesses_with_all_types() {
        for big in [false, true] {
            let header = "element vertex 2\nproperty float x\nproperty float y\nproperty float z\n\
property float nx\nproperty float ny\nproperty float nz\nproperty uchar red\nproperty uchar green\n\
property uchar blue\nproperty uchar alpha\nproperty double quality\nproperty short label\n\
property ushort a16\nproperty int big_id\nproperty uint id\nproperty char tiny\n";
            let bytes = binary(big, header, |o, float, byte| {
                for i in 0..2u8 {
                    for v in [f32::from(i), 2.0, 3.0, 0.0, 2.0, 0.0] {
                        float(o, v);
                    }
                    for v in [255, 0, 0, 128] {
                        byte(o, v);
                    }
                    o.extend(if big { 0.5f64.to_be_bytes() } else { 0.5f64.to_le_bytes() });
                    o.extend(if big { (-7i16).to_be_bytes() } else { (-7i16).to_le_bytes() });
                    o.extend(if big { 60000u16.to_be_bytes() } else { 60000u16.to_le_bytes() });
                    o.extend(if big { (-100_000i32).to_be_bytes() } else { (-100_000i32).to_le_bytes() });
                    o.extend(if big { 4_000_000_000u32.to_be_bytes() } else { 4_000_000_000u32.to_le_bytes() });
                    o.push((-3i8) as u8);
                }
            });
            let ply = Ply::parse(&bytes).unwrap();
            let v = ply.element("vertex").unwrap();
            assert_eq!(v.column("quality").unwrap().get(1), Some(0.5));
            assert_eq!(v.column("label").unwrap().get(0), Some(-7.0));
            assert_eq!(v.column("a16").unwrap().get(0), Some(60000.0));
            assert_eq!(v.column("big_id").unwrap().get(0), Some(-100_000.0));
            assert_eq!(v.column("id").unwrap().get(1), Some(4_000_000_000.0), "uint is kept exactly");
            assert_eq!(v.column("tiny").unwrap().get(1), Some(-3.0));
            let m = mesh_from_ply(&ply).unwrap();
            assert!(m.is_point_cloud());
            assert_eq!(m.vertices[1].position, [1.0, 2.0, 3.0]);
            assert_eq!(m.vertices[0].normal, [0.0, 1.0, 0.0], "normals are normalized");
            let c = m.vertex_colors().unwrap()[1];
            assert_eq!(c[0], 1.0);
            assert!((c[3] - 128.0 / 255.0).abs() < 1e-6, "alpha stays linear");
        }
    }

    #[test]
    fn binary_faces_and_float_colors() {
        let header = "element vertex 3\nproperty float x\nproperty float y\nproperty float z\n\
property float red\nproperty float green\nproperty float blue\nelement face 1\n\
property list uchar uint vertex_index\n";
        let bytes = binary(false, header, |o, float, byte| {
            for p in [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]] {
                for v in p {
                    float(o, v);
                }
                for v in [0.5, 1.0, 0.0] {
                    float(o, v);
                }
            }
            byte(o, 3);
            for i in [0u32, 1, 2] {
                o.extend(i.to_le_bytes());
            }
        });
        let m = mesh_from_ply(&Ply::parse(&bytes).unwrap()).unwrap();
        assert_eq!(m.indices, vec![0, 1, 2]);
        let c = m.vertex_colors().unwrap()[2];
        assert!((c[0] - srgb_to_linear(0.5)).abs() < 1e-6 && c[1] == 1.0 && c[3] == 1.0);
        // Counter-clockwise seen from +Y: the normal points up.
        assert!((m.vertices[0].normal[1] - 1.0).abs() < 1e-5, "{:?}", m.vertices[0].normal);
    }

    #[test]
    fn header_without_newline_is_read_only_up_to_the_limit() {
        // An endless source without a newline: the read stops at the limit instead of looping.
        let prefix = header_prefix(std::io::repeat(0)).expect("bounded read");
        assert_eq!(prefix.len(), MAX_HEADER + 1);
        assert!(parse_header(&prefix).is_err());
        let mut ply = b"ply\nformat ascii 1.0\nelement vertex 1\nproperty float x\nend_header\n".to_vec();
        ply.extend(std::iter::repeat_n(b'1', 64));
        let prefix = header_prefix(&ply[..]).expect("short header");
        assert!(prefix.ends_with(b"end_header\n"), "stops at the end of the header");
    }

    #[test]
    fn declared_rows_reserve_at_most_the_body_size() {
        assert_eq!(reserve_rows(64_000_000, 8), 8);
        assert_eq!(reserve_rows(3, 1000), 3);
        // A header declaring 64 million rows over a tiny body is a truncated file, not an allocation.
        let p = Ply::parse(b"ply\nformat binary_little_endian 1.0\nelement vertex 64000000\nproperty float x\nend_header\n\0\0\0\0");
        assert!(p.unwrap_err().contains("vertex"));
    }

    #[test]
    fn errors_are_readable() {
        assert!(Ply::parse(b"nope\n").is_err());
        assert!(Ply::parse(b"ply\nformat ascii 1.0\nelement vertex 1\n").is_err(), "no end_header");
        assert!(Ply::parse(b"ply\nformat weird 1.0\nend_header\n").is_err());
        assert!(Ply::parse(b"ply\nformat ascii 1.0\nelement vertex 1\nproperty quaternion x\nend_header\n").is_err());
        assert!(Ply::parse(b"ply\nformat ascii 1.0\nproperty float x\nend_header\n").is_err());
        let truncated = Ply::parse(b"ply\nformat ascii 1.0\nelement vertex 2\nproperty float x\nend_header\n1\n").unwrap_err();
        assert!(truncated.contains("vertex"), "{truncated}");
        assert!(Ply::parse(b"ply\nformat ascii 1.0\nelement vertex 1\nproperty float x\nend_header\nabc\n").is_err());
        let short_binary = binary(false, "element vertex 2\nproperty float x\n", |o, float, _| float(o, 1.0));
        assert!(Ply::parse(&short_binary).is_err());
        // No y and z.
        let p = Ply::parse(b"ply\nformat ascii 1.0\nelement vertex 1\nproperty float x\nend_header\n1\n").unwrap();
        assert!(mesh_from_ply(&p).unwrap_err().contains('y'));
        // Face index out of range.
        let p = Ply::parse(b"ply\nformat ascii 1.0\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0\n3 0 1 2\n").unwrap();
        assert!(mesh_from_ply(&p).is_err());
        assert!(splats_from_ply(&p).is_err(), "not a 3DGS file");
        let missing = read_points_or_mesh(Path::new("/nonexistent/projekt.ply")).unwrap_err();
        assert!(missing.contains("projekt.ply"), "{missing}");
    }

    /// A 3DGS file of `n` splats with `rest` higher-order coefficients.
    fn gaussian_file(n: usize, rest: usize, big: bool) -> Vec<u8> {
        let mut header = format!("element vertex {n}\nproperty float x\nproperty float y\nproperty float z\nproperty float nx\nproperty float ny\nproperty float nz\n");
        for k in 0..3 {
            header += &format!("property float f_dc_{k}\n");
        }
        for k in 0..rest {
            header += &format!("property float f_rest_{k}\n");
        }
        header += "property float opacity\nproperty float scale_0\nproperty float scale_1\nproperty float scale_2\n";
        header += "property float rot_0\nproperty float rot_1\nproperty float rot_2\nproperty float rot_3\n";
        binary(big, &header, move |o, float, _| {
            for i in 0..n {
                for v in [i as f32, 1.0, 2.0, 0.0, 0.0, 0.0, 0.1, 0.2, 0.3] {
                    float(o, v);
                }
                for k in 0..rest {
                    float(o, k as f32);
                }
                for v in [0.0, 0.0, 1.0f32.ln(), 2.0f32.ln(), 2.0, 0.0, 0.0, 0.0] {
                    float(o, v);
                }
            }
        })
    }

    #[test]
    fn gaussian_splats_are_activated_and_detected() {
        for (rest, degree) in [(0, 0), (9, 1), (45, 3)] {
            let bytes = gaussian_file(3, rest, rest == 9);
            let s = splats_from_ply(&Ply::parse(&bytes).unwrap()).unwrap();
            assert_eq!(s.len(), 3);
            assert_eq!(s.sh_degree, degree);
            assert!(s.is_consistent());
            assert_eq!(s.positions[2], [2.0, 1.0, 2.0]);
            assert_eq!(s.opacities[0], 0.5, "sigmoid(0)");
            assert!((s.scales[0][2] - 2.0).abs() < 1e-6 && s.scales[0][0] == 1.0, "exp of the log scales");
            assert_eq!(s.rotations[0], [1.0, 0.0, 0.0, 0.0], "normalized rotation");
            assert_eq!(s.dc[1], [0.1, 0.2, 0.3]);
            if rest > 0 {
                assert_eq!(s.rest_of(2)[rest - 1], (rest - 1) as f32, "f_rest kept channel-major in file order");
            }
        }
        let f = temp_file("gaussian", &gaussian_file(2, 24, false));
        assert!(ply_is_gaussian_splat(&f).unwrap());
        assert_eq!(read_gaussian_splats(&f).unwrap().sh_degree, 2);
        let mesh = temp_file("mesh", ASCII_MESH.as_bytes());
        assert!(!ply_is_gaussian_splat(&mesh).unwrap());
        assert_eq!(read_points_or_mesh(&mesh).unwrap().triangle_count(), 2);
        // An odd number of f_rest coefficients is refused.
        assert!(splats_from_ply(&Ply::parse(&gaussian_file(1, 5, false)).unwrap()).is_err());
    }
}
