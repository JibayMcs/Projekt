//! `geometry.import_gltf`: meshes of a glTF file (`.gltf` with its `.bin` and images,
//! or `.glb`). The whole default scene is read: the node hierarchy is baked into the
//! vertices, and the triangle primitives are merged into a single mesh. Without normals in
//! the file, they are computed (smoothed). Material: the base color factor of the
//! first primitive becomes the instance color, and its base color texture
//! (first textured primitive) the mesh's. The other properties (metal, roughness,
//! animations, skins) are ignored.
//!
//! `mesh_filter` and `material_filter` keep only some primitives (see [`Pattern`]). With a
//! filter, each kept primitive is read with the UV set of its base color texture, and the
//! emission of its material (factor, strength, texture) is carried by the mesh. Without a
//! filter the emission is ignored.
//!
//! The file is watched (date and size): a modification reloads it live. It is read and decoded
//! once for all the nodes that import it.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::time::SystemTime;

use super::geometry_common::{GeometryNode, Producer};
use crate::files::resolve_path;
use crate::geometry::{Geometry, Rgba8Image, Instance, Mesh, MeshEmission, Vertex, compute_normals, scale};
use crate::{Context, Params, operator};

/// Names listed at most per category in the node info and the errors.
const MAX_LISTED_NAMES: usize = 40;

/// Mesh read and base color of the material.
struct Loaded {
    mesh: Rc<Mesh>,
    color: [f32; 4],
}

/// Comma-separated name patterns, `*` standing for any run of characters. Empty: no filter.
#[derive(Debug, Clone, PartialEq, Default)]
struct Pattern(Vec<String>);

impl Pattern {
    fn parse(text: &str) -> Self {
        Self(text.split(',').map(str::trim).filter(|p| !p.is_empty()).map(String::from).collect())
    }

    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// True without a filter, or if one of the names matches one of the patterns.
    fn accepts(&self, names: &[Option<&str>]) -> bool {
        self.is_empty() || names.iter().flatten().any(|n| self.0.iter().any(|p| wildcard(p, n)))
    }
}

/// Case-sensitive match of `name` against `pattern`, where `*` matches any run of characters.
fn wildcard(pattern: &str, name: &str) -> bool {
    let mut parts = pattern.split('*');
    let Some(mut rest) = name.strip_prefix(parts.next().unwrap_or_default()) else { return false };
    let mut parts: Vec<&str> = parts.collect();
    let Some(last) = parts.pop() else { return rest.is_empty() };
    for part in parts {
        let Some(at) = rest.find(part) else { return false };
        rest = &rest[at + part.len()..];
    }
    rest.ends_with(last)
}

#[derive(Debug, Clone, PartialEq, Default)]
struct Filter {
    mesh: Pattern,
    material: Pattern,
}

impl Filter {
    fn is_empty(&self) -> bool {
        self.mesh.is_empty() && self.material.is_empty()
    }
}

type Fingerprint = Option<(SystemTime, u64)>;

/// A file read and decoded, shared by the nodes that import it.
struct Source {
    document: gltf::Document,
    buffers: Vec<gltf::buffer::Data>,
    /// By image index; only the base color and emissive images are decoded.
    images: Vec<Option<Rc<Rgba8Image>>>,
    /// Names that the filters can target, as listed in the node info.
    names: String,
}

thread_local! {
    /// Files in use, by path. Weak: a file is freed with the last node that imports it.
    static SOURCES: RefCell<HashMap<PathBuf, (Fingerprint, Weak<Source>)>> = RefCell::default();
}

/// The decoded file, reused if another node already holds it with the same date and size.
fn open_shared(path: &Path, seen: Fingerprint) -> Result<Rc<Source>, String> {
    let found = SOURCES.with_borrow(|c| c.get(path).filter(|(v, _)| *v == seen && seen.is_some()).and_then(|(_, s)| s.upgrade()));
    if let Some(source) = found {
        return Ok(source);
    }
    let source = Rc::new(Source::open(path)?);
    SOURCES.with_borrow_mut(|c| {
        c.retain(|_, (_, s)| s.strong_count() > 0);
        c.insert(path.to_path_buf(), (seen, Rc::downgrade(&source)));
    });
    Ok(source)
}

fn read_error(path: &Path, e: &dyn std::fmt::Display) -> String {
    projekt_i18n::t!("engine.gltf.read_failed", path = path.display(), e = e)
}

impl Source {
    fn open(path: &Path) -> Result<Self, String> {
        let gltf_file = gltf::Gltf::open(path).map_err(|e| read_error(path, &e))?;
        let gltf::Gltf { document, blob } = gltf_file;
        let base = path.parent();
        let buffers = gltf::import_buffers(&document, base, blob).map_err(|e| read_error(path, &e))?;
        // An unreadable image (unsupported format) must not prevent importing the meshes.
        let data = gltf::import_images(&document, base, &buffers).unwrap_or_default();
        let used: HashSet<usize> = document
            .materials()
            .flat_map(|m| [m.pbr_metallic_roughness().base_color_texture(), m.emissive_texture()])
            .flatten()
            .map(|info| info.texture().source().index())
            .collect();
        let images = data.iter().enumerate().map(|(i, d)| used.contains(&i).then(|| to_rgba(d)).flatten().map(Rc::new)).collect();
        let names = names(&document);
        Ok(Self { document, buffers, images, names })
    }

    fn image(&self, info: &gltf::texture::Info<'_>) -> Option<Rc<Rgba8Image>> {
        self.images.get(info.texture().source().index())?.clone()
    }

    /// Merges the triangle primitives accepted by the filter.
    fn build(&self, path: &Path, filter: &Filter) -> Result<Loaded, String> {
        let filtered = !filter.is_empty();
        let mut vertices: Vec<Vertex> = Vec::new();
        let mut indices: Vec<u32> = Vec::new();
        let mut color: Option<[f32; 4]> = None;
        let mut texture: Option<Rc<Rgba8Image>> = None;
        let mut emission: Option<MeshEmission> = None;
        let mut missing_normals = false;
        let mut matched = false;

        for (node, world) in mesh_nodes(&self.document) {
            let Some(mesh) = node.mesh() else { continue };
            if !filter.mesh.accepts(&[mesh.name(), node.name()]) {
                continue;
            }
            let cof = cofactors(&world);
            let mirrored = determinant(&world) < 0.0;
            for primitive in mesh.primitives() {
                let material = primitive.material();
                if primitive.mode() != gltf::mesh::Mode::Triangles || !filter.material.accepts(&[material.name()]) {
                    continue;
                }
                matched = true;
                let reader = primitive.reader(|b| self.buffers.get(b.index()).map(|d| &d.0[..]));
                let Some(positions) = reader.read_positions() else { continue };
                let pbr = material.pbr_metallic_roughness();
                let uv_set = filtered
                    .then(|| pbr.base_color_texture().or_else(|| material.emissive_texture()))
                    .flatten()
                    .map_or(0, |info| info.tex_coord());
                let base_vertex = vertices.len() as u32;
                let positions: Vec<[f32; 3]> = positions.collect();
                let normals: Option<Vec<[f32; 3]>> = reader.read_normals().map(|n| n.collect());
                let uvs: Option<Vec<[f32; 2]>> =
                    reader.read_tex_coords(uv_set).or_else(|| reader.read_tex_coords(0)).map(|t| t.into_f32().collect());
                missing_normals |= normals.is_none();
                for (k, p) in positions.iter().enumerate() {
                    let n = normals.as_ref().and_then(|n| n.get(k)).copied().unwrap_or([0.0, 1.0, 0.0]);
                    vertices.push(Vertex {
                        position: crate::geometry::transform_point(&world, *p),
                        normal: normalize(apply(&cof, n)),
                        uv: uvs.as_ref().and_then(|u| u.get(k)).copied().unwrap_or([0.0, 0.0]),
                    });
                }
                let index_values: Vec<u32> = match reader.read_indices() {
                    Some(i) => i.into_u32().collect(),
                    None => (0..positions.len() as u32).collect(),
                };
                for t in index_values.as_chunks::<3>().0 {
                    if t.iter().any(|&i| i as usize >= positions.len()) {
                        return Err(read_error(path, &projekt_i18n::t!("engine.gltf.index_out_of_mesh")));
                    }
                    let (a, b, c) = (base_vertex + t[0], base_vertex + t[1], base_vertex + t[2]);
                    indices.extend(if mirrored { [a, c, b] } else { [a, b, c] });
                }
                color.get_or_insert(pbr.base_color_factor());
                if texture.is_none() {
                    texture = pbr.base_color_texture().and_then(|info| self.image(&info));
                }
                if filtered && emission.is_none() {
                    let strength = material.emissive_strength().unwrap_or(1.0);
                    let factor = material.emissive_factor().map(|c| c * strength);
                    if factor.iter().any(|&c| c > 0.0) {
                        let texture = material.emissive_texture().and_then(|info| self.image(&info));
                        emission = Some(MeshEmission { color: factor, texture });
                    }
                }
            }
        }
        if filtered && !matched {
            return Err(projekt_i18n::t!("engine.gltf.no_match", names = self.names));
        }
        if vertices.is_empty() || indices.is_empty() {
            return Err(read_error(path, &projekt_i18n::t!("engine.gltf.no_triangles")));
        }
        if missing_normals {
            compute_normals(&mut vertices, &indices);
        }
        let mesh = Mesh::new(vertices, indices).with_texture(texture).with_emission(emission.map(Rc::new));
        Ok(Loaded { mesh: Rc::new(mesh), color: color.unwrap_or([1.0; 4]) })
    }
}

/// Nodes of the default scene that carry a mesh, with their world matrix.
fn mesh_nodes(document: &gltf::Document) -> Vec<(gltf::Node<'_>, [[f32; 4]; 4])> {
    let scene = document.default_scene().or_else(|| document.scenes().next());
    let roots: Vec<gltf::Node> = match &scene {
        Some(s) => s.nodes().collect(),
        None => document.nodes().collect(),
    };
    let mut stack: Vec<(gltf::Node, [[f32; 4]; 4])> = roots.into_iter().map(|n| (n, crate::identity())).collect();
    let mut found = Vec::new();
    while let Some((node, parent)) = stack.pop() {
        let world = crate::multiply(&parent, &node.transform().matrix());
        for child in node.children() {
            stack.push((child, world));
        }
        if node.mesh().is_some() {
            found.push((node, world));
        }
    }
    found
}

/// One line per category (meshes, nodes whose name differs from their mesh's, materials) of the
/// names found on the triangle primitives of the scene, in file order.
fn names(document: &gltf::Document) -> String {
    let mut meshes = BTreeSet::new();
    let mut nodes = BTreeSet::new();
    let mut materials = BTreeSet::new();
    for (node, _) in mesh_nodes(document) {
        let Some(mesh) = node.mesh() else { continue };
        let mut triangles = mesh.primitives().filter(|p| p.mode() == gltf::mesh::Mode::Triangles).peekable();
        if triangles.peek().is_none() {
            continue;
        }
        if let Some(name) = mesh.name() {
            meshes.insert((mesh.index(), name.to_string()));
        }
        if let Some(name) = node.name().filter(|n| Some(*n) != mesh.name()) {
            nodes.insert((node.index(), name.to_string()));
        }
        for material in triangles.map(|p| p.material()) {
            if let (Some(index), Some(name)) = (material.index(), material.name()) {
                materials.insert((index, name.to_string()));
            }
        }
    }
    let list = |set: BTreeSet<(usize, String)>| {
        let mut seen = HashSet::new();
        let all: Vec<String> = set.into_iter().map(|(_, n)| n).filter(|n| seen.insert(n.clone())).collect();
        let mut text = all.iter().take(MAX_LISTED_NAMES).cloned().collect::<Vec<_>>().join(", ");
        if all.len() > MAX_LISTED_NAMES {
            text = format!("{text} (+{})", all.len() - MAX_LISTED_NAMES);
        }
        text
    };
    let mut lines = Vec::new();
    let (meshes, nodes, materials) = (list(meshes), list(nodes), list(materials));
    if !meshes.is_empty() {
        lines.push(projekt_i18n::t!("engine.gltf.info_meshes", names = meshes));
    }
    if !nodes.is_empty() {
        lines.push(projekt_i18n::t!("engine.gltf.info_nodes", names = nodes));
    }
    if !materials.is_empty() {
        lines.push(projekt_i18n::t!("engine.gltf.info_materials", names = materials));
    }
    lines.join("\n")
}

#[derive(Default)]
struct ImportGltf {
    /// Last file read successfully: path, fingerprint (date, size) and content.
    source: Option<(PathBuf, Fingerprint, Rc<Source>)>,
    /// Mesh built from `source` for a filter (or why it could not be): a failing node is
    /// evaluated every frame and must not rebuild it each time.
    built: Option<(Filter, Result<Loaded, String>)>,
}

/// Stamp of the file, checked on disk at most once per [`crate::files::STAMP_INTERVAL`].
fn fingerprint(path: &Path) -> Fingerprint {
    crate::files::stamp(path)
}

impl Producer for ImportGltf {
    fn produce(&mut self, ctx: &Context<'_>) -> Result<Geometry, String> {
        let text = ctx.params.text("file");
        if text.trim().is_empty() {
            self.source = None;
            self.built = None;
            return Err(projekt_i18n::t!("engine.gltf.no_file"));
        }
        let path = resolve_path(&text, ctx.project_folder);
        let seen = fingerprint(&path);
        let up_to_date = self.source.as_ref().is_some_and(|(c, v, _)| *c == path && *v == seen && seen.is_some());
        if !up_to_date {
            self.source = None;
            self.built = None;
            let source = open_shared(&path, seen)?;
            self.source = Some((path.clone(), seen, source));
        }
        let (_, _, source) = self.source.as_ref().expect("file loaded");
        let filter = Filter {
            mesh: Pattern::parse(&ctx.params.text("mesh_filter")),
            material: Pattern::parse(&ctx.params.text("material_filter")),
        };
        if self.built.as_ref().is_none_or(|(f, _)| *f != filter) {
            let loaded = source.build(&path, &filter);
            self.built = Some((filter, loaded));
        }
        let loaded = self.built.as_ref().expect("mesh built").1.as_ref().map_err(String::clone)?;
        let e = ctx.params.float("scale");
        Ok(Geometry::with_instances(
            Rc::clone(&loaded.mesh),
            vec![Instance { matrix: scale([e, e, e]), color: loaded.color, ..Instance::identity() }],
        ))
    }

    /// The names that the filters can target.
    fn details(&self) -> Option<String> {
        self.source.as_ref().map(|(_, _, s)| s.names.clone()).filter(|n| !n.is_empty())
    }

    /// A file modified on disk is read again (noticed within [`crate::files::STAMP_INTERVAL`]).
    fn external_signature(&self, params: &Params<'_>, project_folder: Option<&Path>) -> u64 {
        let path = resolve_path(&params.text("file"), project_folder);
        let mut h = DefaultHasher::new();
        crate::files::stamp(&path).hash(&mut h);
        h.finish()
    }
}

operator!("geometry.import_gltf", GeometryNode<ImportGltf>);

/// glTF image decoded to 8-bit RGBA (8-bit formats only).
fn to_rgba(d: &gltf::image::Data) -> Option<Rgba8Image> {
    use gltf::image::Format;
    let n = (d.width * d.height) as usize;
    let mut rgba = Vec::with_capacity(n * 4);
    match d.format {
        Format::R8G8B8A8 => rgba.extend_from_slice(d.pixels.get(..n * 4)?),
        Format::R8G8B8 => d.pixels.get(..n * 3)?.as_chunks::<3>().0.iter().for_each(|p| rgba.extend([p[0], p[1], p[2], 255])),
        Format::R8G8 => d.pixels.get(..n * 2)?.as_chunks::<2>().0.iter().for_each(|p| rgba.extend([p[0], p[0], p[0], p[1]])),
        Format::R8 => d.pixels.get(..n)?.iter().for_each(|&p| rgba.extend([p, p, p, 255])),
        _ => return None,
    }
    Rgba8Image::from_raw(d.width, d.height, rgba)
}

type Mat3 = [[f32; 3]; 3];

fn column(m: &[[f32; 4]; 4], c: usize) -> [f32; 3] {
    [m[c][0], m[c][1], m[c][2]]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn determinant(m: &[[f32; 4]; 4]) -> f32 {
    let x = cross(column(m, 1), column(m, 2));
    let a = column(m, 0);
    a[0] * x[0] + a[1] * x[1] + a[2] * x[2]
}

fn cofactors(m: &[[f32; 4]; 4]) -> Mat3 {
    let (a, b, c) = (column(m, 0), column(m, 1), column(m, 2));
    [cross(b, c), cross(c, a), cross(a, b)]
}

fn apply(m: &Mat3, v: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|l| m[0][l] * v[0] + m[1][l] * v[1] + m[2][l] * v[2])
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if n > 1e-12 { [v[0] / n, v[1] / n, v[2] / n] } else { [0.0, 1.0, 0.0] }
}

#[cfg(test)]
mod tests {
    use super::super::geometry_common::tests::*;
    use super::*;
    use crate::tests::*;
    use projekt_graph::ParamValue;

        /// A minimal GLB: one triangle (positions, normals, uv, u16 indices) under a node
        /// translated by (10, 0, 0), red material with an embedded 2x2 PNG texture.
    fn minimal_glb(with_normals: bool) -> Vec<u8> {
        let positions: [f32; 9] = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let normals: [f32; 9] = [0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0];
        let uvs: [f32; 6] = [0.0, 0.0, 1.0, 0.0, 0.0, 1.0];
        let indices: [u16; 3] = [0, 1, 2];
        let mut png = Vec::new();
        let img = image::RgbaImage::from_fn(2, 2, |x, y| image::Rgba([(x * 255) as u8, (y * 255) as u8, 0, 255]));
        image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();

        let mut bin: Vec<u8> = Vec::new();
        let view = |bytes: &[u8], bin: &mut Vec<u8>| {
            while !bin.len().is_multiple_of(4) {
                bin.push(0);
            }
            let start = bin.len();
            bin.extend_from_slice(bytes);
            (start, bytes.len())
        };
        let v_pos = view(bytemuck::cast_slice(&positions), &mut bin);
        let v_nor = view(bytemuck::cast_slice(&normals), &mut bin);
        let v_uv = view(bytemuck::cast_slice(&uvs), &mut bin);
        let v_idx = view(bytemuck::cast_slice(&indices), &mut bin);
        let v_png = view(&png, &mut bin);
        let normal = if with_normals { r#","NORMAL":1"# } else { "" };
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],
"nodes":[{{"mesh":0,"translation":[10,0,0]}}],
"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0{normal},"TEXCOORD_0":2}},"indices":3,"material":0}}]}}],
"materials":[{{"pbrMetallicRoughness":{{"baseColorFactor":[1,0,0,1],"baseColorTexture":{{"index":0}}}}}}],
"textures":[{{"source":0}}],"images":[{{"bufferView":4,"mimeType":"image/png"}}],
"buffers":[{{"byteLength":{}}}],
"bufferViews":[{{"buffer":0,"byteOffset":{},"byteLength":{}}},{{"buffer":0,"byteOffset":{},"byteLength":{}}},{{"buffer":0,"byteOffset":{},"byteLength":{}}},{{"buffer":0,"byteOffset":{},"byteLength":{}}},{{"buffer":0,"byteOffset":{},"byteLength":{}}}],
"accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]}},
{{"bufferView":1,"componentType":5126,"count":3,"type":"VEC3"}},
{{"bufferView":2,"componentType":5126,"count":3,"type":"VEC2"}},
{{"bufferView":3,"componentType":5123,"count":3,"type":"SCALAR"}}]}}"#,
            bin.len(),
            v_pos.0, v_pos.1, v_nor.0, v_nor.1, v_uv.0, v_uv.1, v_idx.0, v_idx.1, v_png.0, v_png.1
        );
        pack_glb(json, bin)
    }

    /// GLB container of a JSON document and its binary chunk.
    fn pack_glb(json: String, mut bin: Vec<u8>) -> Vec<u8> {
        let mut json = json.into_bytes();
        while !json.len().is_multiple_of(4) {
            json.push(b' ');
        }
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        let total = 12 + 8 + json.len() + 8 + bin.len();
        let mut glb = Vec::new();
        glb.extend_from_slice(b"glTF");
        glb.extend_from_slice(&2u32.to_le_bytes());
        glb.extend_from_slice(&(total as u32).to_le_bytes());
        glb.extend_from_slice(&(json.len() as u32).to_le_bytes());
        glb.extend_from_slice(b"JSON");
        glb.extend_from_slice(&json);
        glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(b"BIN\0");
        glb.extend_from_slice(&bin);
        glb
    }

        /// Two meshes and two materials, one triangle each. Mesh "Screen" (node "TvNode", material
    /// "ScreenMat": green, emissive texture of strength 2, base color on the second UV set) and
    /// mesh "Body" (node "Body", material "BodyMat": red, textured, 10 units further on X).
    fn two_part_glb() -> Vec<u8> {
        let positions: [f32; 9] = [-1.0, -1.0, 0.0, 1.0, -1.0, 0.0, 0.0, 1.0, 0.0];
        let uv0: [f32; 6] = [0.0, 0.0, 1.0, 0.0, 0.0, 1.0];
        let uv1: [f32; 6] = [0.5, 0.5, 0.5, 0.5, 0.5, 0.5];
        let png = |color: [u8; 4], size: u32| {
            let mut out = Vec::new();
            let img = image::RgbaImage::from_pixel(size, size, image::Rgba(color));
            image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
            out
        };
        let chunks = [
            bytemuck::cast_slice(&positions).to_vec(),
            bytemuck::cast_slice(&uv0).to_vec(),
            bytemuck::cast_slice(&uv1).to_vec(),
            png([255, 255, 255, 255], 2),
            png([0, 0, 255, 255], 4),
        ];
        let mut bin = Vec::new();
        let mut views = Vec::new();
        for c in &chunks {
            while bin.len() % 4 != 0 {
                bin.push(0);
            }
            views.push(format!(r#"{{"buffer":0,"byteOffset":{},"byteLength":{}}}"#, bin.len(), c.len()));
            bin.extend_from_slice(c);
        }
        while bin.len() % 4 != 0 {
            bin.push(0);
        }
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"extensionsUsed":["KHR_materials_emissive_strength"],
"scene":0,"scenes":[{{"nodes":[0,1]}}],
"nodes":[{{"name":"TvNode","mesh":0}},{{"name":"Body","mesh":1,"translation":[10,0,0]}}],
"meshes":[{{"name":"Screen","primitives":[{{"attributes":{{"POSITION":0,"TEXCOORD_0":1,"TEXCOORD_1":2}},"material":0}}]}},
{{"name":"Body","primitives":[{{"attributes":{{"POSITION":0,"TEXCOORD_0":1}},"material":1}}]}}],
"materials":[{{"name":"ScreenMat","pbrMetallicRoughness":{{"baseColorFactor":[0,1,0,1],"baseColorTexture":{{"index":0,"texCoord":1}}}},
"emissiveFactor":[1,1,1],"emissiveTexture":{{"index":1}},"extensions":{{"KHR_materials_emissive_strength":{{"emissiveStrength":2}}}}}},
{{"name":"BodyMat","pbrMetallicRoughness":{{"baseColorFactor":[1,0,0,1],"baseColorTexture":{{"index":0}}}}}}],
"textures":[{{"source":0}},{{"source":1}}],
"images":[{{"bufferView":3,"mimeType":"image/png"}},{{"bufferView":4,"mimeType":"image/png"}}],
"buffers":[{{"byteLength":{}}}],"bufferViews":[{}],
"accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[-1,-1,0],"max":[1,1,0]}},
{{"bufferView":1,"componentType":5126,"count":3,"type":"VEC2"}},
{{"bufferView":2,"componentType":5126,"count":3,"type":"VEC2"}}]}}"#,
            bin.len(),
            views.join(",")
        );
        pack_glb(json, bin)
    }

    fn load(path: &Path) -> Result<Loaded, String> {
        filtered(path, "", "")
    }

    fn filtered(path: &Path, mesh: &str, material: &str) -> Result<Loaded, String> {
        let filter = Filter { mesh: Pattern::parse(mesh), material: Pattern::parse(material) };
        Source::open(path)?.build(path, &filter)
    }

    /// Temporary directory specific to a test.
    fn test_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("projekt-gltf-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_minimal_glb_is_imported_with_its_texture_and_color() {
        let d = test_dir("minimal");
        let f = d.join("triangle.glb");
        std::fs::write(&f, minimal_glb(true)).unwrap();
        let c = load(&f).expect("import");
        assert_eq!(c.mesh.vertices.len(), 3);
        assert_eq!(c.mesh.indices, vec![0, 1, 2]);
        assert_eq!(c.color, [1.0, 0.0, 0.0, 1.0]);
                // The node's translation is baked into the vertices.
        assert_eq!(c.mesh.vertices[1].position, [11.0, 0.0, 0.0]);
        assert_eq!(c.mesh.vertices[2].uv, [0.0, 1.0]);
        assert_eq!(c.mesh.vertices[0].normal, [0.0, 0.0, 1.0]);
        let t = c.mesh.texture.as_ref().expect("base texture");
        assert_eq!(t.dimensions(), (2, 2));
        assert_eq!(t.get_pixel(1, 0).0, [255, 0, 0, 255]);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn missing_normals_are_computed() {
        let d = test_dir("no-normals");
        let f = d.join("t.glb");
        std::fs::write(&f, minimal_glb(false)).unwrap();
        let c = load(&f).expect("import");
        for s in &c.mesh.vertices {
            assert!((s.normal[2] - 1.0).abs() < 1e-5, "{:?}", s.normal);
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_missing_or_invalid_file_gives_a_readable_error() {
        let d = test_dir("invalid");
        assert!(load(&d.join("absent.glb")).is_err());
        let f = d.join("fake.glb");
        std::fs::write(&f, b"not a glb").unwrap();
        assert!(load(&f).is_err());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn the_node_imports_the_file_and_notices_its_modification() {
        let Some(mut e) = engine() else { return };
        let d = test_dir("node");
        let f = d.join("triangle.glb");
        std::fs::write(&f, minimal_glb(true)).unwrap();
        let mut g = new_history();
        let n = add_node(&mut g, "geometry.import_gltf");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.error(n).is_some_and(|m| m.contains("aucun fichier")));
        param(&mut g, n, "file", ParamValue::Text(f.display().to_string()));
        param(&mut g, n, "scale", ParamValue::Float(2.0));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.error(n), None);
        let geo = e.geometry(n).expect("geometry");
        assert_eq!((geo.vertex_count(), geo.mesh.triangle_count(), geo.instance_count()), (3, 1, 1));
        assert_eq!(geo.instances[0].color, [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(geo.instances[0].matrix[0][0], 2.0);
        assert!(geo.mesh.texture.is_some());
        assert!(preview_drawn(&e, n), "preview of the textured triangle");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn patterns_accept_exact_names_wildcards_and_lists() {
        for (pattern, name, expected) in [
            ("Screen", "Screen", true),
            ("Screen", "screen", false),
            ("Screen", "Screen.001", false),
            ("Screen*", "Screen.001", true),
            ("*Mat", "ScreenMat", true),
            ("*een*", "Screen", true),
            ("S*n", "Screen", true),
            ("S*x*n", "Screen", false),
            ("ab*ba", "aba", false),
            ("*", "", true),
            ("Body, Screen", "Screen", true),
        ] {
            assert_eq!(Pattern::parse(pattern).accepts(&[Some(name)]), expected, "{pattern} / {name}");
        }
        assert!(Pattern::parse(" , ").is_empty());
        assert!(!Pattern::parse("*").accepts(&[None]), "an unnamed element matches no filter");
    }

    #[test]
    fn filters_keep_the_primitives_with_their_own_uv_textures_and_colors() {
        let d = test_dir("filters");
        let f = d.join("tv.glb");
        std::fs::write(&f, two_part_glb()).unwrap();

        for (mesh, material) in [("Screen", ""), ("TvNode", ""), ("", "ScreenMat"), ("", "Screen*"), ("*", "ScreenMat")] {
            let c = filtered(&f, mesh, material).expect("import");
            assert_eq!(c.mesh.indices, vec![0, 1, 2], "{mesh} / {material}");
            assert_eq!(c.color, [0.0, 1.0, 0.0, 1.0]);
            assert_eq!(c.mesh.vertices[1].position, [1.0, -1.0, 0.0]);
            assert_eq!(c.mesh.vertices[1].uv, [0.5, 0.5], "UV set of the base color texture");
            assert_eq!(c.mesh.texture.as_ref().expect("base texture").dimensions(), (2, 2));
            let emission = c.mesh.emission.as_ref().expect("emission");
            assert_eq!(emission.color, [2.0, 2.0, 2.0]);
            assert_eq!(emission.texture.as_ref().expect("emissive texture").dimensions(), (4, 4));
        }

        let body = filtered(&f, "", "BodyMat").expect("import");
        assert_eq!(body.color, [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(body.mesh.vertices[1].position, [11.0, -1.0, 0.0]);
        assert_eq!(body.mesh.vertices[1].uv, [1.0, 0.0]);
        assert!(body.mesh.emission.is_none());

        assert_eq!(filtered(&f, "Screen, Body", "").expect("both").mesh.triangle_count(), 2);
        let error = filtered(&f, "Screen", "BodyMat").err().expect("both filters must match");
        assert!(error.contains("Screen") && error.contains("ScreenMat") && error.contains("TvNode"), "{error}");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn without_a_filter_everything_is_merged_as_before() {
        let d = test_dir("unfiltered");
        let f = d.join("tv.glb");
        std::fs::write(&f, two_part_glb()).unwrap();
        let c = load(&f).expect("import");
        // The scene stack is popped from the end: "Body" comes first.
        assert_eq!(c.mesh.indices, vec![0, 1, 2, 3, 4, 5]);
        assert_eq!(c.mesh.vertices[1].position, [11.0, -1.0, 0.0]);
        assert_eq!(c.color, [1.0, 0.0, 0.0, 1.0]);
        // First UV set for every primitive, and no emission.
        assert_eq!(c.mesh.vertices[4].uv, [1.0, 0.0]);
        assert!(c.mesh.texture.is_some() && c.mesh.emission.is_none());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn nodes_share_the_file_list_its_names_and_show_its_emission() {
        let Some(mut e) = engine() else { return };
        let d = test_dir("shared");
        let f = d.join("tv.glb");
        std::fs::write(&f, two_part_glb()).unwrap();
        let mut g = new_history();
        let screen = add_node(&mut g, "geometry.import_gltf");
        let body = add_node(&mut g, "geometry.import_gltf");
        for n in [screen, body] {
            param(&mut g, n, "file", ParamValue::Text(f.display().to_string()));
        }
        param(&mut g, screen, "material_filter", ParamValue::Text("ScreenMat".into()));
        param(&mut g, body, "mesh_filter", ParamValue::Text("Body".into()));
        let render = add_node(&mut g, "texture.render3d");
        link(&mut g, screen, render, "object1");
        param(&mut g, render, "default_lighting", ParamValue::Bool(false));
        for (p, v) in [("halo", 0.0), ("azimuth", 0.0), ("elevation", 0.0), ("distance", 6.0)] {
            param(&mut g, render, p, ParamValue::Float(v));
        }
        param(&mut g, render, "msaa", ParamValue::Int(0));
        e.evaluate(g.graph(), 0.0, &[screen, body, render]).unwrap();
        assert_eq!((e.error(screen), e.error(body), e.error(render)), (None, None, None));

        let info = e.info(screen).expect("info").to_string();
        for name in ["Screen", "Body", "TvNode", "ScreenMat", "BodyMat"] {
            assert!(info.contains(name), "{name} in {info}");
        }
        let key = std::path::absolute(&f).unwrap();
        let holders = SOURCES.with_borrow(|c| c.get(&key).map(|(_, s)| s.strong_count()));
        assert_eq!(holders, Some(2), "one decoded file for the two nodes");

        // No light: only the emission of the mesh (blue emissive texture) is visible.
        let image = e.read_rgba8(render).expect("render");
        assert_eq!(image.get_pixel(image.width() / 2, image.height() / 2).0, [0, 0, 255, 255]);
        let _ = std::fs::remove_dir_all(d);
    }
}
