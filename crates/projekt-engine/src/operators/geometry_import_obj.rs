//! `geometry.import_obj`: a Wavefront OBJ file as written by Meshroom (`texturedMesh.obj`, its
//! `.mtl` and texture images).
//!
//! - `v` (with the optional `r g b` extension, read as sRGB), `vt`, `vn`, `f` with every index
//!   form and negative indices; polygons are triangulated as fans. A file without any face gives
//!   a point cloud.
//! - `mtllib` / `usemtl`: `map_Kd` textures, otherwise the `Kd` color. A mesh carries a single
//!   texture: all the textures used are packed into one atlas (at most [`MAX_ATLAS`] pixels per
//!   side, images downscaled if needed) and the untextured materials get a small solid tile.
//!   Without any texture, `Kd` becomes the instance color (or vertex colors if it varies).
//! - UDIM-like coordinates (a face lying in another unit tile) are brought back to the first one.
//!   Coordinates repeating a texture are clamped (the engine sampler does not repeat).
//! - Without `vn`, normals are smoothed over the faces sharing a position, so that texture seams
//!   do not create hard edges.
//!
//! The OBJ, its material libraries and textures are watched (date and size): a modification
//! reloads the model live. A missing library or texture falls back to the material color.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::SystemTime;

use super::geometry_common::{GeometryNode, Producer};
use crate::files::resolve_path;
use crate::geometry::{Geometry, Instance, MAX_VERTICES, Mesh, Rgba8Image, Vertex};
use crate::splats::srgb_to_linear;
use crate::{Context, Params, operator};

/// Largest side of the texture atlas, in pixels.
const MAX_ATLAS: u32 = 8192;
/// Side of the tile of a material without texture.
const SOLID_SIDE: u32 = 4;
/// Textures decoded at the same time.
const DECODERS: usize = 4;
/// "No index" marker of a corner without `vt` or `vn`.
const NONE: u32 = u32::MAX;

type Stamp = Option<(SystemTime, u64)>;

/// Checked on disk at most once per [`crate::files::STAMP_INTERVAL`].
fn stamp(path: &Path) -> Stamp {
    crate::files::stamp(path)
}

/// Files a load depends on, with their state just before they were read.
#[derive(Default)]
struct Dependencies(Vec<(PathBuf, Stamp)>);

impl Dependencies {
    fn watch(&mut self, path: &Path) {
        if !self.0.iter().any(|(p, _)| p == path) {
            self.0.push((path.to_path_buf(), stamp(path)));
        }
    }

    fn current(&self) -> Vec<Stamp> {
        self.0.iter().map(|(p, _)| stamp(p)).collect()
    }

    fn unchanged(&self) -> bool {
        self.0.iter().all(|(p, s)| stamp(p) == *s)
    }
}

/// Placement of a tile in the atlas, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Rect {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

/// A model as read from the files, before the placement parameters.
struct Model {
    /// Positions and normals in file space; `uv` in the OBJ convention, local to the tile.
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    colors: Option<Vec<[f32; 4]>>,
    /// Tile of each vertex (index into `tiles`); empty without atlas.
    vertex_tiles: Vec<u32>,
    tiles: Vec<Rect>,
    texture: Option<Rc<Rgba8Image>>,
    color: [f32; 4],
}

/// Placement parameters.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Options {
    center: bool,
    /// Largest dimension of the model, `None` to keep the file scale.
    size: Option<f32>,
    z_up: bool,
    flip_v: bool,
}

/// Last load (successful or not) and the mesh built from it.
struct Entry {
    path: PathBuf,
    dependencies: Dependencies,
    model: Result<Model, String>,
    built: Option<(Options, Rc<Mesh>)>,
}

#[derive(Default)]
struct ImportObj {
    entry: Option<Entry>,
    /// Bumped once for each new state of the watched files that differs from the loaded one.
    epoch: Cell<u64>,
    noticed: RefCell<Option<Vec<Stamp>>>,
}

impl Producer for ImportObj {
    fn produce(&mut self, ctx: &Context<'_>) -> Result<Geometry, String> {
        let text = ctx.params.text("file");
        if text.trim().is_empty() {
            return Err(projekt_i18n::t!("engine.obj.no_file"));
        }
        let path = resolve_path(&text, ctx.project_folder);
        if !self.entry.as_ref().is_some_and(|e| e.path == path && e.dependencies.unchanged()) {
            self.entry = None;
            self.noticed.replace(None);
            let mut dependencies = Dependencies::default();
            let model = load(&path, &mut dependencies);
            self.entry = Some(Entry { path, dependencies, model, built: None });
        }
        let options = Options {
            center: ctx.params.bool("center"),
            size: ctx.params.bool("normalize").then(|| ctx.params.float("size")),
            z_up: ctx.params.int("up_axis") == 1,
            flip_v: ctx.params.bool("flip_v"),
        };
        let entry = self.entry.as_mut().expect("file loaded");
        let model = entry.model.as_ref().map_err(Clone::clone)?;
        let mesh = match &entry.built {
            Some((o, mesh)) if *o == options => Rc::clone(mesh),
            _ => {
                let mesh = Rc::new(build(model, options));
                entry.built = Some((options, Rc::clone(&mesh)));
                mesh
            }
        };
        Ok(Geometry::with_instances(mesh, vec![Instance { color: model.color, ..Instance::identity() }]))
    }

    /// The state of the model, its libraries and its textures: a change evaluates the node.
    fn external_signature(&self, _params: &Params<'_>, _project_folder: Option<&Path>) -> u64 {
        let mut h = DefaultHasher::new();
        if let Some(entry) = &self.entry {
            entry.dependencies.current().hash(&mut h);
        }
        h.finish()
    }

    /// A model, library or texture modified on disk is read again.
    fn key(&self, _ctx: &Context<'_>) -> u64 {
        if let Some(entry) = &self.entry {
            let now = entry.dependencies.current();
            let mut noticed = self.noticed.borrow_mut();
            if entry.dependencies.0.iter().map(|d| &d.1).eq(now.iter()) {
                *noticed = None;
            } else if noticed.as_ref() != Some(&now) {
                *noticed = Some(now);
                self.epoch.set(self.epoch.get() + 1);
            }
        }
        let mut h = DefaultHasher::new();
        self.epoch.get().hash(&mut h);
        h.finish()
    }
}

operator!("geometry.import_obj", GeometryNode<ImportObj>);

/// Applies the axis, centering, size and texture coordinate parameters.
fn build(model: &Model, options: Options) -> Mesh {
    let axis = |p: [f32; 3]| if options.z_up { [p[0], p[2], -p[1]] } else { p };
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for v in &model.vertices {
        let p = axis(v.position);
        for k in 0..3 {
            min[k] = min[k].min(p[k]);
            max[k] = max[k].max(p[k]);
        }
    }
    let middle: [f32; 3] = std::array::from_fn(|k| (min[k] + max[k]) * 0.5);
    let extent = (0..3).map(|k| max[k] - min[k]).fold(0.0f32, f32::max);
    let factor = match options.size {
        Some(size) if extent > 0.0 && extent.is_finite() => size / extent,
        _ => 1.0,
    };
    // Without centering, the model is scaled around the origin of the file.
    let offset = if options.center { middle } else { [0.0; 3] };
    let atlas = model.texture.as_ref().map(|t| t.dimensions());
    let several = model.tiles.len() > 1;
    let vertices = model
        .vertices
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let p = axis(v.position);
            let mut uv = [v.uv[0], if options.flip_v { 1.0 - v.uv[1] } else { v.uv[1] }];
            if several && let Some((width, height)) = atlas {
                let r = model.tiles[model.vertex_tiles[i] as usize];
                // Half a texel inside the tile: linear filtering never reads a neighbor.
                let inside = |t: f32, side: u32| (t * side as f32).clamp(0.5, (side as f32 - 0.5).max(0.5));
                uv = [
                    (r.x as f32 + inside(uv[0], r.width)) / width as f32,
                    (r.y as f32 + inside(uv[1], r.height)) / height as f32,
                ];
            }
            Vertex { position: std::array::from_fn(|k| (p[k] - offset[k]) * factor), normal: axis(v.normal), uv }
        })
        .collect();
    Mesh::new(vertices, model.indices.clone()).with_texture(model.texture.clone()).with_colors(model.colors.clone())
}

// ---------------------------------------------------------------------------------------------
// OBJ

/// A distinct vertex of the faces: position, texture coordinate, normal, material and unit tile.
#[derive(Clone, Copy, PartialEq)]
struct Corner {
    position: u32,
    uv: u32,
    normal: u32,
    material: u32,
    shift: [i32; 2],
}

/// Content of an OBJ file.
#[derive(Default)]
struct Obj {
    positions: Vec<[f32; 3]>,
    /// sRGB colors of the positions; empty if no `v` line has one.
    colors: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    normals: Vec<[f32; 3]>,
    corners: Vec<Corner>,
    indices: Vec<u32>,
    libraries: Vec<String>,
    /// Material names; index 0 is the faces without `usemtl`.
    materials: Vec<String>,
}

fn floats<'a, const N: usize>(words: &mut impl Iterator<Item = &'a str>) -> Option<[f32; N]> {
    let mut out = [0.0; N];
    for v in &mut out {
        *v = words.next()?.parse().ok()?;
    }
    Some(out)
}

/// OBJ index (1-based, or negative from the end) to a 0-based index among `count` items.
fn resolve_index(text: &str, count: usize) -> Option<u32> {
    let i: i64 = text.parse().ok()?;
    let k = if i < 0 { count as i64 + i } else { i - 1 };
    (k >= 0 && (k as u64) < count as u64).then_some(k as u32)
}

fn parse_obj(text: &str) -> Result<Obj, String> {
    let mut obj = Obj { materials: vec![String::new()], ..Obj::default() };
    let mut material = 0u32;
    // Corners sharing a position are chained: no hashing needed to merge identical ones.
    let mut first: Vec<u32> = Vec::new();
    let mut next: Vec<u32> = Vec::new();
    let mut face: Vec<[u32; 3]> = Vec::new();
    let mut ids: Vec<u32> = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let line = line.trim_start_matches('\u{feff}').trim();
        let Some((keyword, rest)) = line.split_once([' ', '\t']) else { continue };
        let rest = rest.trim();
        let mut words = rest.split_ascii_whitespace();
        let bad_vertex = || projekt_i18n::t!("engine.obj.bad_vertex", line = number + 1);
        match keyword {
            "v" => {
                if obj.positions.len() >= MAX_VERTICES {
                    return Err(projekt_i18n::t!("engine.obj.too_many_vertices", max = MAX_VERTICES));
                }
                obj.positions.push(floats::<3>(&mut words).ok_or_else(bad_vertex)?);
                first.push(NONE);
                // `x y z r g b [a]`; a single extra value is the homogeneous weight.
                if let Some(color) = floats::<3>(&mut words) {
                    obj.colors.resize(obj.positions.len() - 1, [1.0; 3]);
                    obj.colors.push(color);
                } else if !obj.colors.is_empty() {
                    obj.colors.push([1.0; 3]);
                }
            }
            "vt" => {
                let u: f32 = words.next().and_then(|w| w.parse().ok()).ok_or_else(bad_vertex)?;
                let v: f32 = match words.next() {
                    Some(w) => w.parse().map_err(|_| bad_vertex())?,
                    None => 0.0,
                };
                obj.uvs.push([u, v]);
            }
            "vn" => obj.normals.push(floats::<3>(&mut words).ok_or_else(bad_vertex)?),
            "f" => {
                face.clear();
                let bad_index = || projekt_i18n::t!("engine.obj.bad_index", line = number + 1);
                for word in words.take_while(|w| !w.starts_with('#')) {
                    let mut parts = word.split('/');
                    let position = resolve_index(parts.next().unwrap_or(""), obj.positions.len()).ok_or_else(bad_index)?;
                    let mut optional = |count: usize| match parts.next() {
                        None | Some("") => Ok(NONE),
                        Some(p) => resolve_index(p, count).ok_or_else(bad_index),
                    };
                    let uv = optional(obj.uvs.len())?;
                    let normal = optional(obj.normals.len())?;
                    face.push([position, uv, normal]);
                }
                if face.len() < 3 {
                    return Err(projekt_i18n::t!("engine.obj.bad_face", line = number + 1));
                }
                let shift = unit_tile(&face, &obj.uvs);
                ids.clear();
                for &[position, uv, normal] in &face {
                    let corner = Corner { position, uv, normal, material, shift: if uv == NONE { [0; 2] } else { shift } };
                    let mut id = first[position as usize];
                    while id != NONE && obj.corners[id as usize] != corner {
                        id = next[id as usize];
                    }
                    if id == NONE {
                        if obj.corners.len() >= MAX_VERTICES {
                            return Err(projekt_i18n::t!("engine.obj.too_many_vertices", max = MAX_VERTICES));
                        }
                        id = obj.corners.len() as u32;
                        obj.corners.push(corner);
                        next.push(first[position as usize]);
                        first[position as usize] = id;
                    }
                    ids.push(id);
                }
                for k in 1..ids.len() - 1 {
                    obj.indices.extend([ids[0], ids[k], ids[k + 1]]);
                }
            }
            "mtllib" => obj.libraries.push(rest.to_string()),
            "usemtl" => {
                material = match obj.materials.iter().skip(1).position(|m| m == rest) {
                    Some(k) => k as u32 + 1,
                    None => {
                        obj.materials.push(rest.to_string());
                        obj.materials.len() as u32 - 1
                    }
                };
            }
            _ => {}
        }
    }
    if obj.positions.is_empty() {
        return Err(projekt_i18n::t!("engine.obj.no_vertex"));
    }
    Ok(obj)
}

/// Integer offset of the unit square holding a face (UDIM tiles). Zero for a face wider than a
/// tile: its coordinates repeat the texture on purpose.
fn unit_tile(face: &[[u32; 3]], uvs: &[[f32; 2]]) -> [i32; 2] {
    std::array::from_fn(|axis| {
        let (mut min, mut max, mut sum, mut count) = (f32::INFINITY, f32::NEG_INFINITY, 0.0f32, 0u32);
        for c in face.iter().filter(|c| c[1] != NONE) {
            let t = uvs[c[1] as usize][axis];
            (min, max, sum, count) = (min.min(t), max.max(t), sum + t, count + 1);
        }
        if count == 0 || max - min > 1.001 { 0 } else { (sum / count as f32).floor() as i32 }
    })
}

// ---------------------------------------------------------------------------------------------
// Materials

#[derive(Debug, Clone, PartialEq)]
struct MaterialDef {
    color: [f32; 3],
    texture: Option<PathBuf>,
}

impl Default for MaterialDef {
    fn default() -> Self {
        Self { color: [1.0; 3], texture: None }
    }
}

/// File name of a `map_Kd` line, after its options. It may contain spaces.
fn map_file(rest: &str) -> Option<&str> {
    let mut rest = rest.trim();
    while rest.starts_with('-') {
        let (option, mut tail) = rest.split_once(char::is_whitespace)?;
        tail = tail.trim_start();
        let (required, optional) = match option {
            "-o" | "-s" | "-t" => (1, 2),
            "-mm" => (2, 0),
            _ => (1, 0),
        };
        for k in 0..required + optional {
            let Some((word, after)) = tail.split_once(char::is_whitespace) else { break };
            if k >= required && word.parse::<f32>().is_err() {
                break;
            }
            tail = after.trim_start();
        }
        rest = tail;
    }
    (!rest.is_empty()).then_some(rest)
}

/// A file named inside another one: relative to `folder`; a missing absolute path (written on
/// another computer) is looked up by its name in `folder`.
fn referenced(folder: &Path, name: &str) -> PathBuf {
    let normalized = name.replace('\\', "/");
    let path = folder.join(&normalized);
    if !path.is_file()
        && Path::new(&normalized).is_absolute()
        && let Some(file) = Path::new(&normalized).file_name()
    {
        return folder.join(file);
    }
    path
}

fn parse_mtl(text: &str, folder: &Path, materials: &mut HashMap<String, MaterialDef>) {
    let mut current: Option<String> = None;
    for line in text.lines() {
        let line = line.trim_start_matches('\u{feff}').trim();
        let Some((keyword, rest)) = line.split_once([' ', '\t']) else { continue };
        let rest = rest.trim();
        if keyword == "newmtl" {
            materials.insert(rest.to_string(), MaterialDef::default());
            current = Some(rest.to_string());
            continue;
        }
        let Some(m) = current.as_ref().and_then(|name| materials.get_mut(name)) else { continue };
        if keyword == "Kd" {
            if let Some(color) = floats::<3>(&mut rest.split_ascii_whitespace()) {
                m.color = color.map(|c| c.clamp(0.0, 1.0));
            }
        } else if keyword.eq_ignore_ascii_case("map_Kd") {
            m.texture = map_file(rest).map(|name| referenced(folder, name));
        }
    }
}

/// Materials of all the libraries of the OBJ. A missing library is only watched.
fn load_materials(obj: &Obj, folder: &Path, dependencies: &mut Dependencies) -> HashMap<String, MaterialDef> {
    let mut materials = HashMap::new();
    for line in &obj.libraries {
        // One file name with spaces, or several file names.
        let names: Vec<&str> =
            if referenced(folder, line).is_file() { vec![line] } else { line.split_ascii_whitespace().collect() };
        for name in names {
            let path = referenced(folder, name);
            dependencies.watch(&path);
            if let Ok(bytes) = std::fs::read(&path) {
                let library_folder = path.parent().unwrap_or(folder);
                parse_mtl(&String::from_utf8_lossy(&bytes), library_folder, &mut materials);
            }
        }
    }
    materials
}

// ---------------------------------------------------------------------------------------------
// Atlas

/// A tile of the atlas: an image, or a solid color.
struct Tile {
    image: Option<(PathBuf, (u32, u32))>,
    color: [u8; 4],
}

fn reader(path: &Path) -> Option<image::ImageReader<std::io::BufReader<std::fs::File>>> {
    let mut r = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(2 << 30);
    r.limits(limits);
    Some(r)
}

/// Shelf packing of the sizes into a square of side [`MAX_ATLAS`], tallest first.
fn shelves(sizes: &[(u32, u32)]) -> Option<(Vec<Rect>, (u32, u32))> {
    let mut order: Vec<usize> = (0..sizes.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(sizes[i].1));
    let mut rects = vec![Rect::default(); sizes.len()];
    let (mut x, mut y, mut shelf, mut used) = (0u32, 0u32, 0u32, 0u32);
    for i in order {
        let (width, height) = sizes[i];
        if width > MAX_ATLAS {
            return None;
        }
        if x + width > MAX_ATLAS {
            (x, y, shelf) = (0, y + shelf, 0);
        }
        if y + height > MAX_ATLAS {
            return None;
        }
        rects[i] = Rect { x, y, width, height };
        x += width;
        shelf = shelf.max(height);
        used = used.max(x);
    }
    Some((rects, (used.max(1), (y + shelf).max(1))))
}

/// Places the tiles, downscaling the images by a common factor as little as needed.
fn layout(tiles: &[Tile]) -> Option<(Vec<Rect>, (u32, u32))> {
    let at = |factor: f64| {
        let sizes: Vec<(u32, u32)> = tiles
            .iter()
            .map(|t| match &t.image {
                Some((_, (w, h))) => {
                    let side = |s: u32| ((s as f64 * factor) as u32).clamp(1, MAX_ATLAS);
                    // An image larger than the atlas keeps its aspect ratio.
                    let fit = (MAX_ATLAS as f64 / (*w.max(h) as f64 * factor)).min(1.0);
                    (side((*w as f64 * fit).round() as u32), side((*h as f64 * fit).round() as u32))
                }
                None => (SOLID_SIDE, SOLID_SIDE),
            })
            .collect();
        shelves(&sizes)
    };
    if let Some(found) = at(1.0) {
        return Some(found);
    }
    let (mut low, mut high, mut best) = (0.0f64, 1.0f64, None);
    for _ in 0..24 {
        let middle = (low + high) * 0.5;
        match at(middle) {
            Some(found) => (low, best) = (middle, Some(found)),
            None => high = middle,
        }
    }
    best.or_else(|| at(0.0))
}

/// The image of a tile at the size of its rectangle; `None` if it cannot be decoded.
fn decode(path: &Path, r: Rect) -> Option<Rgba8Image> {
    let image = reader(path)?.decode().ok()?.into_rgba8();
    Some(if image.dimensions() == (r.width, r.height) { image } else { image::imageops::thumbnail(&image, r.width, r.height) })
}

fn bake_atlas(tiles: &[Tile], rects: &[Rect], (width, height): (u32, u32)) -> Rgba8Image {
    // A single image filling the atlas is used as it is.
    if let ([Tile { image: Some((path, _)), .. }], [r]) = (tiles, rects)
        && let Some(image) = decode(path, *r)
    {
        return image;
    }
    let mut atlas = Rgba8Image::new(width, height);
    for (chunk, places) in tiles.chunks(DECODERS).zip(rects.chunks(DECODERS)) {
        let images: Vec<Option<Rgba8Image>> = std::thread::scope(|scope| {
            let tasks: Vec<_> = chunk
                .iter()
                .zip(places)
                .map(|(t, r)| scope.spawn(move || t.image.as_ref().and_then(|(path, _)| decode(path, *r))))
                .collect();
            tasks.into_iter().map(|t| t.join().ok().flatten()).collect()
        });
        for ((tile, r), image) in chunk.iter().zip(places).zip(images) {
            let row = r.width as usize * 4;
            for y in 0..r.height {
                let start = ((r.y + y) as usize * width as usize + r.x as usize) * 4;
                let target = &mut atlas.as_mut()[start..start + row];
                match &image {
                    Some(i) => target.copy_from_slice(&i.as_raw()[y as usize * row..][..row]),
                    None => target.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p.copy_from_slice(&tile.color)),
                }
            }
        }
    }
    atlas
}

// ---------------------------------------------------------------------------------------------
// Model

fn load(path: &Path, dependencies: &mut Dependencies) -> Result<Model, String> {
    dependencies.watch(path);
    let bytes = std::fs::read(path).map_err(|e| projekt_i18n::t!("engine.obj.read_failed", path = path.display(), e = e))?;
    let obj = parse_obj(&String::from_utf8_lossy(&bytes))?;
    drop(bytes);
    if obj.indices.is_empty() {
        return Ok(point_cloud(obj));
    }
    let folder = path.parent().unwrap_or(Path::new(""));
    let library = load_materials(&obj, folder, dependencies);
    let materials: Vec<MaterialDef> = obj.materials.iter().map(|n| library.get(n).cloned().unwrap_or_default()).collect();

    // Size of each texture used by faces with coordinates; unreadable ones are left out.
    let mut sizes: HashMap<PathBuf, Option<(u32, u32)>> = HashMap::new();
    for c in obj.corners.iter().filter(|c| c.uv != NONE) {
        if let Some(texture) = &materials[c.material as usize].texture
            && !sizes.contains_key(texture)
        {
            dependencies.watch(texture);
            let size = reader(texture).and_then(|r| r.into_dimensions().ok()).filter(|(w, h)| *w > 0 && *h > 0);
            sizes.insert(texture.clone(), size);
        }
    }
    let textured = sizes.values().any(Option::is_some);

    // One tile per texture or solid color; `slots` gives the tile of (material, with `vt`).
    let mut tiles: Vec<Tile> = Vec::new();
    let mut slots: HashMap<(u32, bool), u32> = HashMap::new();
    let mut vertex_tiles: Vec<u32> = Vec::new();
    if textured {
        vertex_tiles.reserve(obj.corners.len());
        for c in &obj.corners {
            let slot = *slots.entry((c.material, c.uv != NONE)).or_insert_with(|| {
                let m = &materials[c.material as usize];
                let rgb = m.color.map(|v| (v * 255.0).round() as u8);
                let color = [rgb[0], rgb[1], rgb[2], 255];
                let image = m
                    .texture
                    .as_ref()
                    .filter(|_| c.uv != NONE)
                    .and_then(|t| sizes.get(t).copied().flatten().map(|s| (t.clone(), s)));
                let same = tiles.iter().position(|t| match (&t.image, &image) {
                    (Some((a, _)), Some((b, _))) => a == b,
                    (None, None) => t.color == color,
                    _ => false,
                });
                same.unwrap_or_else(|| {
                    tiles.push(Tile { image, color });
                    tiles.len() - 1
                }) as u32
            });
            vertex_tiles.push(slot);
        }
    }
    let (rects, texture) = match textured.then(|| layout(&tiles)).flatten() {
        Some((rects, size)) => {
            let atlas = bake_atlas(&tiles, &rects, size);
            (rects, Some(Rc::new(atlas)))
        }
        None => (Vec::new(), None),
    };

    // Without texture, a uniform `Kd` is the instance color; otherwise it goes to the vertices.
    let kd = |c: &Corner| materials[c.material as usize].color;
    let uniform = obj.corners.first().map(kd).filter(|first| obj.corners.iter().all(|c| kd(c) == *first));
    let per_vertex_kd = texture.is_none() && uniform.is_none();
    let color = match uniform {
        Some([r, g, b]) if texture.is_none() => [r, g, b, 1.0],
        _ => [1.0; 4],
    };
    let colors = (per_vertex_kd || !obj.colors.is_empty()).then(|| {
        obj.corners
            .iter()
            .map(|c| {
                let own = obj.colors.get(c.position as usize).map_or([1.0; 3], |v| v.map(srgb_to_linear));
                let material = if per_vertex_kd { kd(c) } else { [1.0; 3] };
                [own[0] * material[0], own[1] * material[1], own[2] * material[2], 1.0]
            })
            .collect()
    });

    let smooth = smooth_normals(&obj);
    let vertices = obj
        .corners
        .iter()
        .map(|c| {
            let normal = match obj.normals.get(c.normal as usize) {
                Some(n) => *n,
                None => smooth[c.position as usize],
            };
            let uv = match obj.uvs.get(c.uv as usize) {
                Some(t) => std::array::from_fn(|k| t[k] - c.shift[k] as f32),
                None => [0.0, 0.0],
            };
            Vertex { position: obj.positions[c.position as usize], normal: normalize(normal), uv }
        })
        .collect();
    Ok(Model { vertices, indices: obj.indices, colors, vertex_tiles, tiles: rects, texture, color })
}

/// A file without faces: unlit points (zero normal unless there is one normal per point).
fn point_cloud(obj: Obj) -> Model {
    let normals = (obj.normals.len() == obj.positions.len()).then_some(&obj.normals);
    let vertices = obj
        .positions
        .iter()
        .enumerate()
        .map(|(i, p)| Vertex { position: *p, normal: normals.map_or([0.0; 3], |n| normalize(n[i])), uv: [0.0; 2] })
        .collect();
    let colors = (!obj.colors.is_empty())
        .then(|| obj.colors.iter().map(|c| [srgb_to_linear(c[0]), srgb_to_linear(c[1]), srgb_to_linear(c[2]), 1.0]).collect());
    Model { vertices, indices: Vec::new(), colors, vertex_tiles: Vec::new(), tiles: Vec::new(), texture: None, color: [1.0; 4] }
}

/// Area weighted normal of each position, only computed if a corner has none.
fn smooth_normals(obj: &Obj) -> Vec<[f32; 3]> {
    if obj.corners.iter().all(|c| c.normal != NONE) {
        return Vec::new();
    }
    let mut sum = vec![[0.0f32; 3]; obj.positions.len()];
    for t in obj.indices.as_chunks::<3>().0 {
        let p: [usize; 3] = std::array::from_fn(|k| obj.corners[t[k] as usize].position as usize);
        let (a, b, c) = (obj.positions[p[0]], obj.positions[p[1]], obj.positions[p[2]]);
        let u: [f32; 3] = std::array::from_fn(|k| b[k] - a[k]);
        let v: [f32; 3] = std::array::from_fn(|k| c[k] - a[k]);
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        for i in p {
            for k in 0..3 {
                sum[i][k] += n[k];
            }
        }
    }
    sum
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    // Photogrammetry triangles may be tiny: only a null or invalid sum has no direction.
    if n > 0.0 && n.is_finite() { [v[0] / n, v[1] / n, v[2] / n] } else { [0.0, 1.0, 0.0] }
}

#[cfg(test)]
mod tests {
    use super::super::geometry_common::tests::*;
    use super::*;
    use crate::tests::*;
    use projekt_graph::ParamValue;

    /// Temporary directory specific to a test.
    fn test_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("projekt-obj-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn png(path: &Path, width: u32, height: u32, color: [u8; 4]) {
        Rgba8Image::from_pixel(width, height, image::Rgba(color)).save(path).unwrap();
    }

    fn read(path: &Path) -> Model {
        load(path, &mut Dependencies::default()).expect("import")
    }

    const RAW: Options = Options { center: false, size: None, z_up: false, flip_v: true };

    /// Two triangles in two UDIM tiles with their own textures, and one with a color only.
    fn meshroom_like(d: &Path) -> PathBuf {
        png(&d.join("texture_1001.png"), 8, 8, [255, 0, 0, 255]);
        png(&d.join("texture 1002.png"), 4, 4, [0, 255, 0, 255]);
        std::fs::write(
            d.join("texturedMesh.mtl"),
            "newmtl TextureAtlas_1001\nKd 0.6 0.6 0.6\nmap_Kd texture_1001.png\n\n\
             newmtl TextureAtlas_1002\r\nKd 0.6 0.6 0.6\r\nmap_Kd -s 1 1 1 texture 1002.png\r\n\
             newmtl plain\nKd 0 0 1\n",
        )
        .unwrap();
        let f = d.join("texturedMesh.obj");
        std::fs::write(
            &f,
            "mtllib texturedMesh.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 0 1\nvt 1 0\nvt 2 0\nvt 1 1\n\
             usemtl TextureAtlas_1001\nf 1/1 2/2 3/3\nusemtl TextureAtlas_1002\nf 1/4 2/5 3/6\nusemtl plain\nf 1 2 3\n",
        )
        .unwrap();
        f
    }

    /// Texture color under the center of triangle `t`.
    fn color_of(mesh: &Mesh, t: usize) -> [u8; 4] {
        let texture = mesh.texture.as_ref().expect("atlas");
        let uv: [f32; 2] =
            std::array::from_fn(|k| (0..3).map(|i| mesh.vertices[mesh.indices[t * 3 + i] as usize].uv[k]).sum::<f32>() / 3.0);
        let (w, h) = texture.dimensions();
        texture.get_pixel((uv[0] * w as f32) as u32, (uv[1] * h as f32) as u32).0
    }

    #[test]
    fn several_materials_are_baked_into_one_atlas() {
        let d = test_dir("atlas");
        let model = read(&meshroom_like(&d));
        assert_eq!(model.tiles.len(), 3);
        assert_eq!(model.color, [1.0; 4]);
        let mesh = build(&model, RAW);
        assert_eq!((mesh.vertices.len(), mesh.triangle_count()), (9, 3));
        assert_eq!(mesh.texture.as_ref().unwrap().dimensions(), (16, 8));
        assert_eq!(color_of(&mesh, 0), [255, 0, 0, 255]);
        assert_eq!(color_of(&mesh, 1), [0, 255, 0, 255]);
        assert_eq!(color_of(&mesh, 2), [0, 0, 255, 255]);
        assert!(mesh.vertices.iter().all(|v| v.uv.iter().all(|t| (0.0..=1.0).contains(t))));
        assert!(mesh.vertices.iter().all(|v| v.normal == [0.0, 0.0, 1.0]));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn negative_indices_polygons_and_vertex_colors() {
        let d = test_dir("negative");
        let f = d.join("quad.obj");
        std::fs::write(
            &f,
            "# quad\nv 0 0 0 1 0 0\nv 1 0 0 0 1 0\nv 1 1 0 0 0 1\nv 0 1 0 1 1 1\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\n\
             vn 0 0 2\nf -4/-4/-1 -3/-3/-1 -2/-2/-1 -1/-1/-1\nf 1//1 2//1 3//1\nf 1 2 3\n",
        )
        .unwrap();
        let model = read(&f);
        let mesh = build(&model, RAW);
        assert_eq!(mesh.triangle_count(), 4);
        assert_eq!(&mesh.indices[..6], &[0, 1, 2, 0, 2, 3]);
        assert_eq!(mesh.vertices[2].position, [1.0, 1.0, 0.0]);
        // V is flipped: the origin of the engine is at the top left.
        assert_eq!(mesh.vertices[0].uv, [0.0, 1.0]);
        assert_eq!(mesh.vertices[2].uv, [1.0, 0.0]);
        assert!(mesh.vertices.iter().all(|v| v.normal == [0.0, 0.0, 1.0]));
        assert_eq!(mesh.vertex_colors().unwrap()[1], [0.0, 1.0, 0.0, 1.0]);
        assert!(mesh.texture.is_none());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_missing_texture_or_library_falls_back_to_the_color() {
        let d = test_dir("missing");
        std::fs::write(d.join("m.mtl"), "newmtl a\nKd 0.5 0.25 1\nmap_Kd absent.png\n").unwrap();
        let f = d.join("t.obj");
        std::fs::write(&f, "mtllib m.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0 0\nusemtl a\nf 1/1 2/1 3/1\n").unwrap();
        let mut dependencies = Dependencies::default();
        let model = load(&f, &mut dependencies).expect("import");
        assert!(model.texture.is_none() && model.colors.is_none());
        assert_eq!(model.color, [0.5, 0.25, 1.0, 1.0]);
        // The absent texture is watched: it is loaded as soon as it appears.
        assert!(dependencies.unchanged());
        png(&d.join("absent.png"), 2, 2, [9, 9, 9, 255]);
        crate::files::expire_stamp(&d.join("absent.png"));
        assert!(!dependencies.unchanged());
        assert!(read(&f).texture.is_some());
        std::fs::remove_file(d.join("m.mtl")).unwrap();
        assert_eq!(read(&f).color, [1.0; 4]);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn placement_parameters_and_point_clouds() {
        let d = test_dir("placement");
        let f = d.join("p.obj");
        std::fs::write(&f, "v 10 0 0\nv 14 2 8\n").unwrap();
        let model = read(&f);
        let mesh = build(&model, Options { center: true, size: Some(2.0), z_up: true, flip_v: true });
        assert!(mesh.is_point_cloud());
        assert_eq!(mesh.bounds(), Some(([-0.5, -1.0, -0.25], [0.5, 1.0, 0.25])));
        assert_eq!(mesh.vertices[0].normal, [0.0; 3]);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn invalid_files_give_an_error() {
        assert!(parse_obj("").is_err());
        assert!(parse_obj("v 0 0\n").is_err());
        assert!(parse_obj("v 0 0 0\nf 1 2 3\n").is_err());
        assert!(parse_obj("v 0 0 0\nf 0 1 1\n").is_err());
        assert!(parse_obj("v 0 0 0\nf -2 1 1\n").is_err());
        assert!(parse_obj("v 0 0 0\nf 1 1\n").is_err());
        assert!(projekt_i18n::missing().is_empty());
    }

    #[test]
    fn oversized_textures_are_downscaled_to_fit_the_atlas() {
        let tile = |name: &str| Tile { image: Some((PathBuf::from(name), (8192, 8192))), color: [0; 4] };
        let (rects, size) = layout(&[tile("a"), tile("b"), tile("c"), tile("d")]).unwrap();
        assert!(size.0 <= MAX_ATLAS && size.1 <= MAX_ATLAS);
        assert!(rects.iter().all(|r| r.width >= 4000 && r.width == r.height));
        let (rects, _) = layout(&[Tile { image: Some((PathBuf::from("e"), (16384, 8192))), color: [0; 4] }]).unwrap();
        assert_eq!((rects[0].width, rects[0].height), (8192, 4096));
    }

    #[test]
    fn the_node_imports_the_file_and_reloads_its_textures() {
        let Some(mut e) = engine() else { return };
        let d = test_dir("node");
        let f = meshroom_like(&d);
        let mut g = new_history();
        let n = add_node(&mut g, "geometry.import_obj");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.error(n).is_some_and(|m| m.contains("aucun fichier")));
        param(&mut g, n, "file", ParamValue::Text(f.display().to_string()));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.error(n), None);
        let before = e.geometry(n).expect("geometry").mesh.clone();
        assert_eq!(before.triangle_count(), 3);
        assert!(preview_drawn(&e, n), "preview of the textured model");
        e.evaluate(g.graph(), 0.1, &[n]).unwrap();
        assert!(Rc::ptr_eq(&before, &e.geometry(n).unwrap().mesh));

        png(&d.join("texture_1001.png"), 16, 16, [255, 255, 0, 255]);
        // Files are checked at most twice per second: the change is made visible at once.
        crate::files::expire_stamp(&d.join("texture_1001.png"));
        e.evaluate(g.graph(), 0.2, &[n]).unwrap();
        let after = e.geometry(n).unwrap().mesh.clone();
        assert_eq!(after.texture.as_ref().unwrap().dimensions(), (24, 16));
        std::fs::write(d.join("texturedMesh.mtl"), "newmtl plain\nKd 0 0 1\n").unwrap();
        crate::files::expire_stamp(&d.join("texturedMesh.mtl"));
        e.evaluate(g.graph(), 0.3, &[n]).unwrap();
        assert!(e.geometry(n).unwrap().mesh.texture.is_none());
        let _ = std::fs::remove_dir_all(d);
    }

    /// Timing of a large model: `cargo test --release -p projekt-engine --lib import_obj -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn a_million_triangles_are_read_quickly() {
        use std::fmt::Write;
        let d = test_dir("large");
        let side = 708u32;
        let mut text = String::new();
        for y in 0..=side {
            for x in 0..=side {
                let (u, v) = (x as f32 / side as f32, y as f32 / side as f32);
                writeln!(text, "v {u:.6} {v:.6} {:.6}\nvt {u:.6} {v:.6}", u * v).unwrap();
            }
        }
        for y in 0..side {
            for x in 0..side {
                let a = y * (side + 1) + x + 1;
                let (b, c, e) = (a + 1, a + side + 2, a + side + 1);
                writeln!(text, "f {a}/{a} {b}/{b} {c}/{c}\nf {a}/{a} {c}/{c} {e}/{e}").unwrap();
            }
        }
        let f = d.join("large.obj");
        std::fs::write(&f, text).unwrap();
        let start = std::time::Instant::now();
        let mesh = build(&read(&f), Options { center: true, size: Some(2.0), z_up: false, flip_v: true });
        println!("{} triangles in {:?}", mesh.triangle_count(), start.elapsed());
        assert!(mesh.triangle_count() > 1_000_000);
        assert!(start.elapsed().as_secs() < 10);
        let _ = std::fs::remove_dir_all(d);
    }
}
