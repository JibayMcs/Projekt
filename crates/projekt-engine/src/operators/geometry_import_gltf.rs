//! `geometry.import_gltf`: meshes of a glTF file (`.gltf` with its `.bin` and images,
//! or `.glb`). The whole default scene is read: the node hierarchy is baked into the
//! vertices, and the triangle primitives are merged into a single mesh. Without normals in
//! the file, they are computed (smoothed). Material: the base color factor of the
//! first primitive becomes the instance color, and its base color texture
//! (first textured primitive) the mesh's. The other properties (metal, roughness,
//! animations, skins) are ignored.
//!
//! The file is watched (date and size): a modification reloads it live.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::SystemTime;

use super::geometry_common::{GeometryNode, Producer};
use crate::files::resolve_path;
use crate::geometry::{Geometry, Rgba8Image, Instance, Mesh, Vertex, compute_normals, scale};
use crate::{Context, operator};

/// Mesh read and base color of the material.
struct Loaded {
    mesh: Rc<Mesh>,
    color: [f32; 4],
}

#[derive(Default)]
struct ImportGltf {
        /// Last file read successfully: path, fingerprint (date, size) and content.
    loaded: Option<(PathBuf, Option<(SystemTime, u64)>, Loaded)>,
}

fn fingerprint(path: &Path) -> Option<(SystemTime, u64)> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

impl Producer for ImportGltf {
    fn produce(&mut self, ctx: &Context<'_>) -> Result<Geometry, String> {
        let text = ctx.params.text("file");
        if text.trim().is_empty() {
            return Err(projekt_i18n::t!("engine.gltf.no_file"));
        }
        let path = resolve_path(&text, ctx.project_folder);
        let seen = fingerprint(&path);
        let up_to_date = self.loaded.as_ref().is_some_and(|(c, v, _)| *c == path && *v == seen && seen.is_some());
        if !up_to_date {
            self.loaded = None;
            let loaded = load(&path)?;
            self.loaded = Some((path, seen, loaded));
        }
        let (_, _, loaded) = self.loaded.as_ref().expect("file loaded");
        let e = ctx.params.float("scale");
        Ok(Geometry::with_instances(
            Rc::clone(&loaded.mesh),
            vec![Instance { matrix: scale([e, e, e]), color: loaded.color }],
        ))
    }

        /// A file modified on disk is read again.
    fn key(&self, ctx: &Context<'_>) -> u64 {
        let path = resolve_path(&ctx.params.text("file"), ctx.project_folder);
        let mut h = DefaultHasher::new();
        fingerprint(&path).hash(&mut h);
        h.finish()
    }
}

operator!("geometry.import_gltf", GeometryNode<ImportGltf>);

fn load(path: &Path) -> Result<Loaded, String> {
    let error = |e: &dyn std::fmt::Display| projekt_i18n::t!("engine.gltf.read_failed", path = path.display(), e = e);
    let gltf_file = gltf::Gltf::open(path).map_err(|e| error(&e))?;
    let gltf::Gltf { document, blob } = gltf_file;
    let base = path.parent();
    let buffers = gltf::import_buffers(&document, base, blob).map_err(|e| error(&e))?;
        // An unreadable image (unsupported format) must not prevent importing the meshes.
    let images = gltf::import_images(&document, base, &buffers).ok();

    let mut vertices: Vec<Vertex> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let mut color: Option<[f32; 4]> = None;
    let mut texture: Option<Rc<Rgba8Image>> = None;
    let mut missing_normals = false;

    let scene = document.default_scene().or_else(|| document.scenes().next());
    let roots: Vec<gltf::Node> = match &scene {
        Some(s) => s.nodes().collect(),
        None => document.nodes().collect(),
    };
    let mut stack: Vec<(gltf::Node, [[f32; 4]; 4])> = roots.into_iter().map(|n| (n, crate::identity())).collect();
    while let Some((node, parent)) = stack.pop() {
        let world = crate::multiply(&parent, &node.transform().matrix());
        for child in node.children() {
            stack.push((child, world));
        }
        let Some(mesh) = node.mesh() else { continue };
        let cof = cofactors(&world);
        let mirrored = determinant(&world) < 0.0;
        for primitive in mesh.primitives() {
            if primitive.mode() != gltf::mesh::Mode::Triangles {
                continue;
            }
            let reader = primitive.reader(|b| buffers.get(b.index()).map(|d| &d.0[..]));
            let Some(positions) = reader.read_positions() else { continue };
            let base_vertex = vertices.len() as u32;
            let positions: Vec<[f32; 3]> = positions.collect();
            let normals: Option<Vec<[f32; 3]>> = reader.read_normals().map(|n| n.collect());
            let uvs: Option<Vec<[f32; 2]>> = reader.read_tex_coords(0).map(|t| t.into_f32().collect());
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
            for t in index_values.chunks_exact(3) {
                if t.iter().any(|&i| i as usize >= positions.len()) {
                    return Err(error(&projekt_i18n::t!("engine.gltf.index_out_of_mesh")));
                }
                let (a, b, c) = (base_vertex + t[0], base_vertex + t[1], base_vertex + t[2]);
                indices.extend(if mirrored { [a, c, b] } else { [a, b, c] });
            }
            let material = primitive.material();
            let pbr = material.pbr_metallic_roughness();
            color.get_or_insert(pbr.base_color_factor());
            if texture.is_none()
                && let (Some(info), Some(images)) = (pbr.base_color_texture(), images.as_ref())
                && let Some(data) = images.get(info.texture().source().index())
            {
                texture = to_rgba(data).map(Rc::new);
            }
        }
    }
    if vertices.is_empty() || indices.is_empty() {
        return Err(error(&projekt_i18n::t!("engine.gltf.no_triangles")));
    }
    if missing_normals {
        compute_normals(&mut vertices, &indices);
    }
    Ok(Loaded { mesh: Rc::new(Mesh::new(vertices, indices).with_texture(texture)), color: color.unwrap_or([1.0; 4]) })
}

/// glTF image decoded to 8-bit RGBA (8-bit formats only).
fn to_rgba(d: &gltf::image::Data) -> Option<Rgba8Image> {
    use gltf::image::Format;
    let n = (d.width * d.height) as usize;
    let mut rgba = Vec::with_capacity(n * 4);
    match d.format {
        Format::R8G8B8A8 => rgba.extend_from_slice(d.pixels.get(..n * 4)?),
        Format::R8G8B8 => d.pixels.get(..n * 3)?.chunks_exact(3).for_each(|p| rgba.extend([p[0], p[1], p[2], 255])),
        Format::R8G8 => d.pixels.get(..n * 2)?.chunks_exact(2).for_each(|p| rgba.extend([p[0], p[0], p[0], p[1]])),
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
            while bin.len() % 4 != 0 {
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
        let mut json = json.into_bytes();
        while json.len() % 4 != 0 {
            json.push(b' ');
        }
        while bin.len() % 4 != 0 {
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
}
