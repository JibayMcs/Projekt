//! `geometry.particle_force`: adds a force to the list received on `forces`. The list is applied
//! by `geometry.particles` (see [`crate::particles3d::forces`]).
//!
//! The code of a custom force is checked here, alone, so that its errors have the lines of the
//! editor. While it is invalid, the node is in error and hands over the list with its last valid
//! code: the simulation, and the other forces of the chain, go on.

use std::rc::Rc;

use super::texture_compute::in_user_code;
use crate::fullscreen::shader_guard::{self, Guard};
use crate::particles3d::forces::{CUSTOM_PRELUDE, CustomCode, Force, ForceRecord, KIND_CUSTOM, KIND_FIELD, ParticleForces};
use crate::particles3d::{NOISE_WGSL, PARTICLE_WGSL};
use crate::{Context, OpResult, Operator, Params, operator};

/// Calls the user code as the simulation does.
const CHECK_WGSL: &str = r#"
@group(0) @binding(0) var<storage, read_write> projekt_particles: array<Particle>;
@compute @workgroup_size(64)
fn projekt_check(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= arrayLength(&projekt_particles) { return; }
    projekt_particles[id.x].velocity = force(projekt_particles[id.x]);
}
"#;

/// Compiles the user code alone. Nothing runs on the GPU.
fn check(device: &wgpu::Device, code: &str) -> Result<Rc<CustomCode>, String> {
    let source = format!("{code}\n{PARTICLE_WGSL}{NOISE_WGSL}{CUSTOM_PRELUDE}{CHECK_WGSL}");
    shader_guard::create_module(device, "projekt.particle_force", &source, Guard::default())
        .map_err(|e| in_user_code(&e, code, &projekt_i18n::t!("engine.particles3d.force_contract")))?;
    CustomCode::new(code).map(Rc::new).map_err(|f| {
        let before = &code[..f.offset];
        let line = before.matches('\n').count() + 1;
        let column = before.chars().rev().take_while(|c| *c != '\n').count() + 1;
        let message = projekt_i18n::t!("engine.particles3d.force_forbidden", word = f.word);
        format!("error: {message}\n  ┌─ wgsl:{line}:{column}")
    })
}

/// Unit vector along `v`, or +Y.
pub(super) fn unit(v: [f32; 3]) -> [f32; 3] {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if length > 1e-6 && length.is_finite() { v.map(|c| c / length) } else { [0.0, 1.0, 0.0] }
}

fn record(p: &Params<'_>) -> ForceRecord {
    let kind = p.int("type").clamp(0, 7) as u32;
    ForceRecord {
        kind,
        region: p.int("zone").clamp(0, 3) as u32,
        slot: 0,
        plane: p.int("field_plane").clamp(0, 2) as u32,
        center: [p.float("position_x"), p.float("position_y"), p.float("position_z")],
        strength: p.float("strength"),
        axis: unit(p.vec3("axis")),
        radius: p.float("radius").max(1e-4),
        half_size: p.vec3("zone_size").map(|v| (v / 2.0).max(1e-4)),
        falloff: p.float("falloff").clamp(0.0, 1.0),
        speed: p.float("speed"),
        extent: match kind {
            4 => p.float("noise_scale"),
            KIND_FIELD => p.float("field_width").max(1e-4),
            _ => p.float("core").max(1e-4),
        },
        noise_speed: p.float("noise_speed"),
        encoding: p.int("field_encoding").clamp(0, 3) as u32,
        values: std::array::from_fn(|i| p.float(&format!("p{}", i + 1))),
    }
}

#[derive(Default)]
struct ForceNode {
    /// Code last checked, and its result: checked again only when it changes.
    checked: Option<(String, Result<(), String>)>,
    /// Last code accepted.
    valid: Option<Rc<CustomCode>>,
    info: Option<String>,
    warning: Option<String>,
}

impl Operator for ForceNode {
    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let mut list = ParticleForces::clone(&*ParticleForces::received(ctx, "forces")?);
        let p = ctx.params;
        let record = record(&p);
        let mut error = None;
        let mut code = None;
        if record.kind == KIND_CUSTOM {
            let source = p.text("code");
            if self.checked.as_ref().is_none_or(|(c, _)| *c != source) {
                let result = check(ctx.device, &source).map(|valid| self.valid = Some(valid));
                self.checked = Some((source, result));
            }
            error = self.checked.as_ref().and_then(|(_, r)| r.clone().err());
            code = self.valid.clone();
        }
        let field = (record.kind == KIND_FIELD).then(|| ctx.texture("field").map(|t| t.view.clone())).flatten();
        self.warning = (record.kind == KIND_FIELD && field.is_none()).then(|| projekt_i18n::t!("engine.particles3d.no_field"));
        // Without any code valid so far, the force is left out.
        if record.kind != KIND_CUSTOM || code.is_some() {
            let refused = list.push_force(Force { record, field, code }).err();
            error = error.or(refused);
        }
        self.info = Some(list.info());
        let g = list.into_geometry();
        Ok(match error {
            Some(e) => OpResult::GeometryWithError(g, e),
            None => OpResult::Geometry(g),
        })
    }

    fn info(&self) -> Option<String> {
        self.info.clone()
    }

    fn warning(&self) -> Option<String> {
        self.warning.clone()
    }
}

operator!("geometry.particle_force", ForceNode);

#[cfg(test)]
pub(super) mod tests {
    use super::super::geometry_common::tests::new_history;
    use super::super::geometry_particles::tests::{Record, alive, float, run, still_node};
    use crate::compute::COMPILED;
    use crate::particles3d::forces::{MAX_CUSTOM, MAX_FORCES};
    use crate::tests::*;
    use projekt_graph::{Binding, Command, History, NodeId, ParamValue};

    /// A burst of `count` particles that live long, at rest at `position`, on the first frame.
    pub(crate) fn burst(g: &mut History, position: [f32; 3], count: i32) -> NodeId {
        let n = still_node(g);
        for (p, v) in [("rate", 0.0), ("life", 100.0), ("burst", 1.0), ("speed_random", 0.0)] {
            float(g, n, p, v);
        }
        for (p, v) in ["position_x", "position_y", "position_z"].into_iter().zip(position) {
            float(g, n, p, v);
        }
        param(g, n, "burst_count", ParamValue::Int(count));
        n
    }

    /// A force node linked to the particles `n`.
    fn force(g: &mut History, n: NodeId, kind: i32, settings: &[(&str, f32)]) -> NodeId {
        let f = add_node(g, "geometry.particle_force");
        param(g, f, "type", ParamValue::Int(kind));
        for (p, v) in settings {
            float(g, f, p, *v);
        }
        link(g, f, n, "forces");
        f
    }

    fn code(g: &mut History, f: NodeId, text: &str) {
        param(g, f, "code", ParamValue::Text(text.into()));
    }

    fn length(v: [f32; 3]) -> f32 {
        v.iter().map(|c| c * c).sum::<f32>().sqrt()
    }

    fn near(a: [f32; 3], b: [f32; 3], tolerance: f32) -> bool {
        (0..3).all(|k| (a[k] - b[k]).abs() <= tolerance)
    }

    fn finite(p: &Record) -> bool {
        p.position.iter().chain(&p.velocity).all(|v| v.is_finite())
    }

    /// The particle of a new system after `frames` frames at 60 per second under one force.
    fn after(position: [f32; 3], kind: i32, settings: &[(&str, f32)], frames: u32) -> Option<Record> {
        let mut e = engine()?;
        let mut g = new_history();
        let n = burst(&mut g, position, 1);
        let f = force(&mut g, n, kind, settings);
        run(&mut e, &g, n, 60, 0, frames);
        assert_eq!(e.error(f), None);
        assert_eq!(e.warning(n), None);
        Some(alive(&e, n)[0])
    }

    #[test]
    fn a_point_attracts_or_repels() {
        let Some(p) = after([2.0, 0.0, 0.0], 0, &[("strength", 1.0)], 30) else { return };
        assert!(near(p.position, [2.0 - 0.125, 0.0, 0.0], 5e-3) && near(p.velocity, [-0.5, 0.0, 0.0], 5e-3), "{p:?}");
        let p = after([2.0, 0.0, 0.0], 0, &[("strength", -1.0)], 30).unwrap();
        assert!(near(p.position, [2.125, 0.0, 0.0], 5e-3), "{p:?}");
        // Through the center and back, never further than the start.
        for frames in [200, 400, 600] {
            let p = after([2.0, 0.0, 0.0], 0, &[("strength", 5.0)], frames).unwrap();
            assert!(length(p.position) < 2.1, "{p:?}");
        }
    }

    #[test]
    fn a_line_attracts_across_its_axis_only() {
        let Some(p) = after([2.0, 3.0, 0.0], 1, &[("strength", 1.0)], 30) else { return };
        assert!(near(p.position, [1.875, 3.0, 0.0], 5e-3), "{p:?}");
        // Gravity along the axis is left alone, even with a strong pull.
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let n = burst(&mut g, [0.05, 0.0, 0.0], 1);
        float(&mut g, n, "gravity_y", -2.0);
        force(&mut g, n, 1, &[("strength", 1000.0)]);
        run(&mut e, &g, n, 60, 0, 60);
        let p = alive(&e, n)[0];
        assert!((p.position[1] + 1.0).abs() < 1e-2 && p.position[0].abs() < 0.2, "{p:?}");
    }

    #[test]
    fn a_vortex_turns_around_its_axis() {
        let Some(p) = after([1.0, 0.5, 0.0], 2, &[("strength", 1.0)], 6) else { return };
        assert!(near(p.velocity, [0.0, 0.0, -0.1], 2e-3), "{p:?}");
        let p = after([1.0, 0.5, 0.0], 2, &[("strength", -1.0)], 6).unwrap();
        assert!(near(p.velocity, [0.0, 0.0, 0.1], 2e-3), "{p:?}");
    }

    #[test]
    fn the_wind_carries_up_to_its_speed() {
        let Some(p) = after([0.0; 3], 3, &[("strength", 5.0), ("speed", 2.0)], 180) else { return };
        assert!(near(p.velocity, [0.0, 2.0, 0.0], 1e-2), "{p:?}");
        // The approach follows 1 - exp(-strength t).
        let p = after([0.0; 3], 3, &[("strength", 2.0), ("speed", 1.0)], 30).unwrap();
        assert!((p.velocity[1] - (1.0 - (-1.0f32).exp())).abs() < 0.02, "{p:?}");
        // Without strength it does not even brake.
        let p = after([0.0; 3], 3, &[("strength", 0.0), ("speed", 1.0)], 30).unwrap();
        assert_eq!(p.velocity, [0.0; 3]);
    }

    #[test]
    fn turbulence_moves_each_place_its_own_way() {
        let Some(a) = after([0.3, 0.0, 0.0], 4, &[("strength", 1.0)], 30) else { return };
        let b = after([5.3, 0.0, 0.0], 4, &[("strength", 1.0)], 30).unwrap();
        assert!(length(a.velocity) > 1e-3 && length(b.velocity) > 1e-3, "{a:?} {b:?}");
        assert!(length(a.velocity) < 5.0 && !near(a.velocity, b.velocity, 1e-3), "{a:?} {b:?}");
    }

    #[test]
    fn a_spring_brings_back_to_the_birth_position() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let n = burst(&mut g, [3.0, 0.0, 0.0], 1);
        float(&mut g, n, "speed", 2.0);
        float(&mut g, n, "spread", 0.0);
        force(&mut g, n, 5, &[("strength", 4.0)]);
        // y = v / w sin(w t), with w = 2.
        for k in 0..=240 {
            run(&mut e, &g, n, 60, k, k);
            let p = alive(&e, n)[0];
            assert!(near(p.position, [3.0, (2.0 * k as f32 / 60.0).sin(), 0.0], 1e-2), "frame {k}: {p:?}");
        }
        // The birth positions follow a change of capacity.
        param(&mut g, n, "capacity", ParamValue::Int(500_000));
        run(&mut e, &g, n, 60, 241, 260);
        let p = alive(&e, n)[0];
        assert!(near(p.position, [3.0, (2.0 * 260.0f32 / 60.0).sin(), 0.0], 1e-2), "{p:?}");
    }

    /// A texture of one color as velocity field, 4 wide (so 2.25 high for 64 x 36).
    fn field(rg: [f32; 2], encoding: i32, position: [f32; 3], plane: i32) -> Option<Record> {
        let mut e = engine()?;
        let mut g = new_history();
        let n = burst(&mut g, position, 1);
        let f = force(&mut g, n, 6, &[("strength", 1000.0), ("field_width", 4.0)]);
        param(&mut g, f, "field_encoding", ParamValue::Int(encoding));
        param(&mut g, f, "field_plane", ParamValue::Int(plane));
        run(&mut e, &g, n, 60, 0, 1);
        assert!(e.warning(f).is_some(), "no image linked");
        let t = add_node(&mut g, "texture.shader");
        let text = format!("fn image(uv: vec2<f32>, t: f32) -> vec4<f32> {{ return vec4<f32>({:?}, {:?}, 0.0, 1.0); }}", rg[0], rg[1]);
        param(&mut g, t, "code", ParamValue::Text(text));
        link(&mut g, t, f, "field");
        run(&mut e, &g, n, 60, 2, 12);
        assert_eq!((e.error(t), e.error(f), e.warning(f)), (None, None, None));
        Some(alive(&e, n)[0])
    }

    #[test]
    fn a_velocity_texture_carries_the_particles_in_front_of_it() {
        // uv per second: 4 units wide, 2.25 high, y downwards.
        let Some(p) = field([0.25, 0.4], 3, [0.0, 0.5, 9.0], 0) else { return };
        assert!(near(p.velocity, [1.0, -0.9, 0.0], 0.02), "{p:?}");
        let p = field([0.25, 0.4], 3, [0.0, 9.0, 0.0], 1).unwrap();
        assert!(near(p.velocity, [1.0, 0.0, 0.9], 0.02), "on the ground: {p:?}");
        let p = field([0.25, 0.4], 3, [2.5, 0.0, 0.0], 0).unwrap();
        assert_eq!(p.velocity, [0.0; 3], "beside the image");
        // The same velocity in the other formats.
        let same = [
            (0, [0.5 + 0.25 * (64.0 / 36.0) / 120.0, 0.5 + 0.4 / 120.0]),
            (1, [0.25 * 8.0 * 64.0 / 60.0, 0.4 * 8.0 * 36.0 / 60.0]),
            (2, [0.25 / 60.0, 0.4 / 60.0]),
        ];
        for (encoding, rg) in same {
            let p = field(rg, encoding, [0.0, 0.5, 0.0], 0).unwrap();
            // Half floats around 0.5 hold steps of 0.13 units per second.
            assert!(near(p.velocity, [1.0, -0.9, 0.0], if encoding == 0 { 0.14 } else { 0.02 }), "encoding {encoding}: {p:?}");
        }
    }

    #[test]
    fn the_fluid_and_the_optical_flow_are_velocity_textures() {
        for (kind, port) in [("texture.fluid", "velocity"), ("texture.optical_flow", "flow")] {
            let Some(mut e) = engine() else { return };
            let mut g = new_history();
            let n = burst(&mut g, [0.0; 3], 200);
            param(&mut g, n, "shape", ParamValue::Int(2));
            param(&mut g, n, "shape_size", ParamValue::Vec3([3.0, 2.0, 0.0]));
            let f = force(&mut g, n, 6, &[("strength", 20.0), ("speed", 5.0)]);
            let source = add_node(&mut g, kind);
            if kind == "texture.optical_flow" {
                let noise = add_node(&mut g, "texture.shader");
                let moving = "fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return vec4<f32>(vec3<f32>(0.5 + 0.5 * sin(uv.x * 20.0 - t * 6.0) * cos(uv.y * 14.0)), 1.0); }";
                param(&mut g, noise, "code", ParamValue::Text(moving.into()));
                link(&mut g, noise, source, "input");
            }
            g.apply(Command::Connect { from: (source, port.into()), to: (f, "field".into()) }).unwrap();
            run(&mut e, &g, n, 60, 0, 40);
            assert_eq!((e.error(source), e.error(f), e.warning(f)), (None, None, None), "{kind}");
            let all = alive(&e, n);
            assert!(all.iter().all(finite), "{kind}");
            let moved = all.iter().filter(|p| length(p.velocity) > 1e-3).count();
            assert!(moved > 20, "{kind}: {moved} moved");
        }
    }

    #[test]
    fn a_region_limits_a_force_and_the_falloff_softens_its_edge() {
        let wind = |region: i32, falloff: f32, position: [f32; 3]| {
            let mut e = engine()?;
            let mut g = new_history();
            let n = burst(&mut g, position, 1);
            let f = force(&mut g, n, 7, &[("strength", 1.0), ("radius", 2.0), ("falloff", falloff)]);
            code(&mut g, f, "fn force(p: Particle) -> vec3<f32> { return vec3<f32>(0.0, 0.0, 1.0); }");
            param(&mut g, f, "zone", ParamValue::Int(region));
            param(&mut g, f, "zone_size", ParamValue::Vec3([2.0, 4.0, 6.0]));
            run(&mut e, &g, n, 60, 0, 1);
            Some(alive(&e, n)[0].velocity[2] * 60.0)
        };
        let Some(everywhere) = wind(0, 1.0, [500.0, 0.0, 0.0]) else { return };
        assert!((everywhere - 1.0).abs() < 1e-3);
        for (region, position, inside) in [
            (1, [1.9, 0.0, 0.0], true),
            (1, [0.0, 2.1, 0.0], false),
            (2, [0.0, 50.0, 1.9], true),
            (2, [0.0, 50.0, 2.1], false),
            (3, [0.9, 1.9, 2.9], true),
            (3, [1.1, 0.0, 0.0], false),
        ] {
            let w = wind(region, 0.0, position).unwrap();
            assert!((w - f32::from(u8::from(inside))).abs() < 1e-3, "region {region} at {position:?}: {w}");
        }
        // Half way through the fade: half of the strength.
        let half = wind(1, 0.5, [1.5, 0.0, 0.0]).unwrap();
        assert!((half - 0.5).abs() < 1e-2, "{half}");
    }

    #[test]
    fn forces_add_up_along_the_chain_and_a_channel_modulates_them() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let n = burst(&mut g, [2.0, 0.0, 0.0], 1);
        let last = force(&mut g, n, 0, &[("strength", 1.0)]);
        let first = add_node(&mut g, "geometry.particle_force");
        param(&mut g, first, "type", ParamValue::Int(7));
        code(&mut g, first, "fn force(p: Particle) -> vec3<f32> { return vec3<f32>(0.0, p1, 0.0); }");
        float(&mut g, first, "strength", 0.0);
        float(&mut g, first, "p1", 1.0);
        link(&mut g, first, last, "forces");
        let kick = add_node(&mut g, "channels.constant");
        param(&mut g, kick, "channels", ParamValue::Text("kick = 0".into()));
        g.apply(Command::BindParam { node: first, param: "strength".into(), binding: Binding::new(kick, "kick") }).unwrap();
        run(&mut e, &g, n, 60, 0, 6);
        assert!(near(alive(&e, n)[0].velocity, [-0.1, 0.0, 0.0], 2e-3));
        let compiled = COMPILED.get();
        param(&mut g, kick, "channels", ParamValue::Text("kick = 3".into()));
        run(&mut e, &g, n, 60, 7, 12);
        let p = alive(&e, n)[0];
        assert!(near(p.velocity, [-0.2, 0.3, 0.0], 4e-3), "{p:?}");
        assert_eq!(COMPILED.get(), compiled, "a modulation compiles nothing");
        assert!(e.info(last).is_some_and(|i| i.contains('2')), "{:?}", e.info(last));
    }

    #[test]
    fn settings_and_kinds_neither_compile_nor_empty_the_system() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let n = burst(&mut g, [1.0, 0.0, 0.0], 50);
        let f = force(&mut g, n, 0, &[]);
        let wall = add_node(&mut g, "geometry.particle_collider");
        float(&mut g, wall, "position_y", -5.0);
        link(&mut g, wall, f, "forces");
        run(&mut e, &g, n, 60, 0, 1);
        let ids = |e: &crate::Engine| alive(e, n).iter().map(|p| p.id).collect::<Vec<_>>();
        let born = ids(&e);
        assert_eq!(born.len(), 50);
        let compiled = COMPILED.get();
        for kind in 0..7 {
            param(&mut g, f, "type", ParamValue::Int(kind));
            float(&mut g, f, "strength", 1.0 + kind as f32);
            param(&mut g, f, "zone", ParamValue::Int(kind % 4));
            param(&mut g, wall, "type", ParamValue::Int(kind % 3));
            run(&mut e, &g, n, 60, 2 + kind as u32, 2 + kind as u32);
            assert_eq!(ids(&e), born, "kind {kind}");
        }
        assert_eq!(COMPILED.get(), compiled);
        // The code is compiled, once, and its values are not.
        param(&mut g, f, "type", ParamValue::Int(7));
        run(&mut e, &g, n, 60, 9, 9);
        assert_eq!((ids(&e), COMPILED.get()), (born.clone(), compiled + 1));
        float(&mut g, f, "p1", 3.0);
        run(&mut e, &g, n, 60, 10, 12);
        assert_eq!((ids(&e), COMPILED.get()), (born, compiled + 1));
    }

    #[test]
    fn an_invalid_code_shows_its_line_and_the_simulation_goes_on() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let n = burst(&mut g, [0.0; 3], 1);
        let f = force(&mut g, n, 7, &[("strength", 1.0)]);
        let upstream = add_node(&mut g, "geometry.particle_force");
        param(&mut g, upstream, "type", ParamValue::Int(3));
        float(&mut g, upstream, "strength", 0.0);
        link(&mut g, upstream, f, "forces");
        // Invalid from the start: the rest of the chain works.
        code(&mut g, f, "fn force(p: Particle) -> vec3<f32> {\n    return unknown;\n}");
        float(&mut g, upstream, "strength", 1000.0);
        run(&mut e, &g, n, 60, 0, 5);
        let message = e.error(f).expect("error on the force").to_string();
        assert!(message.contains("unknown") && message.contains("wgsl:2:"), "{message}");
        assert!(near(alive(&e, n)[0].velocity, [0.0, 1.0, 0.0], 0.02));

        code(&mut g, f, "fn force(p: Particle) -> vec3<f32> { return vec3<f32>(10.0, 0.0, 0.0); }");
        float(&mut g, upstream, "strength", 0.0);
        run(&mut e, &g, n, 60, 6, 11);
        assert_eq!(e.error(f), None);
        let before = alive(&e, n)[0];
        assert!((before.velocity[0] - 1.0).abs() < 1e-2, "{before:?}");
        // Broken again: the last valid code still pushes, the upstream force still changes.
        code(&mut g, f, "fn force(p: Particle) -> vec3<f32> {\n    let a = 1.0;\n    return a + missing;\n}");
        float(&mut g, upstream, "strength", 1000.0);
        float(&mut g, upstream, "speed", -1.0);
        run(&mut e, &g, n, 60, 12, 17);
        assert!(e.error(f).is_some_and(|m| m.contains("wgsl:3:")), "{:?}", e.error(f));
        let p = alive(&e, n)[0];
        assert_eq!(p.id, before.id);
        assert!(p.age > before.age && near(p.velocity, [0.0, -1.0, 0.0], 0.05), "{p:?}");

        // Contract, unclosed brace and forbidden words: a line of the code each time.
        for (text, expected) in [
            // A wrong type is located on the function.
            ("// note\nfn force(p: Particle) -> vec3<f32> { return p.age; }", ":2:1"),
            ("fn other() {}\n// end", "wgsl:2:"),
            ("fn force(p: Particle) -> vec3<f32> {\n    return p.position;", "wgsl:2:"),
            ("fn force(p: Particle) -> vec3<f32> { return p.position; }\nvar<workgroup> w: u32;", "wgsl:2:5"),
        ] {
            code(&mut g, f, text);
            run(&mut e, &g, n, 60, 18, 18);
            assert!(e.error(f).is_some_and(|m| m.contains(expected)), "{text}: {:?}", e.error(f));
        }
    }

    #[test]
    fn an_endless_loop_is_cut_and_the_engine_loops_are_not() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let n = burst(&mut g, [0.0, 1.0, 0.0], 3);
        // The wind and the floor come after the endless force.
        let wind = force(&mut g, n, 3, &[("strength", 1000.0), ("speed", -1.0)]);
        let floor = add_node(&mut g, "geometry.particle_collider");
        float(&mut g, floor, "bounce", 0.0);
        link(&mut g, floor, wind, "forces");
        let f = add_node(&mut g, "geometry.particle_force");
        param(&mut g, f, "type", ParamValue::Int(7));
        code(&mut g, f, "fn force(p: Particle) -> vec3<f32> { var x = p.position; loop { x = x * 1.01 + 1.0; if x.x < -1.0 { break; } } return x * 0.0; }");
        link(&mut g, f, floor, "forces");
        run(&mut e, &g, n, 60, 0, 90);
        for p in alive(&e, n) {
            assert!(finite(&p) && p.position[1].abs() < 1e-3, "on the floor: {p:?}");
        }
        assert_eq!(e.error(f), None);
        assert!(e.warning(n).is_some_and(|w| w.contains("2048")), "{:?}", e.warning(n));
    }

    #[test]
    fn several_codes_with_the_same_names_live_together() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let n = burst(&mut g, [0.0; 3], 1);
        let mut next = n;
        for k in 0..=MAX_CUSTOM {
            let f = add_node(&mut g, "geometry.particle_force");
            param(&mut g, f, "type", ParamValue::Int(7));
            float(&mut g, f, "strength", 1.0);
            code(&mut g, f, &format!("const amount = {}.0;\nfn pcg2(emit: f32) -> f32 {{ return emit * amount; }}\nfn force(p: Particle) -> vec3<f32> {{ return vec3<f32>(pcg2(1.0), noise(p.position).x * random(p.id) * 0.0, 0.0); }}", 10i32.pow(k as u32)));
            link(&mut g, f, next, "forces");
            next = f;
        }
        run(&mut e, &g, n, 60, 0, 60);
        // The codes are taken from the end of the chain: the one closest to the particles is too many.
        assert_eq!(e.warning(n), None);
        let p = alive(&e, n)[0];
        assert!((p.velocity[0] - 11110.0).abs() < 5.0, "{p:?}");
    }

    #[test]
    fn a_force_too_many_is_refused_and_the_others_stay() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let n = burst(&mut g, [2.0, 0.0, 0.0], 1);
        let nodes: Vec<NodeId> = (0..=MAX_FORCES)
            .map(|k| {
                let f = add_node(&mut g, "geometry.particle_force");
                float(&mut g, f, "strength", 0.1 * (k < MAX_FORCES) as u8 as f32 + 0.0);
                f
            })
            .collect();
        for pair in nodes.windows(2) {
            link(&mut g, pair[0], pair[1], "forces");
        }
        link(&mut g, nodes[MAX_FORCES], n, "forces");
        run(&mut e, &g, n, 60, 0, 30);
        assert!(e.error(nodes[MAX_FORCES]).is_some() && e.error(nodes[MAX_FORCES - 1]).is_none());
        let p = alive(&e, n)[0];
        assert!((p.velocity[0] + 0.1 * MAX_FORCES as f32 / 2.0).abs() < 0.02, "{p:?}");
        // Something else than a list of forces.
        let cube = add_node(&mut g, "geometry.cube");
        unlink(&mut g, nodes[MAX_FORCES], n, "forces");
        link(&mut g, cube, n, "forces");
        run(&mut e, &g, n, 60, 31, 31);
        assert!(e.error(n).is_some_and(|m| m.contains("forces")), "{:?}", e.error(n));
    }

    /// The strongest settings with frames of one second: bounded, never NaN.
    #[test]
    fn extreme_forces_and_long_frames_stay_finite() {
        for strength in [1000.0, -1000.0] {
            for drag in [0.0, 5.0] {
                let Some(mut e) = engine() else { return };
                let mut g = new_history();
                let n = burst(&mut g, [0.0; 3], 300);
                param(&mut g, n, "shape", ParamValue::Int(1));
                float(&mut g, n, "speed", 50.0);
                float(&mut g, n, "drag", drag);
                let mut next = n;
                for kind in [0, 1, 2, 3, 4, 5, 5, 0, 7] {
                    let f = add_node(&mut g, "geometry.particle_force");
                    param(&mut g, f, "type", ParamValue::Int(kind));
                    for (p, v) in [("strength", strength), ("core", 0.001), ("speed", 1000.0)] {
                        float(&mut g, f, p, v);
                    }
                    // Infinite at the center, NaN next to it.
                    code(&mut g, f, "fn force(p: Particle) -> vec3<f32> { let z = p.position.x - p.position.x; return vec3<f32>(1.0 / z, sqrt(z - 1.0), 1e38); }");
                    link(&mut g, f, next, "forces");
                    next = f;
                }
                let floor = add_node(&mut g, "geometry.particle_collider");
                link(&mut g, floor, next, "forces");
                for k in 0..12 {
                    e.evaluate(g.graph(), k as f32, &[n]).unwrap();
                }
                let all = alive(&e, n);
                assert_eq!(all.len(), 300, "strength {strength}, drag {drag}: none is lost");
                assert!(all.iter().all(finite), "strength {strength}, drag {drag}");
            }
        }
        // The pulls alone, each and together: no energy out of nowhere.
        for kinds in [&[5][..], &[0], &[1], &[5, 5, 5, 0, 1]] {
            for drag in [0.0, 1.0, 8.0] {
                let Some(mut e) = engine() else { return };
                let mut g = new_history();
                let n = burst(&mut g, [1.0, 0.0, 0.0], 1);
                float(&mut g, n, "drag", drag);
                float(&mut g, n, "speed", 3.0);
                let mut next = n;
                for kind in kinds {
                    let f = add_node(&mut g, "geometry.particle_force");
                    param(&mut g, f, "type", ParamValue::Int(*kind));
                    float(&mut g, f, "strength", 1000.0);
                    param(&mut g, f, "axis", ParamValue::Vec3([0.3, 0.2, 1.0]));
                    link(&mut g, f, next, "forces");
                    next = f;
                }
                for k in 0..40 {
                    e.evaluate(g.graph(), k as f32, &[n]).unwrap();
                }
                let p = *alive(&e, n).first().unwrap_or_else(|| panic!("{kinds:?}, drag {drag}: lost"));
                assert!(length(p.position) < 200.0 && length(p.velocity) < 200.0, "{kinds:?}, drag {drag}: {p:?}");
            }
        }
    }

    /// GPU cost of a million living particles under a chain of common effects.
    #[test]
    fn cost_of_forces_and_colliders() {
        let Some(mut e) = exclusive_engine() else { return };
        if !e.gpu_timing_available() {
            eprintln!("GPU timestamps not available: cost not measured");
            return;
        }
        let mut g = new_history();
        let n = burst(&mut g, [0.0; 3], 1_000_000);
        param(&mut g, n, "capacity", ParamValue::Int(1_000_000));
        param(&mut g, n, "shape", ParamValue::Int(1));
        let mut next = n;
        for (kind, id) in [(0, "force"), (2, "force"), (3, "force"), (4, "force"), (0, "collider"), (2, "collider")] {
            let f = add_node(&mut g, &format!("geometry.particle_{id}"));
            param(&mut g, f, "type", ParamValue::Int(kind));
            link(&mut g, f, next, "forces");
            next = f;
        }
        for k in 0..60 {
            e.evaluate(g.graph(), k as f32 / 60.0, &[n]).unwrap();
            let _ = e.device().poll(wgpu::PollType::wait_indefinitely());
        }
        assert_eq!(e.error(n), None);
        let cost = e.gpu_cost(n).expect("simulation cost");
        eprintln!("1M particles, 4 forces, 2 colliders: simulation {cost:?}");
        if !crate::headless::adapter_is_software() {
            assert!(cost < std::time::Duration::from_millis(12), "simulation too slow: {cost:?}");
        }
    }
}
