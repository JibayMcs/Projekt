//! `geometry.import_point_cloud`: point clouds from `.ply`, `.xyz` / `.pts` / `.txt` / `.csv`
//! and `.las` / `.laz` files. A PLY with faces (photogrammetry mesh, e.g. Meshroom) keeps its
//! triangles and is drawn as a surface; 3D Gaussian Splatting files are refused (they have
//! their own node).
//!
//! Loading decimates point clouds uniformly down to `max_points` (0: all), deterministically.
//! Meshes are never decimated. The positions are kept relative to a local origin so that
//! georeferenced coordinates keep their precision, then centered, normalized to `size` and
//! converted to Y up according to the parameters.
//!
//! Text files: one point per line, fields separated by spaces, commas or semicolons. Without a
//! header naming the columns, the layout follows the number of fields of the first point:
//! `x y z` (3), `x y z i` (4 and 5), `x y z r g b` (6), `x y z i r g b` (7 and more, the PTS
//! layout). Colors are read in `0..1`, `0..255` or `0..65535` according to their maximum.
//!
//! The file is watched (date and size): a modification reloads it live.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::SystemTime;

use super::geometry_common::{GeometryNode, Producer};
use crate::files::resolve_path;
use crate::geometry::{Geometry, Instance, MAX_VERTICES, Mesh, Vertex};
use crate::ply::{Column, Element, Ply, mesh_from_ply, ply_is_gaussian_splat};
use crate::splats::srgb_to_linear;
use crate::{Context, Params, operator};

/// Values of the `up_axis` parameter (0 is automatic: Z up for LAS and LAZ, Y up otherwise).
const UP_Y: i32 = 1;
const UP_Z: i32 = 2;

/// Points read from LAS and LAZ files at once.
const LAS_CHUNK: u64 = 65_536;

/// Fields of a text line that are looked at; the following ones are ignored.
const MAX_FIELDS: usize = 16;

/// Content of a file, before the transforms of the parameters.
struct Loaded {
    /// Positions are relative to `origin`.
    mesh: Mesh,
    origin: [f64; 3],
    /// True if the format is Z up by convention (LAS, LAZ).
    z_up: bool,
}

/// What a cached load depends on.
#[derive(PartialEq)]
struct Source {
    path: PathBuf,
    fingerprint: Option<(SystemTime, u64)>,
    max_points: usize,
}

#[derive(Default)]
struct ImportPointCloud {
    /// Last read, successful or not: a broken file is not parsed again on every frame.
    cache: Option<(Source, Result<Loaded, String>)>,
}

/// Stamp of the file, checked on disk at most once per [`crate::files::STAMP_INTERVAL`].
fn fingerprint(path: &Path) -> Option<(SystemTime, u64)> {
    crate::files::stamp(path)
}

impl Producer for ImportPointCloud {
    fn produce(&mut self, ctx: &Context<'_>) -> Result<Geometry, String> {
        let text = ctx.params.text("file");
        if text.trim().is_empty() {
            return Err(projekt_i18n::t!("engine.point_import.no_file"));
        }
        let path = resolve_path(&text, ctx.project_folder);
        let source = Source {
            fingerprint: fingerprint(&path),
            max_points: ctx.params.int("max_points").max(0) as usize,
            path,
        };
        let up_to_date = source.fingerprint.is_some() && self.cache.as_ref().is_some_and(|(s, _)| *s == source);
        if !up_to_date {
            self.cache = None;
            let loaded = load(&source.path, source.max_points);
            self.cache = Some((source, loaded));
        }
        let (_, loaded) = self.cache.as_ref().expect("file loaded");
        let loaded = loaded.as_ref().map_err(Clone::clone)?;
        let transform = Transform {
            center: ctx.params.bool("center"),
            size: ctx.params.bool("normalize").then(|| ctx.params.float("size")),
            up_axis: ctx.params.int("up_axis"),
        };
        Ok(Geometry::with_instances(Rc::new(transform.apply(loaded)), vec![Instance::identity()]))
    }

    /// A file modified on disk is read again (noticed within [`crate::files::STAMP_INTERVAL`]).
    fn external_signature(&self, params: &Params<'_>, project_folder: Option<&Path>) -> u64 {
        let path = resolve_path(&params.text("file"), project_folder);
        let mut h = DefaultHasher::new();
        crate::files::stamp(&path).hash(&mut h);
        h.finish()
    }
}

operator!("geometry.import_point_cloud", GeometryNode<ImportPointCloud>);

// ---------------------------------------------------------------------------------------------
// Transforms

/// The transforms asked by the parameters.
#[derive(Clone, Copy)]
struct Transform {
    /// Moves the center of the bounding box to the origin.
    center: bool,
    /// Largest side of the bounding box after normalization (`None`: no normalization).
    size: Option<f32>,
    up_axis: i32,
}

impl Transform {
    fn apply(self, loaded: &Loaded) -> Mesh {
        let mesh = &loaded.mesh;
        let (low, high) = finite_bounds(&mesh.vertices);
        let middle: [f32; 3] = std::array::from_fn(|k| (low[k] + high[k]) * 0.5);
        let extent = (0..3).map(|k| high[k] - low[k]).fold(0.0f32, f32::max);
        let factor = match self.size {
            Some(size) if extent > 0.0 => size / extent,
            _ => 1.0,
        };
        // Where the center of the bounding box goes: the origin, or where it was.
        let target: [f64; 3] = if self.center { [0.0; 3] } else { std::array::from_fn(|k| loaded.origin[k] + f64::from(middle[k])) };
        let z_up = self.up_axis == UP_Z || (self.up_axis != UP_Y && loaded.z_up);
        let turn = |v: [f32; 3]| if z_up { [v[0], v[2], -v[1]] } else { v };
        let vertices = mesh
            .vertices
            .iter()
            .map(|v| {
                let p = std::array::from_fn(|k| (target[k] + f64::from((v.position[k] - middle[k]) * factor)) as f32);
                Vertex { position: turn(p), normal: turn(v.normal), uv: v.uv }
            })
            .collect();
        Mesh::new(vertices, mesh.indices.clone())
            .with_colors(mesh.vertex_colors().map(<[_]>::to_vec))
            .with_texture(mesh.texture.clone()).with_emission(mesh.emission.clone())
    }
}

/// Bounding box of the finite coordinates (zero without any).
fn finite_bounds(vertices: &[Vertex]) -> ([f32; 3], [f32; 3]) {
    let mut low = [f32::INFINITY; 3];
    let mut high = [f32::NEG_INFINITY; 3];
    for v in vertices {
        for k in 0..3 {
            let x = v.position[k];
            if x.is_finite() {
                low[k] = low[k].min(x);
                high[k] = high[k].max(x);
            }
        }
    }
    for k in 0..3 {
        if low[k] > high[k] {
            (low[k], high[k]) = (0.0, 0.0);
        }
    }
    (low, high)
}

// ---------------------------------------------------------------------------------------------
// Loading

/// Uniform and deterministic choice of `kept` rows among `total`.
#[derive(Clone, Copy)]
struct Sample {
    total: usize,
    kept: usize,
}

impl Sample {
    fn new(total: usize, max_points: usize) -> Self {
        let kept = if max_points == 0 { total } else { total.min(max_points) };
        Self { total, kept }
    }

    /// Source row of the kept row `k`, increasing with `k`.
    fn index(self, k: usize) -> usize {
        (k as u64 * self.total as u64 / self.kept.max(1) as u64) as usize
    }

    fn check_capacity(self) -> Result<(), String> {
        if self.kept > MAX_VERTICES {
            return Err(projekt_i18n::t!("engine.point_import.too_many", count = self.kept, max = MAX_VERTICES));
        }
        Ok(())
    }
}

fn read_error(path: &Path, e: &dyn std::fmt::Display) -> String {
    projekt_i18n::t!("engine.point_import.read_failed", path = path.display(), e = e)
}

fn load(path: &Path, max_points: usize) -> Result<Loaded, String> {
    let extension = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let loaded = match extension.as_str() {
        "ply" => load_ply(path, max_points)?,
        "xyz" | "pts" | "txt" | "csv" => {
            let bytes = std::fs::read(path).map_err(|e| read_error(path, &e))?;
            parse_text(&bytes, max_points).map_err(|e| read_error(path, &e))?
        }
        "las" | "laz" => load_las(path, max_points).map_err(|e| read_error(path, &e))?,
        _ => return Err(projekt_i18n::t!("engine.point_import.unknown_extension", path = path.display())),
    };
    if loaded.mesh.vertices.is_empty() {
        return Err(read_error(path, &projekt_i18n::t!("engine.point_import.empty")));
    }
    Ok(loaded)
}

// ---------------------------------------------------------------------------------------------
// PLY

fn load_ply(path: &Path, max_points: usize) -> Result<Loaded, String> {
    // Told from the header alone: a large splat file is not loaded just to be refused.
    if ply_is_gaussian_splat(path)? {
        return Err(read_error(path, &projekt_i18n::t!("engine.point_import.gaussian")));
    }
    let mut ply = Ply::read(path)?;
    let has_faces = ply.element("face").is_some_and(|f| !f.is_empty());
    let mut origin = [0.0; 3];
    if let Some(vertex) = ply.elements.iter_mut().find(|e| e.name() == "vertex") {
        if !has_faces {
            decimate(vertex, Sample::new(vertex.len(), max_points));
        }
        origin = rebase(vertex);
    }
    let mut mesh = mesh_from_ply(&ply).map_err(|e| read_error(path, &e))?;
    if mesh.indices.is_empty() && mesh.vertices.iter().any(|v| !is_finite(v.position)) {
        let keep: Vec<bool> = mesh.vertices.iter().map(|v| is_finite(v.position)).collect();
        let colors = mesh.colors.take().map(|c| c.into_iter().zip(&keep).filter(|(_, k)| **k).map(|(c, _)| c).collect());
        let vertices = mesh.vertices.iter().zip(&keep).filter(|(_, k)| **k).map(|(v, _)| *v).collect();
        mesh = Mesh::points(vertices, colors);
    }
    Ok(Loaded { mesh, origin, z_up: false })
}

fn is_finite(p: [f32; 3]) -> bool {
    p.iter().all(|x| x.is_finite())
}

/// Keeps the sampled rows of an element.
fn decimate(element: &mut Element, sample: Sample) {
    if sample.kept == sample.total {
        return;
    }
    let rows = || (0..sample.kept).map(|k| sample.index(k));
    for column in &mut element.columns {
        *column = match column {
            Column::F32(v) => Column::F32(rows().map(|r| v[r]).collect()),
            Column::F64(v) => Column::F64(rows().map(|r| v[r]).collect()),
            Column::List { offsets, values } => {
                let mut new_offsets = vec![0];
                let mut new_values = Vec::new();
                for r in rows() {
                    new_values.extend_from_slice(&values[offsets[r]..offsets[r + 1]]);
                    new_offsets.push(new_values.len());
                }
                Column::List { offsets: new_offsets, values: new_values }
            }
        };
    }
    element.def.count = sample.kept;
}

/// Makes the `double` (or 32-bit integer) coordinates relative to the first point, before they
/// are rounded to `f32`. Returns that origin.
fn rebase(vertex: &mut Element) -> [f64; 3] {
    let mut origin = [0.0; 3];
    for (axis, name) in ["x", "y", "z"].into_iter().enumerate() {
        let Some(i) = vertex.def.properties.iter().position(|p| p.name == name) else { continue };
        if let Some(Column::F64(values)) = vertex.columns.get_mut(i) {
            let first = values.iter().copied().find(|v| v.is_finite()).unwrap_or(0.0);
            values.iter_mut().for_each(|v| *v -= first);
            origin[axis] = first;
        }
    }
    origin
}

// ---------------------------------------------------------------------------------------------
// Text files

/// Columns of the values of a text file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Layout {
    position: [usize; 3],
    color: Option<[usize; 3]>,
    intensity: Option<usize>,
}

impl Layout {
    /// Usual layouts, from the number of fields of a point.
    fn of_count(fields: usize) -> Option<Self> {
        let position = [0, 1, 2];
        Some(match fields {
            0..=2 => return None,
            3 => Self { position, color: None, intensity: None },
            4 | 5 => Self { position, color: None, intensity: Some(3) },
            6 => Self { position, color: Some([3, 4, 5]), intensity: None },
            _ => Self { position, color: Some([4, 5, 6]), intensity: Some(3) },
        })
    }

    /// Layout named by a header line (`x,y,z,red,green,blue`...), if it names `x`, `y`, `z`.
    fn of_header(line: &[u8]) -> Option<Self> {
        let names: Vec<String> = fields(line)
            .map(|f| String::from_utf8_lossy(f).trim_matches(['"', '\'', '/', '#']).to_ascii_lowercase())
            .filter(|n| !n.is_empty())
            .collect();
        let find = |wanted: &[&str]| names.iter().position(|n| wanted.contains(&n.as_str())).filter(|&i| i < MAX_FIELDS);
        let position = [find(&["x"])?, find(&["y"])?, find(&["z"])?];
        let color = match (find(&["r", "red"]), find(&["g", "green"]), find(&["b", "blue"])) {
            (Some(r), Some(g), Some(b)) => Some([r, g, b]),
            _ => None,
        };
        Some(Self { position, color, intensity: find(&["i", "intensity"]) })
    }

    /// Number of fields a line must have.
    fn width(&self) -> usize {
        let all = self.position.iter().chain(self.color.iter().flatten()).chain(self.intensity.iter());
        all.max().map_or(0, |&i| i + 1)
    }
}

fn fields(line: &[u8]) -> impl Iterator<Item = &[u8]> {
    line.split(|&b| b.is_ascii_whitespace() || b == b',' || b == b';').filter(|f| !f.is_empty())
}

fn number(field: &[u8]) -> Option<f64> {
    std::str::from_utf8(field).ok()?.trim_matches('"').parse().ok()
}

/// True for the lines without a point: blank, comment, or point count of a PTS scan.
fn is_skipped(line: &[u8]) -> bool {
    let line = line.trim_ascii();
    line.is_empty()
        || line.starts_with(b"#")
        || line.starts_with(b"//")
        || line.starts_with(b"%")
        || line.starts_with(b";")
        || line.iter().all(u8::is_ascii_digit)
}

/// Numbered lines of a text file that may hold a point.
fn data_lines(bytes: &[u8]) -> impl Iterator<Item = (usize, &[u8])> {
    bytes.split(|&b| b == b'\n').enumerate().map(|(i, l)| (i + 1, l)).filter(|(_, l)| !is_skipped(l))
}

fn bad_line(line: usize, text: &[u8]) -> String {
    let text: String = String::from_utf8_lossy(text.trim_ascii()).chars().take(80).collect();
    projekt_i18n::t!("engine.point_import.bad_line", line = line, text = text)
}

fn parse_text(bytes: &[u8], max_points: usize) -> Result<Loaded, String> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    // Text lines before the first point are headers; a commented one may name the columns too.
    let mut named = bytes
        .split(|&b| b == b'\n')
        .map(<[u8]>::trim_ascii)
        .take_while(|l| is_skipped(l) || fields(l).next().and_then(number).is_none())
        .filter_map(Layout::of_header)
        .last();
    let is_header = |l: &[u8]| fields(l).next().and_then(number).is_none();
    let headers = data_lines(bytes).take_while(|(_, l)| is_header(l)).count();
    let total = data_lines(bytes).skip(headers).count();
    let Some((first_line, first)) = data_lines(bytes).nth(headers) else {
        return Ok(Loaded { mesh: Mesh::points(Vec::new(), None), origin: [0.0; 3], z_up: false });
    };
    let count = fields(first).count();
    if named.is_some_and(|l| l.width() > count) {
        named = None;
    }
    let layout = named.or_else(|| Layout::of_count(count)).ok_or_else(|| bad_line(first_line, first))?;
    let width = layout.width();

    let sample = Sample::new(total, max_points);
    sample.check_capacity()?;
    let mut points = Points::with_capacity(sample.kept, layout.color.is_some(), layout.intensity.is_some());
    let mut next = 0;
    for (row, (line_number, line)) in data_lines(bytes).skip(headers).enumerate() {
        if next == sample.kept {
            break;
        }
        if row != sample.index(next) {
            continue;
        }
        next += 1;
        let mut values = [0.0f64; MAX_FIELDS];
        let mut read = 0;
        for (value, field) in values.iter_mut().take(width).zip(fields(line)) {
            *value = number(field).ok_or_else(|| bad_line(line_number, line))?;
            read += 1;
        }
        if read < width {
            return Err(bad_line(line_number, line));
        }
        points.push(
            layout.position.map(|i| values[i]),
            layout.color.map(|c| c.map(|i| values[i] as f32)),
            layout.intensity.map(|i| values[i] as f32),
        );
    }
    let color_scale = unit_color_scale(&points.colors);
    Ok(points.finish(color_scale, false))
}

/// Divisor that brings the colors to `[0, 1]`: they are written in `0..1`, `0..255` or
/// `0..65535`.
fn unit_color_scale(colors: &[[f32; 3]]) -> f32 {
    match max_channel(colors) {
        m if m <= 1.0 => 1.0,
        m if m <= 255.0 => 255.0,
        _ => 65535.0,
    }
}

fn max_channel(colors: &[[f32; 3]]) -> f32 {
    colors.iter().flatten().copied().fold(0.0, f32::max)
}

// ---------------------------------------------------------------------------------------------
// LAS and LAZ

fn load_las(path: &Path, max_points: usize) -> Result<Loaded, String> {
    let mut reader = las::Reader::from_path(path).map_err(|e| e.to_string())?;
    let total = usize::try_from(reader.header().number_of_points()).unwrap_or(usize::MAX);
    let sample = Sample::new(total, max_points);
    sample.check_capacity()?;
    let has_color = reader.header().point_format().has_color;
    let mut points = Points::with_capacity(sample.kept, has_color, true);
    let mut chunk = las::PointDataBuilder::new().for_header(reader.header()).build();
    let (mut start, mut next) = (0usize, 0usize);
    while next < sample.kept {
        let read = reader.fill_points(LAS_CHUNK, &mut chunk).map_err(|e| e.to_string())? as usize;
        if read == 0 {
            return Err(projekt_i18n::t!("engine.point_import.truncated", read = start, total = total));
        }
        let mut x = chunk.x();
        let mut y = chunk.y();
        let mut z = chunk.z();
        let mut intensity = chunk.intensity();
        let mut rgb = chunk.rgb();
        let mut at = 0;
        while next < sample.kept && sample.index(next) < start + read {
            let skip = sample.index(next) - start - at;
            let (Some(px), Some(py), Some(pz), Some(i)) = (x.nth(skip), y.nth(skip), z.nth(skip), intensity.nth(skip)) else {
                return Err(projekt_i18n::t!("engine.point_import.truncated", read = start, total = total));
            };
            let color = rgb.as_mut().and_then(|c| c.nth(skip)).map(|(r, g, b)| [f32::from(r), f32::from(g), f32::from(b)]);
            points.push([px, py, pz], color, Some(f32::from(i)));
            at += skip + 1;
            next += 1;
        }
        start += read;
    }
    // The format stores 16-bit colors, but many writers put 8-bit values in them. Colors left
    // at zero are absent: the intensity is shown instead.
    let color_scale = match max_channel(&points.colors) {
        m if m <= 0.0 => {
            points.colors.clear();
            1.0
        }
        m if m <= 255.0 => 255.0,
        _ => 65535.0,
    };
    Ok(points.finish(color_scale, true))
}

// ---------------------------------------------------------------------------------------------
// Points being read

struct Points {
    origin: Option<[f64; 3]>,
    vertices: Vec<Vertex>,
    /// Colors as written in the file, scaled by [`Points::finish`].
    colors: Vec<[f32; 3]>,
    intensities: Vec<f32>,
}

impl Points {
    fn with_capacity(n: usize, color: bool, intensity: bool) -> Self {
        Self {
            origin: None,
            vertices: Vec::with_capacity(n),
            colors: Vec::with_capacity(if color { n } else { 0 }),
            intensities: Vec::with_capacity(if intensity { n } else { 0 }),
        }
    }

    /// Adds a point; a point without finite coordinates is dropped.
    fn push(&mut self, position: [f64; 3], color: Option<[f32; 3]>, intensity: Option<f32>) {
        if !position.iter().all(|v| v.is_finite()) {
            return;
        }
        let origin = *self.origin.get_or_insert(position);
        let relative = std::array::from_fn(|k| (position[k] - origin[k]) as f32);
        self.vertices.push(Vertex { position: relative, normal: [0.0; 3], uv: [0.0; 2] });
        self.colors.extend(color);
        self.intensities.extend(intensity);
    }

    /// The point cloud, colored by the RGB values if any, else by the intensity as grey.
    fn finish(self, color_scale: f32, z_up: bool) -> Loaded {
        let linear = |v: f32| srgb_to_linear((v / color_scale).clamp(0.0, 1.0));
        let colors = if !self.colors.is_empty() {
            Some(self.colors.iter().map(|c| [linear(c[0]), linear(c[1]), linear(c[2]), 1.0]).collect())
        } else {
            grey_levels(&self.intensities)
        };
        Loaded { mesh: Mesh::points(self.vertices, colors), origin: self.origin.unwrap_or_default(), z_up }
    }
}

/// Grey colors of intensities: taken as they are in `0..1` or `0..255`, otherwise stretched
/// between their minimum and maximum. `None` when they are all zero (not recorded).
fn grey_levels(intensities: &[f32]) -> Option<Vec<[f32; 4]>> {
    let (low, high) = intensities
        .iter()
        .filter(|v| v.is_finite())
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(l, h), &v| (l.min(v), h.max(v)));
    if low > high || (low == 0.0 && high == 0.0) {
        return None;
    }
    let (base, range) = if low >= 0.0 && high <= 1.0 {
        (0.0, 1.0)
    } else if low >= 0.0 && high <= 255.0 {
        (0.0, 255.0)
    } else if high > low {
        (low, high - low)
    } else {
        (high - 1.0, 1.0)
    };
    Some(
        intensities
            .iter()
            .map(|&v| {
                let grey = srgb_to_linear(((v - base) / range).clamp(0.0, 1.0));
                [grey, grey, grey, 1.0]
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::super::geometry_common::tests::*;
    use super::*;
    use crate::tests::*;
    use projekt_graph::ParamValue;

    /// Temporary file in a directory specific to a test.
    fn temp_file(test: &str, name: &str, bytes: &[u8]) -> PathBuf {
        let d = std::env::temp_dir().join(format!("projekt-points-{test}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join(name);
        std::fs::write(&f, bytes).unwrap();
        f
    }

    fn remove(file: &Path) {
        let _ = std::fs::remove_dir_all(file.parent().unwrap());
    }

    fn load_bytes(test: &str, name: &str, bytes: &[u8], max_points: usize) -> Result<Loaded, String> {
        let f = temp_file(test, name, bytes);
        let loaded = load(&f, max_points);
        remove(&f);
        loaded
    }

    /// Position of vertex `i` in the coordinates of the file.
    fn world(l: &Loaded, i: usize) -> [f64; 3] {
        std::array::from_fn(|k| l.origin[k] + f64::from(l.mesh.vertices[i].position[k]))
    }

    fn as_read() -> Transform {
        Transform { center: false, size: None, up_axis: UP_Y }
    }

    const PLY_MESH: &str = "ply\nformat ascii 1.0\nelement vertex 4\nproperty float x\nproperty float y\nproperty float z\n\
property uchar red\nproperty uchar green\nproperty uchar blue\nelement face 2\nproperty list uchar int vertex_indices\n\
end_header\n0 0 0 255 0 0\n1 0 0 0 255 0\n1 1 0 0 0 255\n0 1 0 255 255 255\n3 0 1 2\n3 0 2 3\n";

    #[test]
    fn a_ply_mesh_keeps_its_triangles_and_colors_and_is_not_decimated() {
        let l = load_bytes("ply-mesh", "m.PLY", PLY_MESH.as_bytes(), 2).unwrap();
        assert_eq!((l.mesh.vertices.len(), l.mesh.triangle_count()), (4, 2));
        assert_eq!(l.mesh.vertex_colors().unwrap()[1], [0.0, 1.0, 0.0, 1.0]);
        assert!(!l.z_up);
    }

    /// Binary little endian PLY cloud with `double` coordinates and `uchar` colors.
    fn binary_ply(n: usize, offset: f64) -> Vec<u8> {
        let mut out = format!(
            "ply\nformat binary_little_endian 1.0\nelement vertex {n}\nproperty double x\nproperty double y\n\
property double z\nproperty uchar red\nproperty uchar green\nproperty uchar blue\nend_header\n"
        )
        .into_bytes();
        for i in 0..n {
            for v in [offset + i as f64 * 0.25, 2.0, 3.0] {
                out.extend(v.to_le_bytes());
            }
            out.extend([255, 0, (i % 256) as u8]);
        }
        out
    }

    #[test]
    fn a_ply_cloud_is_decimated_uniformly_and_keeps_its_precision() {
        let bytes = binary_ply(1000, 5_000_000.0);
        let l = load_bytes("ply-cloud", "c.ply", &bytes, 100).unwrap();
        assert!(l.mesh.is_point_cloud());
        assert_eq!(l.mesh.vertices.len(), 100);
        assert_eq!(world(&l, 1), [5_000_002.5, 2.0, 3.0], "every tenth point, without rounding");
        let c = l.mesh.vertex_colors().unwrap()[2];
        assert_eq!((c[0], c[1]), (1.0, 0.0));
        assert!((c[2] - srgb_to_linear(20.0 / 255.0)).abs() < 1e-6);
        assert_eq!(load_bytes("ply-all", "c.ply", &bytes, 0).unwrap().mesh.vertices.len(), 1000);
    }

    #[test]
    fn a_gaussian_splat_ply_is_refused() {
        let mut header = String::from("ply\nformat ascii 1.0\nelement vertex 1\n");
        for p in ["x", "y", "z", "f_dc_0", "f_dc_1", "f_dc_2", "opacity", "scale_0", "scale_1", "scale_2", "rot_0", "rot_1", "rot_2", "rot_3"] {
            header += &format!("property float {p}\n");
        }
        header += "end_header\n0 0 0 0 0 0 0 0 0 0 1 0 0 0\n";
        let e = load_bytes("gaussian", "g.ply", header.as_bytes(), 0).err().unwrap();
        assert!(e.contains(&projekt_i18n::t!("engine.point_import.gaussian")), "{e}");
    }

    #[test]
    fn xyz_with_integer_colors_comments_and_mixed_separators() {
        let text = b"\xEF\xBB\xBF# scan\r\n// other comment\r\n1 2 3 255 0 0\r\n\r\n4,5,6,0,255,0\r\n7;8;9;0;0;51\r\n";
        let l = load_bytes("xyz", "a.xyz", text, 0).unwrap();
        assert_eq!(l.mesh.vertices.len(), 3);
        assert_eq!(world(&l, 2), [7.0, 8.0, 9.0]);
        let c = l.mesh.vertex_colors().unwrap();
        assert_eq!(c[1], [0.0, 1.0, 0.0, 1.0]);
        assert!((c[2][2] - srgb_to_linear(0.2)).abs() < 1e-6);
    }

    #[test]
    fn unit_colors_and_a_csv_header_naming_the_columns() {
        let l = load_bytes("unit", "a.txt", b"0 0 0 1.0 0.5 0\n1 0 0 0 0 1\n", 0).unwrap();
        assert!((l.mesh.vertex_colors().unwrap()[0][1] - srgb_to_linear(0.5)).abs() < 1e-6);
        let csv = b"\"red\",\"green\",\"blue\",\"x\",\"y\",\"z\"\n255,0,0,1,2,3\n";
        let l = load_bytes("csv", "a.csv", csv, 0).unwrap();
        assert_eq!(world(&l, 0), [1.0, 2.0, 3.0]);
        assert_eq!(l.mesh.vertex_colors().unwrap()[0], [1.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn pts_with_a_count_line_and_intensity() {
        let l = load_bytes("pts", "a.pts", b"2\n1 2 3 -2048 255 0 0\n4 5 6 2047 0 0 255\n", 0).unwrap();
        assert_eq!(l.mesh.vertices.len(), 2);
        assert_eq!(l.mesh.vertex_colors().unwrap()[1], [0.0, 0.0, 1.0, 1.0], "the colors win over the intensity");
        // Intensity alone: grey, stretched between the extremes.
        let l = load_bytes("pts-grey", "b.pts", b"2\n1 2 3 -2048\n4 5 6 2047\n", 0).unwrap();
        let c = l.mesh.vertex_colors().unwrap();
        assert_eq!((c[0], c[1]), ([0.0, 0.0, 0.0, 1.0], [1.0; 4]));
        // Positions alone: no color.
        assert!(load_bytes("bare", "c.xyz", b"1 2 3\n", 0).unwrap().mesh.colors.is_none());
    }

    #[test]
    fn text_decimation_is_deterministic() {
        let text: String = (0..100).map(|i| format!("{i} 0 0\n")).collect();
        let l = load_bytes("decimate", "a.xyz", text.as_bytes(), 4).unwrap();
        let xs: Vec<f64> = (0..l.mesh.vertices.len()).map(|i| world(&l, i)[0]).collect();
        assert_eq!(xs, [0.0, 25.0, 50.0, 75.0]);
    }

    #[test]
    fn unreadable_files_give_clear_errors() {
        let e = load_bytes("bad", "a.xyz", b"1 2 3\n4 five 6\n", 0).err().unwrap();
        assert!(e.contains('2') && e.contains("five"), "{e}");
        assert!(load_bytes("short", "a.xyz", b"1 2 3\n4 5\n", 0).is_err());
        assert!(load_bytes("two", "a.xyz", b"1 2\n", 0).is_err());
        assert!(load_bytes("empty", "a.xyz", b"# nothing\n", 0).is_err());
        assert!(load_bytes("extension", "a.obj", b"", 0).is_err());
        assert!(load_bytes("fake-las", "a.las", b"not a las", 0).is_err());
        assert!(load(Path::new("/nonexistent/projekt.laz"), 0).is_err());
    }

    /// Writes a LAS (or LAZ, from the extension) file of `n` georeferenced points.
    fn write_las(path: &Path, n: usize, color: bool) {
        let mut builder = las::Builder::from((1, 2));
        builder.point_format = las::point::Format::new(if color { 2 } else { 0 }).unwrap();
        builder.point_format.is_compressed = path.extension().is_some_and(|e| e == "laz");
        builder.transforms = las::Vector {
            x: las::Transform { scale: 0.01, offset: 500_000.0 },
            y: las::Transform { scale: 0.01, offset: 5_000_000.0 },
            z: las::Transform { scale: 0.01, offset: 0.0 },
        };
        let mut writer = las::Writer::from_path(path, builder.into_header().unwrap()).unwrap();
        for i in 0..n {
            writer
                .write_point(las::Point {
                    x: 500_000.0 + i as f64,
                    y: 5_000_000.5,
                    z: 10.0,
                    intensity: (i * 10) as u16,
                    color: color.then(|| las::Color::new(65535, 0, 0)),
                    ..Default::default()
                })
                .unwrap();
        }
        writer.close().unwrap();
    }

    #[test]
    fn las_and_laz_load_with_colors_or_intensity() {
        for name in ["a.las", "a.laz"] {
            let f = temp_file(&format!("color-{name}"), name, b"");
            write_las(&f, 10, true);
            let l = load(&f, 0).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(l.mesh.vertices.len(), 10);
            assert!(l.z_up);
            let p = world(&l, 3);
            assert!((p[0] - 500_003.0).abs() < 1e-4 && (p[1] - 5_000_000.5).abs() < 1e-4 && (p[2] - 10.0).abs() < 1e-4, "{p:?}");
            assert_eq!(l.mesh.vertex_colors().unwrap()[0], [1.0, 0.0, 0.0, 1.0]);
            let few = load(&f, 3).unwrap();
            assert_eq!(few.mesh.vertices.len(), 3);
            assert!((world(&few, 2)[0] - 500_006.0).abs() < 1e-4);
            remove(&f);

            let f = temp_file(&format!("grey-{name}"), name, b"");
            write_las(&f, 40, false);
            let c = load(&f, 0).unwrap().mesh.vertex_colors().unwrap().to_vec();
            assert_eq!((c[0], c[39]), ([0.0, 0.0, 0.0, 1.0], [1.0; 4]), "intensity up to 390: stretched");
            remove(&f);
        }
    }

    #[test]
    fn center_normalize_and_up_axis() {
        let l = load_bytes("transform", "a.xyz", b"500000 10 0\n500004 11 2\n", 0).unwrap();
        let same = as_read().apply(&l);
        assert_eq!(same.vertices[1].position, [500_004.0, 11.0, 2.0]);
        let centered = Transform { center: true, ..as_read() }.apply(&l);
        assert_eq!(centered.vertices[0].position, [-2.0, -0.5, -1.0]);
        let fitted = Transform { center: true, size: Some(2.0), up_axis: UP_Z }.apply(&l);
        assert_eq!(fitted.vertices[1].position, [1.0, 0.5, -0.25], "Z up becomes Y up");
        // Without centering, the normalization keeps the center in place.
        let kept = Transform { size: Some(1.0), ..as_read() }.apply(&l);
        assert_eq!(kept.vertices[1].position, [500_002.5, 10.625, 1.25]);
        // Automatic axis: Z up only for the formats that are.
        let automatic = Transform { up_axis: 0, ..as_read() };
        assert_eq!(automatic.apply(&l).vertices[0].position[1], 10.0);
        let las = Loaded { z_up: true, ..l };
        assert_eq!(automatic.apply(&las).vertices[0].position[1], 0.0);
        assert_eq!(as_read().apply(&las).vertices[0].position[1], 10.0);
    }

    #[test]
    fn the_node_imports_the_file_and_notices_its_modification() {
        let Some(mut e) = engine() else { return };
        let f = temp_file("node", "a.xyz", b"0 0 0\n4 0 0\n");
        let mut g = new_history();
        let n = add_node(&mut g, "geometry.import_point_cloud");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.error(n), Some(projekt_i18n::t!("engine.point_import.no_file").as_str()));
        param(&mut g, n, "file", ParamValue::Text(f.display().to_string()));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.error(n), None);
        let geo = e.geometry(n).expect("geometry");
        assert_eq!((geo.vertex_count(), geo.mesh.triangle_count()), (2, 0));
        assert_eq!(geo.mesh.vertices[1].position, [0.5, 0.0, 0.0], "centered and normalized by default");
        std::fs::write(&f, b"0 0 0\n4 0 0\n8 0 0\n").unwrap();
        // Files are checked at most twice per second: the change is made visible at once.
        crate::files::expire_stamp(&f);
        e.evaluate(g.graph(), 0.1, &[n]).unwrap();
        assert_eq!(e.geometry(n).expect("geometry").vertex_count(), 3, "reloaded");
        param(&mut g, n, "max_points", ParamValue::Int(1));
        e.evaluate(g.graph(), 0.2, &[n]).unwrap();
        assert_eq!(e.geometry(n).expect("geometry").vertex_count(), 1);
        remove(&f);
    }

    /// `cargo test --release -p projekt-engine --lib import_point_cloud::tests::bench -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn bench_one_million_binary_ply() {
        let f = temp_file("bench", "a.ply", &binary_ply(1_000_000, 0.0));
        let start = std::time::Instant::now();
        let l = load(&f, 2_000_000).unwrap();
        let mesh = Transform { center: true, size: Some(1.0), up_axis: UP_Z }.apply(&l);
        println!("1M point binary PLY: {:.0} ms", start.elapsed().as_secs_f64() * 1000.0);
        assert_eq!(mesh.vertices.len(), 1_000_000);
        remove(&f);
    }
}
