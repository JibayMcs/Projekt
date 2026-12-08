//! `geometry.material`: applies a material to the input geometry. The linked textures
//! (color, emission, displacement, and `tex1` to `tex4` for the shader) are read by the 3D Render
//! node. The mesh stays shared. The shader contract is the one of `geometry.shader_material`.

use std::rc::Rc;

use crate::material::{Material, RenderMode};
use crate::{Context, Operator, OpResult, operator};

#[derive(Default)]
struct ApplyMaterial;

impl Operator for ApplyMaterial {
    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let input = ctx.geometry_deferred("geometry").ok_or_else(|| projekt_i18n::t!("engine.geometry.input_without_geometry"))?;
        let p = ctx.params;
        let e = p.color("emission_color");
        let k = p.float("emission_intensity").max(0.0);
        let shader = p.text("shader");
        let material = Material {
            color: p.color("color"),
            color_texture: ctx.texture("color").map(|t| t.view.clone()),
            emission: [e[0] * k, e[1] * k, e[2] * k],
            emission_texture: ctx.texture("emission").map(|t| t.view.clone()),
            roughness: p.float("roughness").clamp(0.0, 1.0),
            metallic: p.float("metallic").clamp(0.0, 1.0),
            displacement: p.float("displacement"),
            displacement_texture: ctx.texture("displacement").map(|t| t.view.clone()),
            shader_textures: super::geometry_shader_material::texture_inputs(ctx),
            shader: (!shader.trim().is_empty()).then_some(shader),
            mode: match p.int("render_mode") {
                1 => RenderMode::Wireframe,
                2 => RenderMode::Points,
                _ => RenderMode::Surface,
            },
            wire_width: p.float("wire_width").clamp(0.5, 16.0),
            wire_color: {
                let c = p.color("wire_color");
                [c[0], c[1], c[2]]
            },
            wire_edges_only: p.bool("wire_edges_only"),
            point_size: p.float("point_size").clamp(1.0, 256.0),
            point_round: p.bool("point_round"),
            point_attenuation: p.float("point_attenuation").max(0.0),
            cast_shadows: p.bool("cast_shadows"),
            receive_shadows: p.bool("receive_shadows"),
            ..Default::default()
        };
        // Always a new value: a linked texture may have changed without the parameters
        // changing, and the render must re-read its views. It costs nothing: the points are
        // shared, and the nodes downstream see that the material alone changed.
        Ok(OpResult::Geometry(Rc::new(input.with_material(material).baking_from(input))))
    }
}

operator!("geometry.material", ApplyMaterial);

#[cfg(test)]
mod tests {
    use super::super::geometry_common::tests::*;
    use crate::tests::*;
    use projekt_graph::{History, NodeId, ParamValue};
    use std::collections::BTreeMap;
    use std::rc::Rc;

    #[test]
    fn the_material_is_applied_without_copying_the_mesh() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let s = add_node(&mut g, "geometry.sphere");
        let m = add_node(&mut g, "geometry.material");
        link(&mut g, s, m, "geometry");
        param(&mut g, m, "emission_intensity", ParamValue::Float(2.0));
        param(&mut g, m, "roughness", ParamValue::Float(0.1));
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_eq!(e.error(m), None);
        let (upstream, geo) = (e.geometry(s).unwrap().clone(), e.geometry(m).unwrap());
        assert!(Rc::ptr_eq(&upstream.mesh, &geo.mesh));
        let mat = geo.material.as_ref().expect("material");
        assert_eq!(mat.emission, [2.0; 3]);
        assert!((mat.roughness - 0.1).abs() < 1e-6);
        assert!(mat.emits());
    }

    /// Centre pixel of a render.
    fn centre(e: &crate::Engine, render: NodeId) -> [u8; 4] {
        e.read_rgba8(render).unwrap().get_pixel(32, 18).0
    }

    /// The linked texture is read again on every change, through Geometry nodes that do not
    /// compute anything again.
    #[test]
    fn a_linked_texture_is_read_again_through_transform_and_instances() {
        for material in ["geometry.material", "geometry.shader_material"] {
            let Some(mut e) = engine() else { return };
            let mut g = new_history();
            let texture = add_node(&mut g, "texture.color");
            param(&mut g, texture, "color", ParamValue::Color([1.0, 0.0, 0.0, 1.0]));
            let sphere = add_node(&mut g, "geometry.sphere");
            let m = add_node(&mut g, material);
            link(&mut g, sphere, m, "geometry");
            link(&mut g, texture, m, "emission");
            param(&mut g, m, "color", ParamValue::Color([0.0, 0.0, 0.0, 1.0]));
            param(&mut g, m, "emission_color", ParamValue::Color([1.0, 1.0, 1.0, 1.0]));
            param(&mut g, m, "emission_intensity", ParamValue::Float(1.0));
            let t = add_node(&mut g, "geometry.transform");
            link(&mut g, m, t, "input");
            let copies = add_node(&mut g, "geometry.instances");
            link(&mut g, t, copies, "input");
            let r = add_node(&mut g, "texture.render3d");
            param(&mut g, r, "default_lighting", ParamValue::Bool(false));
            param(&mut g, r, "halo", ParamValue::Float(0.0));
            param(&mut g, r, "msaa", ParamValue::Int(0));
            // The first copy of the default grid is not at the centre: render the transform
            // output as the first object, the copies as the second one.
            link(&mut g, t, r, "object1");
            link(&mut g, copies, r, "object2");
            param(&mut g, r, "azimuth", ParamValue::Float(0.0));
            param(&mut g, r, "elevation", ParamValue::Float(0.0));
            param(&mut g, r, "distance", ParamValue::Float(6.0));
            e.evaluate(g.graph(), 0.0, &[r]).unwrap();
            assert_eq!(e.error(m), None);
            assert_eq!(centre(&e, r), [255, 0, 0, 255], "{material}");
            let (before, before_copies) = (e.geometry(t).unwrap().clone(), e.geometry(copies).unwrap().clone());

            for (time, color) in [(0.1, [0.0, 1.0, 0.0, 1.0]), (0.2, [0.0, 0.0, 1.0, 1.0])] {
                param(&mut g, texture, "color", ParamValue::Color(color));
                e.evaluate(g.graph(), time, &[r]).unwrap();
                assert_eq!(centre(&e, r), color.map(|c| (c * 255.0) as u8), "{material}");
            }
            // Another texture node: another view in the material, followed downstream.
            let other = add_node(&mut g, "texture.color");
            param(&mut g, other, "color", ParamValue::Color([1.0, 1.0, 0.0, 1.0]));
            unlink(&mut g, texture, m, "emission");
            link(&mut g, other, m, "emission");
            e.evaluate(g.graph(), 0.3, &[r]).unwrap();
            assert_eq!(centre(&e, r), [255, 255, 0, 255], "{material}");
            // A material value alone.
            param(&mut g, m, "emission_intensity", ParamValue::Float(0.0));
            e.evaluate(g.graph(), 0.4, &[r]).unwrap();
            assert_eq!(centre(&e, r), [0, 0, 0, 255], "{material}");

            for (was, node) in [(before, t), (before_copies, copies)] {
                let now = e.geometry(node).unwrap();
                assert!(Rc::ptr_eq(&was.mesh, &now.mesh) && Rc::ptr_eq(&was.instances, &now.instances), "nothing copied");
                assert_eq!(now.material.as_ref().unwrap().emission, [0.0; 3], "the new material follows");
            }
        }
    }

    /// A Merge drops the materials: their changes do not reach it. A bake of deformed points
    /// survives a change of material.
    #[test]
    fn a_material_change_neither_merges_nor_bakes_again() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let texture = add_node(&mut g, "texture.color");
        let cube = add_node(&mut g, "geometry.cube");
        let noise = add_node(&mut g, "geometry.points_noise");
        link(&mut g, cube, noise, "input");
        param(&mut g, noise, "speed", ParamValue::Float(0.0));
        let m = add_node(&mut g, "geometry.material");
        link(&mut g, noise, m, "geometry");
        link(&mut g, texture, m, "color");
        let t = add_node(&mut g, "geometry.transform");
        link(&mut g, m, t, "input");
        let merge = add_node(&mut g, "geometry.merge");
        link(&mut g, t, merge, "a");
        e.evaluate(g.graph(), 0.0, &[merge, t]).unwrap();
        assert_eq!(e.error(merge), None);
        let merged = e.geometry(merge).unwrap().clone();
        let baked = e.geometry(t).unwrap().baked();
        let mut previous = e.geometry(t).unwrap().clone();
        for k in 1..4 {
            param(&mut g, m, "roughness", ParamValue::Float(k as f32 * 0.2));
            let report = e.evaluate(g.graph(), k as f32 * 0.1, &[merge, t]).unwrap();
            assert!(report.recomputed.contains(&merge));
            assert!(Rc::ptr_eq(&merged, e.geometry(merge).unwrap()), "merged once");
            let now = e.geometry(t).unwrap().clone();
            assert!(!Rc::ptr_eq(&previous, &now), "the new material is a new value");
            assert!(now.is_baked(), "the bake is carried over");
            assert!(Rc::ptr_eq(&baked.mesh, &now.baked().mesh));
            assert_eq!(now.baked().material.as_ref().unwrap().roughness, k as f32 * 0.2);
            previous = now;
        }
    }

    /// Cost of a changing linked texture: 128 spheres (about 770 000 triangles) under both
    /// material nodes, 112 followed by a Transform, 16 merged four by four. A frame where the
    /// texture (and a material value) changes must cost the CPU about as much as a still one.
    /// `cargo test --release -p projekt-engine --lib changing_texture_cost -- --nocapture`
    #[test]
    fn changing_texture_cost_under_many_materials() {
        const OBJECTS: usize = 128;
        const MERGED: usize = 16;
        const WARMUP: usize = 5;
        const FRAMES: usize = 15;
        let Some(mut e) = exclusive_engine() else { return };
        let mut g = new_history();
        let source = add_node(&mut g, "texture.color");
        let mut materials = Vec::new();
        let mut shader_materials = Vec::new();
        let mut outputs = Vec::new();
        let mut render = None;
        let mut merge = None;
        let new_render = |g: &mut History| {
            let r = add_node(g, "texture.render3d");
            param(g, r, "msaa", ParamValue::Int(0));
            r
        };
        for i in 0..OBJECTS {
            let sphere = add_node(&mut g, "geometry.sphere");
            param(&mut g, sphere, "segments", ParamValue::Int(64));
            param(&mut g, sphere, "rings", ParamValue::Int(48));
            let shader = i % 8 == 0;
            let m = add_node(&mut g, if shader { "geometry.shader_material" } else { "geometry.material" });
            link(&mut g, sphere, m, "geometry");
            link(&mut g, source, m, "emission");
            param(&mut g, m, "emission_intensity", ParamValue::Float(1.0));
            if shader {
                // The default code of the node is empty: nothing to compile without one.
                param(&mut g, m, "code", ParamValue::Text("fn material(s: Surface) -> vec4<f32> { return s.couleur * p1; }".into()));
                shader_materials.push(m);
            }
            materials.push(m);
            if i >= OBJECTS - MERGED {
                let slot = (i - (OBJECTS - MERGED)) % 4;
                if slot == 0 {
                    merge = Some(add_node(&mut g, "geometry.merge"));
                }
                let f = merge.unwrap();
                link(&mut g, m, f, ["a", "b", "c", "d"][slot]);
                if slot == 3 {
                    outputs.push(f);
                }
            } else {
                let t = add_node(&mut g, "geometry.transform");
                link(&mut g, m, t, "input");
                param(&mut g, t, "position_x", ParamValue::Float((i % 16) as f32 * 0.5 - 4.0));
                if i % 16 == 0 {
                    let r = new_render(&mut g);
                    outputs.push(r);
                    render = Some(r);
                }
                link(&mut g, t, render.unwrap(), &format!("object{}", i % 16 + 1));
            }
        }
        // The merged geometries are rendered too.
        let r = new_render(&mut g);
        let merges: Vec<_> = outputs.iter().copied().filter(|n| g.graph().node(*n).unwrap().kind == "geometry.merge").collect();
        for (k, f) in merges.iter().enumerate() {
            link(&mut g, *f, r, &format!("object{}", k + 1));
        }
        outputs.push(r);

        e.evaluate(g.graph(), 0.0, &outputs).unwrap();
        for n in materials.iter().chain(&outputs) {
            assert_eq!(e.error(*n), None);
        }
        // Still and changing frames alternate, so that the load of the machine weighs on both.
        let mut times = [Vec::new(), Vec::new()];
        let mut by_kind = [BTreeMap::<String, f64>::new(), BTreeMap::new()];
        for frame in 1..=2 * (WARMUP + FRAMES) {
            let changing = frame % 2;
            if changing == 1 {
                let v = (frame % 50) as f32 / 50.0;
                param(&mut g, source, "color", ParamValue::Color([v, 1.0 - v, 0.5, 1.0]));
                for m in &shader_materials {
                    param(&mut g, *m, "p1", ParamValue::Float(v));
                }
            }
            let start = std::time::Instant::now();
            let report = e.evaluate(g.graph(), frame as f32 / 60.0, &outputs).unwrap();
            let elapsed = start.elapsed().as_secs_f64() * 1000.0;
            e.device().poll(wgpu::PollType::wait_indefinitely()).unwrap();
            if frame > 2 * WARMUP {
                times[changing].push(elapsed);
                for n in &report.recomputed {
                    let kind = g.graph().node(*n).unwrap().kind.clone();
                    *by_kind[changing].entry(kind).or_default() += e.compute_time(*n).unwrap().as_secs_f64() * 1000.0 / FRAMES as f64;
                }
            }
        }
        let [still, changing] = times.map(|mut t| {
            t.sort_by(f64::total_cmp);
            t[t.len() / 2]
        });
        eprintln!("evaluation CPU median: still {still:.2} ms, changing texture {changing:.2} ms");
        eprintln!("by node kind, still: {:.2?}", by_kind[0]);
        eprintln!("by node kind, changing: {:.2?}", by_kind[1]);
        if !crate::headless::adapter_is_software() {
            // Before the fix (release, RTX 4070): 54 ms changing for 15 ms still, the shader
            // material compiling its module and the merges copying the vertices every frame.
            assert!(changing < still * 1.5 + 4.0, "changing {changing:.2} ms, still {still:.2} ms");
        }
    }
}
