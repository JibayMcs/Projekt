//! `geometry.import_splats`: a Gaussian splat scene read from a file, output as a geometry
//! with splats only (empty mesh) and one identity instance, drawn by `texture.render3d`.
//!
//! Formats (chosen by the extension, then by the content):
//! - `.ply`: 3D Gaussian Splatting files in the INRIA layout (`f_dc_*`, `f_rest_*`, `opacity`,
//!   `scale_*`, `rot_*`), as written by the reference trainer, Meshroom's Gaussian splatting
//!   pipeline, gsplat, nerfstudio or Postshot (see [`crate::ply::read_gaussian_splats`]);
//! - `.splat` (antimatter15 web viewer): 32 bytes per splat, position `f32 x3`, linear scale
//!   `f32 x3`, display color and opacity `u8 x4`, rotation `u8 x4` (`w, x, y, z`, `(v - 128) / 128`);
//! - `.spz` (Niantic): a gzip stream, versions 2 and 3, quantized positions (24-bit fixed
//!   point), alphas, colors, log scales, rotations (three components in version 2, "smallest
//!   three" in version 3) and spherical harmonics (8 bits).
//!
//! Coordinate frames: every format is first brought to the frame of the 3DGS trainers (the
//! COLMAP camera frame: X right, Y DOWN, Z forward). `.ply` and `.splat` files already are in
//! it; `.spz` files store X right, Y up, Z back, and are flipped on Y and Z on reading. The
//! `up_axis` parameter then turns the scene so that its up direction becomes +Y, the up axis
//! of Projekt: "Y down" (the default) suits the scenes trained from photos (Meshroom, gsplat,
//! nerfstudio...), "Y up" keeps the data as is, "Z up" suits the scenes made in a Z up world.
//! The rotation also rotates the spherical harmonics, so the view-dependent colors stay right.
//!
//! Then, in order: deterministic decimation to `max_splats` (evenly spread indices, always the
//! same ones for a given file), truncation of the spherical harmonics to `sh_degree`,
//! centering and size normalization (on the 1 % to 99 % percentiles of the centers per axis,
//! so that a few far floaters do not shift or shrink the scene), then the scale and opacity
//! multipliers.
//!
//! The file is watched (date and size): a modification reloads it live, like `geometry.import_gltf`.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::geometry_common::{GeometryNode, Producer};
use crate::files::resolve_path;
use crate::geometry::Geometry;
use crate::render3d::Mat4;
use crate::splats::{MAX_SPLATS, SplatCloud, normalize_quaternion, rest_coefficients};
use crate::{Context, Params, operator};

/// Up axis of the file (`up_axis` parameter).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum UpAxis {
    YUp,
    ZUp,
    YDown,
    /// Detected from the splats: see [`detect_up`].
    Auto,
}

impl UpAxis {
    fn from_index(i: i32) -> Self {
        match i {
            0 => Self::YUp,
            1 => Self::ZUp,
            2 => Self::YDown,
            _ => Self::Auto,
        }
    }

    /// Rotation that brings the up direction of the file to +Y.
    fn matrix(self) -> Mat4 {
        match self {
            Self::YUp => crate::render3d::identity(),
            // (x, y, z) -> (x, z, -y)
            Self::ZUp => [[1.0, 0.0, 0.0, 0.0], [0.0, 0.0, -1.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0]],
            // (x, y, z) -> (x, -y, -z): half turn around X.
            Self::YDown => crate::geometry::scale([1.0, -1.0, -1.0]),
            // Resolved by `orient` before any use.
            Self::Auto => crate::render3d::identity(),
        }
    }
}

/// Rotation that brings the direction `+axis` (or `-axis` if `positive` is false) to +Y.
/// The matrix is column-major: column j is the image of the basis vector j.
fn up_to_y(axis: usize, positive: bool) -> Mat4 {
    let m: [[f32; 3]; 3] = match (axis, positive) {
        (0, true) => [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
        (0, false) => [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
        (1, true) => [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        (1, false) => [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]],
        (_, true) => [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]],
        (_, false) => [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]],
    };
    [[m[0][0], m[0][1], m[0][2], 0.0], [m[1][0], m[1][1], m[1][2], 0.0], [m[2][0], m[2][1], m[2][2], 0.0], [0.0, 0.0, 0.0, 1.0]]
}

/// Splats sampled by the up axis detection.
const DETECT_SAMPLES: usize = 200_000;

/// Up direction of a scan, as (axis, positive). A scene captured by walking around (garden,
/// room, street) is much thinner vertically than horizontally: the up axis is the thinnest
/// side of the 2 % to 98 % box of the centers, when it is clearly thinner than the two others.
/// Its sign comes from the far splats: the sky (or a ceiling light) is brighter than the
/// ground. Without a clear answer (an object turned around, a dark scene), the convention of
/// the scenes trained from photos, Y down, is kept.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
pub(crate) fn detect_up(cloud: &SplatCloud) -> (usize, bool) {
    const FALLBACK: (usize, bool) = (1, false);
    let n = cloud.len();
    if n < 16 {
        return FALLBACK;
    }
    let step = n.div_ceil(DETECT_SAMPLES).max(1);
    let sample: Vec<usize> = (0..n).step_by(step).collect();
    let mut low = [0.0f32; 3];
    let mut high = [0.0f32; 3];
    let mut middle = [0.0f32; 3];
    let mut axis_values: Vec<f32> = Vec::with_capacity(sample.len());
    for k in 0..3 {
        axis_values.clear();
        axis_values.extend(sample.iter().map(|&i| cloud.positions[i][k]).filter(|v| v.is_finite()));
        if axis_values.len() < 16 {
            return FALLBACK;
        }
        axis_values.sort_unstable_by(f32::total_cmp);
        let at = |q: f32| axis_values[((axis_values.len() - 1) as f32 * q).round() as usize];
        low[k] = at(0.02);
        high[k] = at(0.98);
        middle[k] = at(0.5);
    }
    let extent: [f32; 3] = std::array::from_fn(|k| high[k] - low[k]);
    let axis = (0..3).min_by(|&a, &b| extent[a].total_cmp(&extent[b])).unwrap_or(1);
    let others = (0..3).filter(|&k| k != axis).map(|k| extent[k]).fold(f32::MAX, f32::min);
    if !(extent[axis] < 0.6 * others) {
        return FALLBACK;
    }
    // Far splats: beyond the 70th percentile of the distances to the median point.
    let distance = |i: usize| -> f32 {
        let p = cloud.positions[i];
        ((p[0] - middle[0]).powi(2) + (p[1] - middle[1]).powi(2) + (p[2] - middle[2]).powi(2)).sqrt()
    };
    let mut distances: Vec<f32> = sample.iter().map(|&i| distance(i)).filter(|d| d.is_finite()).collect();
    distances.sort_unstable_by(f32::total_cmp);
    let threshold = distances[((distances.len() - 1) as f32 * 0.7) as usize];
    let (mut above, mut below) = ((0.0f64, 0usize), (0.0f64, 0usize));
    for &i in &sample {
        if !(distance(i) > threshold) || cloud.opacities[i] < 0.1 {
            continue;
        }
        let c = cloud.display_color(i);
        let luma = f64::from(0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]);
        if cloud.positions[i][axis] > middle[axis] {
            above = (above.0 + luma, above.1 + 1);
        } else {
            below = (below.0 + luma, below.1 + 1);
        }
    }
    if above.1 < 32 || below.1 < 32 {
        return FALLBACK;
    }
    let (above, below) = (above.0 / above.1 as f64, below.0 / below.1 as f64);
    if (above - below).abs() < 0.03 {
        return FALLBACK;
    }
    (axis, above > below)
}

/// Settings of the import, read from the parameters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ImportSettings {
    pub up_axis: UpAxis,
    pub max_splats: usize,
    pub sh_degree: u8,
    pub center: bool,
    /// Target size of the largest side, if normalized.
    pub normalize: Option<f32>,
    pub scale_multiplier: f32,
    pub opacity_multiplier: f32,
}

impl Default for ImportSettings {
    fn default() -> Self {
        Self {
            up_axis: UpAxis::YDown,
            max_splats: 3_000_000,
            sh_degree: 3,
            center: true,
            normalize: None,
            scale_multiplier: 1.0,
            opacity_multiplier: 1.0,
        }
    }
}

/// Fingerprint of a file: date and size.
type Fingerprint = Option<(SystemTime, u64)>;

#[derive(Default)]
struct ImportSplats {
    /// Last cloud read, oriented, decimated and truncated: (path, fingerprint, up axis, max,
    /// degree) and the cloud. The cheap steps (center, size, multipliers) are redone from it.
    #[allow(clippy::type_complexity)]
    oriented: Option<((PathBuf, Fingerprint, UpAxis, usize, u8), SplatCloud)>,
}

/// Stamp of the file, checked on disk at most once per [`crate::files::STAMP_INTERVAL`].
fn fingerprint(path: &Path) -> Fingerprint {
    crate::files::stamp(path)
}

fn settings(ctx: &Context<'_>) -> ImportSettings {
    let p = &ctx.params;
    ImportSettings {
        up_axis: UpAxis::from_index(p.int("up_axis")),
        max_splats: p.int("max_splats").max(1) as usize,
        sh_degree: p.int("sh_degree").clamp(0, 3) as u8,
        center: p.bool("center"),
        normalize: p.bool("normalize").then(|| p.float("size").max(1e-6)),
        scale_multiplier: p.float("scale_multiplier").max(0.0),
        opacity_multiplier: p.float("opacity_multiplier").max(0.0),
    }
}

impl Producer for ImportSplats {
    fn produce(&mut self, ctx: &Context<'_>) -> Result<Geometry, String> {
        let text = ctx.params.text("file");
        if text.trim().is_empty() {
            return Err(projekt_i18n::t!("engine.splats.no_file"));
        }
        let path = resolve_path(&text, ctx.project_folder);
        let s = settings(ctx);
        let seen = fingerprint(&path);
        let key = (path.clone(), seen, s.up_axis, s.max_splats, s.sh_degree);
        if self.oriented.as_ref().is_none_or(|(k, _)| *k != key || seen.is_none()) {
            self.oriented = None;
            let cloud = read_splats(&path)?;
            self.oriented = Some((key, orient(cloud, &s)));
        }
        let (_, cloud) = self.oriented.as_ref().expect("cloud read");
        Ok(Geometry::from_splats(finish(cloud.clone(), &s)))
    }

    /// A file modified on disk is read again (noticed within [`crate::files::STAMP_INTERVAL`]).
    fn external_signature(&self, params: &Params<'_>, project_folder: Option<&Path>) -> u64 {
        let path = resolve_path(&params.text("file"), project_folder);
        let mut h = DefaultHasher::new();
        crate::files::stamp(&path).hash(&mut h);
        h.finish()
    }
}

operator!("geometry.import_splats", GeometryNode<ImportSplats>);

/// Decimation, degree and up axis: the steps that depend on the file only.
pub(crate) fn orient(cloud: SplatCloud, s: &ImportSettings) -> SplatCloud {
    let n = cloud.len();
    let mut cloud = if n > s.max_splats {
        // Index i is kept when floor(i * max / n) changes at i: exactly `max` evenly spread splats.
        let (max, total) = (s.max_splats as u64, n as u64);
        cloud.retain_indices(|i| (i as u64 * max) / total != ((i as u64 + 1) * max) / total)
    } else {
        cloud
    };
    if cloud.sh_degree > s.sh_degree {
        cloud = cloud.with_degree(s.sh_degree);
    }
    let matrix = match s.up_axis {
        UpAxis::Auto => {
            let (axis, positive) = detect_up(&cloud);
            ((axis, positive) != (1, true)).then(|| up_to_y(axis, positive))
        }
        UpAxis::YUp => None,
        other => Some(other.matrix()),
    };
    if let Some(m) = matrix {
        cloud = cloud.transformed(&m);
    }
    cloud
}

/// Centering, size normalization and multipliers.
pub(crate) fn finish(mut cloud: SplatCloud, s: &ImportSettings) -> SplatCloud {
    if let Some((low, high)) = robust_bounds(&cloud) {
        let middle: [f32; 3] = std::array::from_fn(|k| (low[k] + high[k]) * 0.5);
        let side = (0..3).map(|k| high[k] - low[k]).fold(0.0f32, f32::max);
        let offset = if s.center { middle } else { [0.0; 3] };
        let factor = match s.normalize {
            Some(size) if side > 1e-12 => size / side,
            _ => 1.0,
        };
        if offset != [0.0; 3] || factor != 1.0 {
            for p in &mut cloud.positions {
                *p = std::array::from_fn(|k| (p[k] - offset[k]) * factor);
            }
        }
        if factor != 1.0 {
            for v in &mut cloud.scales {
                *v = v.map(|x| x * factor);
            }
        }
    }
    if s.scale_multiplier != 1.0 {
        for v in &mut cloud.scales {
            *v = v.map(|x| x * s.scale_multiplier);
        }
    }
    if s.opacity_multiplier != 1.0 {
        for o in &mut cloud.opacities {
            *o = (*o * s.opacity_multiplier).clamp(0.0, 1.0);
        }
    }
    cloud
}

/// Box of the 1 % and 99 % percentiles of the centers on each axis (the whole box below
/// 100 splats); `None` if the cloud is empty.
fn robust_bounds(cloud: &SplatCloud) -> Option<([f32; 3], [f32; 3])> {
    let n = cloud.len();
    if n < 100 {
        return cloud.bounds();
    }
    let (lo, hi) = (n / 100, n - 1 - n / 100);
    let mut low = [0.0; 3];
    let mut high = [0.0; 3];
    let mut values: Vec<f32> = Vec::with_capacity(n);
    for k in 0..3 {
        values.clear();
        values.extend(cloud.positions.iter().map(|p| p[k]).filter(|v| v.is_finite()));
        if values.is_empty() {
            return None;
        }
        let (lo, hi) = (lo.min(values.len() - 1), hi.min(values.len() - 1));
        low[k] = *values.select_nth_unstable_by(lo, f32::total_cmp).1;
        high[k] = *values.select_nth_unstable_by(hi, f32::total_cmp).1;
    }
    Some((low, high))
}

/// Reads a splat file, in the frame of the 3DGS trainers (see the module documentation).
pub(crate) fn read_splats(path: &Path) -> Result<SplatCloud, String> {
    let error = |e: &dyn std::fmt::Display| projekt_i18n::t!("engine.splats.read_failed", path = path.display(), e = e);
    let extension = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let bytes = std::fs::read(path).map_err(|e| error(&e))?;
    let cloud = if extension == "ply" || bytes.starts_with(b"ply") {
        crate::ply::splats_from_ply(&crate::ply::Ply::parse(&bytes).map_err(|e| error(&e))?).map_err(|e| error(&e))?
    } else if extension == "spz" || bytes.starts_with(&[0x1f, 0x8b]) {
        parse_spz(&bytes).map_err(|e| error(&e))?
    } else if extension == "splat" {
        parse_splat(&bytes).map_err(|e| error(&e))?
    } else {
        return Err(error(&projekt_i18n::t!("engine.splats.unknown_format")));
    };
    if cloud.is_empty() {
        return Err(error(&projekt_i18n::t!("engine.splats.empty")));
    }
    Ok(cloud)
}

/// antimatter15 `.splat`: 32 bytes per splat, no spherical harmonics beyond degree 0.
pub(crate) fn parse_splat(bytes: &[u8]) -> Result<SplatCloud, String> {
    if !bytes.len().is_multiple_of(32) {
        return Err(projekt_i18n::t!("engine.splats.bad_splat_size", size = bytes.len()));
    }
    let n = bytes.len() / 32;
    if n > MAX_SPLATS {
        return Err(projekt_i18n::t!("engine.splats.too_many", count = n, max = MAX_SPLATS));
    }
    let mut cloud = SplatCloud::with_capacity(n, 0);
    let f = |b: &[u8], k: usize| f32::from_le_bytes([b[4 * k], b[4 * k + 1], b[4 * k + 2], b[4 * k + 3]]);
    for b in bytes.as_chunks::<32>().0 {
        let color = &b[24..28];
        let r = &b[28..32];
        let q = [r[0], r[1], r[2], r[3]].map(|v| (f32::from(v) - 128.0) / 128.0);
        cloud.push(
            [f(b, 0), f(b, 1), f(b, 2)],
            [f(b, 3), f(b, 4), f(b, 5)],
            normalize_quaternion(q),
            f32::from(color[3]) / 255.0,
            [0, 1, 2].map(|k| (f32::from(color[k]) / 255.0 - 0.5) / crate::splats::SH_C0),
            &[],
        );
    }
    Ok(cloud)
}

/// Magic number of `.spz` files (`NGSP`, little endian).
const SPZ_MAGIC: u32 = 0x5053_474e;
/// Scale of the quantized degree 0 colors of `.spz` files.
const SPZ_COLOR_SCALE: f32 = 0.15;

/// Niantic `.spz`, versions 2 and 3 (gzip compressed).
///
/// The output size is bounded before decompressing the body: the 16 byte header gives the
/// number of splats, the degree and the version, which fix the size of every section. A stream
/// that inflates to more than that is rejected, so a small gzip bomb cannot exhaust the memory.
pub(crate) fn parse_spz(bytes: &[u8]) -> Result<SplatCloud, String> {
    let truncated = || projekt_i18n::t!("engine.splats.spz_truncated");
    let mut decoder = flate2::read::GzDecoder::new(bytes);
    let mut header = [0u8; 16];
    decoder.read_exact(&mut header).map_err(|e| match e.kind() {
        std::io::ErrorKind::UnexpectedEof => truncated(),
        _ => e.to_string(),
    })?;
    let word = |o: usize| u32::from_le_bytes([header[o], header[o + 1], header[o + 2], header[o + 3]]);
    if word(0) != SPZ_MAGIC {
        return Err(projekt_i18n::t!("engine.splats.spz_bad_magic"));
    }
    let version = word(4);
    if !(2..=3).contains(&version) {
        return Err(projekt_i18n::t!("engine.splats.spz_bad_version", version = version));
    }
    let n = word(8) as usize;
    if n > MAX_SPLATS {
        return Err(projekt_i18n::t!("engine.splats.too_many", count = n, max = MAX_SPLATS));
    }
    let degree = header[12];
    if degree > 3 {
        return Err(projekt_i18n::t!("engine.splats.spz_bad_degree", degree = degree));
    }
    let fractional_bits = u32::from(header[13]);
    let k = rest_coefficients(degree);
    let rotation_bytes = if version >= 3 { 4 } else { 3 };
    let sizes = [n * 9, n, n * 3, n * 3, n * rotation_bytes, n * k * 3];
    let expected = 16 + sizes.iter().sum::<usize>();
    // One byte more than expected is read, to tell an oversized stream from an exact one.
    let mut data = header.to_vec();
    decoder
        .take((expected - 16) as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    if data.len() < expected {
        return Err(truncated());
    }
    if data.len() > expected {
        return Err(projekt_i18n::t!("engine.splats.spz_too_large", size = expected));
    }
    let mut sections = Vec::with_capacity(6);
    let mut offset = 16;
    for size in sizes {
        sections.push(&data[offset..offset + size]);
        offset += size;
    }
    let [positions, alphas, colors, scales, rotations, sh] = [0, 1, 2, 3, 4, 5].map(|i| sections[i]);
    let position_scale = 1.0 / (1u64 << fractional_bits.min(31)) as f32;
    let mut cloud = SplatCloud::with_capacity(n, degree);
    let mut rest = vec![0.0f32; 3 * k];
    for i in 0..n {
        let position: [f32; 3] = std::array::from_fn(|c| {
            let b = &positions[(i * 3 + c) * 3..][..3];
            let v = i32::from(b[0]) | (i32::from(b[1]) << 8) | (i32::from(b[2]) << 16);
            // Sign extension of the 24-bit value.
            ((v << 8) >> 8) as f32 * position_scale
        });
        let scale: [f32; 3] = std::array::from_fn(|c| (f32::from(scales[i * 3 + c]) / 16.0 - 10.0).exp());
        // spz quaternions are (x, y, z, w).
        let [x, y, z, w] = if version >= 3 {
            smallest_three(&rotations[i * 4..][..4])
        } else {
            let r = &rotations[i * 3..][..3];
            let xyz = [r[0], r[1], r[2]].map(|v| f32::from(v) / 127.5 - 1.0);
            let w = (1.0 - xyz.iter().map(|v| v * v).sum::<f32>()).max(0.0).sqrt();
            [xyz[0], xyz[1], xyz[2], w]
        };
        let dc: [f32; 3] = std::array::from_fn(|c| (f32::from(colors[i * 3 + c]) / 255.0 - 0.5) / SPZ_COLOR_SCALE);
        // spz interleaves the channels (coefficient-major); the cloud is channel-major.
        for j in 0..k {
            for c in 0..3 {
                rest[c * k + j] = (f32::from(sh[(i * k + j) * 3 + c]) - 128.0) / 128.0;
            }
        }
        cloud.push(position, scale, normalize_quaternion([w, x, y, z]), f32::from(alphas[i]) / 255.0, dc, &rest);
    }
    // spz stores X right, Y up, Z back: flip Y and Z to reach the frame of the PLY files.
    Ok(cloud.transformed(&crate::geometry::scale([1.0, -1.0, -1.0])))
}

/// Quaternion `(x, y, z, w)` of the "smallest three" encoding of `.spz` version 3: the index of
/// the largest component in the 2 top bits, then the three others as 9 bits of magnitude
/// (scaled by `1 / sqrt(2)`) and 1 sign bit each, the last component in the lowest bits.
fn smallest_three(b: &[u8]) -> [f32; 4] {
    let mut comp = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    let mask = (1u32 << 9) - 1;
    let largest = (comp >> 30) as usize;
    let mut q = [0.0f32; 4];
    let mut sum = 0.0;
    for i in (0..4).rev() {
        if i != largest {
            let magnitude = comp & mask;
            let negative = (comp >> 9) & 1 == 1;
            comp >>= 10;
            let v = std::f32::consts::FRAC_1_SQRT_2 * magnitude as f32 / mask as f32;
            q[i] = if negative { -v } else { v };
            sum += q[i] * q[i];
        }
    }
    q[largest] = (1.0 - sum).max(0.0).sqrt();
    q
}

#[cfg(test)]
mod tests {
    use super::super::geometry_common::tests::*;
    use super::*;
    use crate::tests::*;
    use projekt_graph::ParamValue;
    use std::io::Write;

    fn test_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("projekt-splats-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn close(a: f32, b: f32, eps: f32) -> bool {
        (a - b).abs() <= eps
    }

    /// A binary little endian 3DGS PLY of two splats, degree 1.
    fn tiny_ply() -> Vec<u8> {
        let mut names: Vec<String> = ["x", "y", "z", "nx", "ny", "nz", "f_dc_0", "f_dc_1", "f_dc_2"].map(String::from).to_vec();
        names.extend((0..9).map(|k| format!("f_rest_{k}")));
        names.extend(["opacity", "scale_0", "scale_1", "scale_2", "rot_0", "rot_1", "rot_2", "rot_3"].map(String::from));
        let mut out = format!("ply\nformat binary_little_endian 1.0\nelement vertex 2\n{}end_header\n", names.iter().map(|n| format!("property float {n}\n")).collect::<String>()).into_bytes();
        for i in 0..2 {
            let mut row = vec![i as f32, 2.0, 3.0, 0.0, 0.0, 0.0, 1.0, 0.0, -1.0];
            row.extend((0..9).map(|k| k as f32 * 0.1));
            row.extend([0.0, 0.1f32.ln(), 0.2f32.ln(), 0.3f32.ln(), 1.0, 0.0, 0.0, 0.0]);
            for v in row {
                out.extend(v.to_le_bytes());
            }
        }
        out
    }

    fn tiny_splat() -> Vec<u8> {
        let mut out = Vec::new();
        for (p, color) in [([1.0f32, 2.0, 3.0], [255u8, 0, 0, 128]), ([-1.0, 0.0, 0.5], [0, 255, 0, 255])] {
            for v in p {
                out.extend(v.to_le_bytes());
            }
            for v in [0.1f32, 0.2, 0.3] {
                out.extend(v.to_le_bytes());
            }
            out.extend(color);
            // 90 degrees around Z: (cos 45, 0, 0, sin 45).
            out.extend([218u8, 128, 128, 218]);
        }
        out
    }

    /// A `.spz` file (gzip) of one splat at (1, -2, 0.5), degree 1, in the given version.
    fn tiny_spz(version: u32) -> Vec<u8> {
        let mut raw = Vec::new();
        raw.extend(SPZ_MAGIC.to_le_bytes());
        raw.extend(version.to_le_bytes());
        raw.extend(1u32.to_le_bytes());
        raw.extend([1u8, 12, 0, 0]);
        for v in [1.0f32, -2.0, 0.5] {
            let fixed = (v * 4096.0).round() as i32;
            raw.extend(&fixed.to_le_bytes()[..3]);
        }
        raw.push(255); // alpha
        raw.extend([255u8, 128, 0]); // colors
        raw.extend([160u8, 144, 128]); // scales: exp(0), exp(-1), exp(-2)
        if version >= 3 {
            // Identity: largest component w (index 3), the others zero.
            raw.extend((3u32 << 30).to_le_bytes());
        } else {
            raw.extend([128u8, 128, 128]);
        }
        // Degree 1: 3 coefficients x 3 channels, interleaved. Red channel of coefficient 0 = 1.
        raw.extend([255u8, 128, 128, 128, 128, 128, 128, 128, 128]);
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(&raw).unwrap();
        gz.finish().unwrap()
    }

    #[test]
    fn a_3dgs_ply_is_read_with_activated_values() {
        let d = test_dir("ply");
        let f = d.join("scene.ply");
        std::fs::write(&f, tiny_ply()).unwrap();
        let c = read_splats(&f).expect("ply splats");
        assert_eq!((c.len(), c.sh_degree), (2, 1));
        assert_eq!(c.positions[1], [1.0, 2.0, 3.0]);
        assert!(close(c.scales[0][1], 0.2, 1e-5));
        assert!(close(c.opacities[0], 0.5, 1e-6));
        assert!(close(c.rest_of(0)[8], 0.8, 1e-6));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn an_antimatter15_splat_file_is_read() {
        let c = parse_splat(&tiny_splat()).expect("splat");
        assert_eq!((c.len(), c.sh_degree), (2, 0));
        assert_eq!(c.positions[0], [1.0, 2.0, 3.0]);
        assert_eq!(c.scales[0], [0.1, 0.2, 0.3]);
        assert!(close(c.opacities[0], 128.0 / 255.0, 1e-6));
        assert!(close(c.display_color(0)[0], 1.0, 1e-5) && close(c.display_color(0)[1], 0.0, 1e-5));
        let q = c.rotations[0];
        assert!(close(q[0], q[3], 1e-6) && close(q[0], std::f32::consts::FRAC_1_SQRT_2, 1e-2), "{q:?}");
        assert!(parse_splat(&[0u8; 33]).is_err(), "not a multiple of 32 bytes");
    }

    #[test]
    fn spz_files_of_versions_2_and_3_are_read() {
        for version in [2, 3] {
            let c = parse_spz(&tiny_spz(version)).unwrap_or_else(|e| panic!("spz v{version}: {e}"));
            assert_eq!((c.len(), c.sh_degree), (1, 1));
            // Y and Z flipped to the frame of the PLY files.
            let p = c.positions[0];
            assert!(close(p[0], 1.0, 1e-3) && close(p[1], 2.0, 1e-3) && close(p[2], -0.5, 1e-3), "{p:?}");
            let s = c.scales[0];
            assert!(close(s[0], 1.0, 1e-4) && close(s[1], (-1.0f32).exp(), 1e-4) && close(s[2], (-2.0f32).exp(), 1e-4), "{s:?}");
            assert!(close(c.opacities[0], 1.0, 1e-6));
            assert!(close(c.dc[0][0], (1.0 - 0.5) / SPZ_COLOR_SCALE, 1e-4));
            assert!(close(c.dc[0][1], (128.0 / 255.0 - 0.5) / SPZ_COLOR_SCALE, 1e-4));
            let q = c.rotations[0];
            // The identity, turned by the half turn around X of the flip.
            assert!(close(q[1].abs(), 1.0, 1e-3), "half turn around X: {q:?}");
            // Coefficient 0 of degree 1 (basis -C1 y): flipped by the Y flip.
            let r = c.rest_of(0);
            assert!(close(r[0], -127.0 / 128.0, 1e-5) && r[1] == 0.0 && r[3] == 0.0, "{r:?}");
        }
        assert!(parse_spz(b"not gzip").is_err());
    }

    #[test]
    fn a_gzip_bomb_behind_a_valid_spz_header_is_rejected() {
        // A header announcing one splat, then 8 MiB of zeros once inflated: refused without
        // inflating the whole stream.
        let mut raw = Vec::new();
        raw.extend(SPZ_MAGIC.to_le_bytes());
        raw.extend(2u32.to_le_bytes());
        raw.extend(1u32.to_le_bytes());
        raw.extend([0u8, 0, 0, 0]);
        raw.extend(vec![0u8; 8 << 20]);
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(&raw).unwrap();
        let bomb = gz.finish().unwrap();
        assert!(bomb.len() < 64 << 10, "the bomb is small: {} bytes", bomb.len());
        let err = parse_spz(&bomb).expect_err("oversized stream");
        assert!(err.contains("plus grand"), "{err}");
    }

    #[test]
    fn smallest_three_decodes_a_quarter_turn() {
        // (x, y, z, w) = (0, 0, sin 45, cos 45): largest w (3), then z, y, x stored low to high.
        let mag = (0.5f32.sqrt() / std::f32::consts::FRAC_1_SQRT_2 * 511.0).round() as u32;
        let comp = (3u32 << 30) | mag; // z in the lowest 10 bits, positive
        let q = smallest_three(&comp.to_le_bytes());
        assert!(close(q[2], std::f32::consts::FRAC_1_SQRT_2, 2e-3) && close(q[3], std::f32::consts::FRAC_1_SQRT_2, 2e-3), "{q:?}");
    }

    #[test]
    fn decimation_degree_up_axis_and_normalization_apply_in_order() {
        let mut c = SplatCloud::new(2);
        for i in 0..1000 {
            let rest: Vec<f32> = (0..24).map(|k| k as f32).collect();
            c.push([i as f32, 0.0, 1.0], [0.5; 3], [1.0, 0.0, 0.0, 0.0], 0.5, [0.0; 3], &rest);
        }
        let s = ImportSettings { max_splats: 300, sh_degree: 1, up_axis: UpAxis::YDown, ..Default::default() };
        let o = orient(c.clone(), &s);
        assert_eq!((o.len(), o.sh_degree), (300, 1));
        assert_eq!(o, orient(c.clone(), &s), "the decimation is deterministic");
        assert_eq!(o.positions[0][2], -1.0, "Y down: half turn around X");
        // The degree 1 terms along Y and Z change sign, the one along X does not.
        assert_eq!(&o.rest_of(0)[..3], &[-0.0, -1.0, 2.0]);
        let z_up = orient(c.clone(), &ImportSettings { up_axis: UpAxis::ZUp, ..Default::default() });
        assert_eq!(z_up.positions[5], [5.0, 1.0, 0.0], "Z up: +Z becomes +Y");

        let f = finish(o, &ImportSettings { center: true, normalize: Some(2.0), scale_multiplier: 2.0, opacity_multiplier: 4.0, ..Default::default() });
        let (lo, hi) = f.bounds().unwrap();
        assert!(close(lo[0], -1.0, 0.05) && close(hi[0], 1.0, 0.05), "{lo:?} {hi:?}");
        assert!(close(lo[2], 0.0, 1e-5));
        assert!(close(f.scales[0][0], 0.5 * 2.0 / 999.0 * 2.0, 1e-3), "{}", f.scales[0][0]);
        assert_eq!(f.opacities[0], 1.0, "the opacity is clamped to 1");
    }

    #[test]
    fn the_import_splats_node_reads_each_format_and_reloads() {
        let Some(mut e) = engine() else { return };
        let d = test_dir("node");
        let mut g = new_history();
        let n = add_node(&mut g, "geometry.import_splats");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.error(n).is_some(), "no file");
        for (name, bytes, count) in [("a.ply", tiny_ply(), 2), ("b.splat", tiny_splat(), 2), ("c.spz", tiny_spz(3), 1)] {
            let f = d.join(name);
            std::fs::write(&f, &bytes).unwrap();
            param(&mut g, n, "file", ParamValue::Text(f.display().to_string()));
            e.evaluate(g.graph(), 0.0, &[n]).unwrap();
            assert_eq!(e.error(n), None, "{name}");
            let geo = e.geometry(n).expect("geometry");
            assert_eq!((geo.splat_count(), geo.instance_count(), geo.vertex_count()), (count, 1, 0), "{name}");
            assert_eq!(geo.instances[0].matrix, crate::render3d::identity());
        }
        // Live reload: the file is rewritten with one more splat.
        let f = d.join("b.splat");
        param(&mut g, n, "file", ParamValue::Text(f.display().to_string()));
        e.evaluate(g.graph(), 0.1, &[n]).unwrap();
        assert_eq!(e.geometry(n).unwrap().splat_count(), 2);
        let mut three = tiny_splat();
        three.extend_from_slice(&tiny_splat()[..32]);
        std::fs::write(&f, &three).unwrap();
        // Files are checked at most twice per second: the change is made visible at once.
        crate::files::expire_stamp(&f);
        e.evaluate(g.graph(), 0.2, &[n]).unwrap();
        assert_eq!(e.error(n), None);
        assert_eq!(e.geometry(n).unwrap().splat_count(), 3, "the modified file is read again");
        let _ = std::fs::remove_dir_all(d);
    }

    /// Flat outdoor scene, thin along `axis`: bright sky splats far on the `up_positive` side,
    /// dark ground splats far on the other side, and a dense central band.
    fn outdoor(axis: usize, up_positive: bool) -> SplatCloud {
        let mut c = SplatCloud::default();
        let sign = if up_positive { 1.0 } else { -1.0 };
        let mut push = |p: [f32; 3], bright: bool| {
            // display color = 0.5 + SH_C0 * dc: dc = +-1.5 gives about 0.92 or 0.08.
            let dc = if bright { 1.5 } else { -1.5 };
            c.push(p, [0.01; 3], [1.0, 0.0, 0.0, 0.0], 0.9, [dc; 3], &[]);
        };
        let mut seed = 1u32;
        let mut rand = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / 16_777_216.0
        };
        for i in 0..4000 {
            // Wide horizontally (-10..10), thin vertically (-1..1).
            let (u, v, h) = (rand() * 20.0 - 10.0, rand() * 20.0 - 10.0, rand() * 2.0 - 1.0);
            let far = i % 3 == 0;
            let h = if far { sign * h.abs() * if i % 2 == 0 { 1.0 } else { -1.0 } } else { h * 0.2 };
            let bright = far && h * sign > 0.0;
            let mut p = [u, v, u];
            p[axis] = h;
            let others: Vec<usize> = (0..3).filter(|&k| k != axis).collect();
            p[others[0]] = u;
            p[others[1]] = v;
            push(p, bright);
        }
        c
    }

    #[test]
    fn up_axis_is_detected_from_thinness_and_sky_brightness() {
        for axis in 0..3 {
            for up in [true, false] {
                assert_eq!(detect_up(&outdoor(axis, up)), (axis, up), "axis {axis}, positive {up}");
            }
        }
    }

    #[test]
    fn a_cube_of_splats_keeps_the_y_down_convention() {
        let mut c = SplatCloud::default();
        for i in 0..1000 {
            let f = i as f32;
            c.push([(f * 0.37).sin(), (f * 0.71).sin(), (f * 0.13).sin()], [0.01; 3], [1.0, 0.0, 0.0, 0.0], 0.9, [0.0; 3], &[]);
        }
        assert_eq!(detect_up(&c), (1, false));
    }

    #[test]
    fn up_to_y_maps_each_direction_to_positive_y() {
        for axis in 0..3 {
            for positive in [true, false] {
                let mut d = [0.0f32; 3];
                d[axis] = if positive { 1.0 } else { -1.0 };
                let r = crate::geometry::transform_point(&up_to_y(axis, positive), d);
                assert!((r[0]).abs() < 1e-6 && (r[1] - 1.0).abs() < 1e-6 && (r[2]).abs() < 1e-6, "axis {axis} {positive}: {r:?}");
            }
        }
    }

    #[test]
    fn auto_orientation_puts_the_sky_up() {
        let s = ImportSettings { up_axis: UpAxis::Auto, ..Default::default() };
        let c = orient(outdoor(2, true), &s);
        let (bright_y, dark_y): (Vec<f32>, Vec<f32>) = (
            (0..c.len()).filter(|&i| c.display_color(i)[0] > 0.5).map(|i| c.positions[i][1]).collect(),
            (0..c.len()).filter(|&i| c.display_color(i)[0] < 0.5).map(|i| c.positions[i][1]).collect(),
        );
        let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
        assert!(mean(&bright_y) > mean(&dark_y));
    }
}
