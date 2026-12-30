//! `geometry.particles`: particles simulated on the GPU, born on the `emitter` geometry or on a
//! simple shape. The simulation is in [`crate::particles3d`], the rendering in
//! `texture.render3d`. See docs/dev/td/particules-3d.md.

use std::rc::Rc;

use super::geometry_common::{GeometryNode, Producer};
use crate::geometry::{Geometry, trs_matrix};
use crate::particles3d::forces::{MAX_FIELDS, Packed, ParticleForces, forces_wgsl};
use crate::particles3d::{
    EXTENSION_BINDING, Extension, NO_EXTENSION, ParticleCloud, ParticleMaps, ParticleMesh, ParticleStyle, Settings, Shape, Simulation, birth_rate,
    copy_records,
};
use crate::{Context, Params, operator};

/// Instances of the `instance` geometry at most.
const MAX_MESH_COPIES: usize = 1024;

fn settings(p: &Params<'_>) -> Settings {
    let d = p.vec3("direction");
    let length = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    let share = |id: &str| p.float(id).clamp(0.0, 1.0);
    Settings {
        capacity: p.int("capacity").max(1) as u32,
        rate: birth_rate(p.float("rate")),
        life: p.float("life").max(0.001),
        life_random: share("life_random"),
        seed: p.int("seed") as u32,
        direction: if length > 1e-6 { d.map(|v| v / length) } else { [0.0, 1.0, 0.0] },
        spread: p.float("spread").clamp(0.0, 180.0),
        speed: p.float("speed"),
        speed_random: share("speed_random"),
        normal_speed: p.float("normal_speed"),
        gravity: [p.float("gravity_x"), p.float("gravity_y"), p.float("gravity_z")],
        drag: p.float("drag").max(0.0),
        noise_strength: p.float("noise_strength"),
        noise_scale: p.float("noise_scale"),
        noise_speed: p.float("noise_speed"),
        color: p.color("color"),
        inherit: share("inherit_color"),
        size: p.float("size").max(0.0),
        size_random: share("size_random"),
    }
}

fn style(p: &Params<'_>) -> ParticleStyle {
    ParticleStyle {
        sprite: p.int("render") == 1,
        additive: p.int("blend") == 0,
        intensity: p.float("intensity").max(0.0),
        size_end: p.float("size_end").max(0.0),
        fade_in: p.float("fade_in").clamp(0.0, 1.0),
        fade_out: p.float("fade_out").clamp(0.0, 1.0),
        softness: p.float("softness").clamp(0.0, 1.0),
        color_start: p.color("color_start"),
        color_end: p.color("color_end"),
        size_start: p.float("size_start").max(0.0),
        stretch: p.float("stretch").max(0.0),
        oriented: p.int("orient") == 0,
        sorted: p.bool("sort"),
    }
}

/// The forces and colliders of the `forces` input, as given to the simulation.
#[derive(Default)]
struct Effects {
    /// The list `packed` was made from.
    list: Option<Rc<ParticleForces>>,
    packed: Option<Packed>,
    buffer: Option<wgpu::Buffer>,
    /// The fixed part of the shader.
    wgsl: String,
}

impl Effects {
    fn set(&mut self, ctx: &Context<'_>, list: Rc<ParticleForces>) {
        if self.list.as_ref().is_some_and(|l| Rc::ptr_eq(l, &list)) {
            return;
        }
        self.packed = (!list.is_empty()).then(|| list.pack());
        self.list = Some(list);
        let Some(packed) = &mut self.packed else { return };
        packed.fields.resize_with(MAX_FIELDS, || ctx.view_or_empty(""));
        if self.wgsl.is_empty() {
            self.wgsl = forces_wgsl(EXTENSION_BINDING);
        }
        let buffer = self.buffer.get_or_insert_with(|| {
            ctx.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("projekt.particles.effects"),
                size: packed.bytes.len() as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        ctx.queue.write_buffer(buffer, 0, &packed.bytes);
    }
}

#[derive(Default)]
struct ParticlesNode {
    simulation: Simulation,
    effects: Effects,
    cloud: Option<Rc<ParticleCloud>>,
    /// Bumped with each new cloud.
    revision: u64,
    /// The burst parameter was above its threshold at the last evaluation.
    burst_held: bool,
    /// Births the capacity cannot hold until their end.
    needed: Option<u64>,
    /// The mesh of the particles, with the buffer made from its instances.
    mesh: Option<ParticleMesh>,
}

impl ParticlesNode {
    fn maps(&mut self, ctx: &Context<'_>) -> Result<ParticleMaps, String> {
        if ctx.input("instance").is_some() {
            // As received: its deformers run in the vertex shader of the render.
            let g = ctx.geometry_deferred("instance").ok_or_else(|| projekt_i18n::t!("engine.geometry.input_without_geometry"))?;
            if g.mesh.triangle_count() == 0 || g.instances.is_empty() {
                return Err(projekt_i18n::t!("engine.particles3d.instance_without_triangles"));
            }
            if g.instance_count() > MAX_MESH_COPIES {
                return Err(projekt_i18n::t!("engine.particles3d.too_many_mesh_copies", count = g.instance_count(), max = MAX_MESH_COPIES));
            }
            if self.mesh.as_ref().is_none_or(|m| !Rc::ptr_eq(&m.geometry, g)) {
                use wgpu::util::DeviceExt;
                let copies = ctx.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("projekt.particles.mesh_copies"),
                    contents: bytemuck::cast_slice(&copy_records(&g.instances)),
                    usage: wgpu::BufferUsages::STORAGE,
                });
                let radius = g.bounding_sphere().map_or(0.0, |(c, r)| (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt() + r);
                self.mesh = Some(ParticleMesh { geometry: g.clone(), copies, radius });
            }
        } else {
            self.mesh = None;
        }
        let view = |port: &str| ctx.texture(port).map(|t| t.view.clone());
        Ok(ParticleMaps { gradient: view("gradient"), sprite: view("sprite"), mesh: self.mesh.clone() })
    }
}

impl Producer for ParticlesNode {
    const INPUTS: &'static [&'static str] = &["emitter", "forces", "instance"];

    fn update(&mut self, ctx: &mut Context<'_>) -> Result<(), String> {
        let s = settings(&ctx.params);
        let p = ctx.params;
        if ctx.input("emitter").is_some() {
            let g = ctx.geometry("emitter").ok_or_else(|| projekt_i18n::t!("engine.geometry.input_without_geometry"))?;
            self.simulation.emitter.set_geometry(ctx, g, p.int("emit_from") == 1)?;
        } else {
            let shape = match p.int("shape") {
                0 => Shape::Point,
                2 => Shape::Box,
                3 => Shape::Disc,
                _ => Shape::Sphere,
            };
            let position = [p.float("position_x"), p.float("position_y"), p.float("position_z")];
            let matrix = trs_matrix(position, [0.0; 3], p.vec3("shape_size"));
            self.simulation.emitter.set_shape(ctx, shape, p.bool("shape_fill"), &matrix);
        }

        let list = ParticleForces::received(ctx, "forces")?;
        self.effects.set(ctx, list);

        let held = p.float("burst") >= 0.5;
        let fired = held && !self.burst_held;
        self.burst_held = held;
        if p.bool("reset") {
            self.simulation.restart();
        } else {
            let burst = if fired { p.int("burst_count").max(0) as u32 } else { 0 };
            match (&self.effects.packed, &self.effects.buffer) {
                (Some(packed), Some(buffer)) => {
                    let extension = Extension {
                        key: "forces",
                        wgsl: &self.effects.wgsl,
                        custom: &packed.custom,
                        buffers: &[buffer],
                        textures: &packed.fields,
                    };
                    self.simulation.advance(ctx, &s, burst, &extension)?;
                }
                _ => self.simulation.advance(ctx, &s, burst, &NO_EXTENSION)?,
            }
        }
        // Mean life: the draw removes up to `life_random` of it.
        let needed = f64::from(s.rate) * f64::from(s.life) * (1.0 - f64::from(s.life_random) / 2.0);
        self.needed = (needed > f64::from(s.capacity) * 1.01).then_some(needed.ceil() as u64);
        let maps = self.maps(ctx)?;
        self.cloud = self.simulation.cloud(&s, style(&p), maps).map(Rc::new);
        self.revision += 1;
        Ok(())
    }

    fn produce(&mut self, _ctx: &Context<'_>) -> Result<Geometry, String> {
        // Held at zero since the start: an empty geometry.
        Ok(match &self.cloud {
            Some(cloud) => Geometry::from_particles(cloud.clone()),
            None => Geometry::with_instances(Rc::new(crate::geometry::Mesh::new(Vec::new(), Vec::new())), Vec::new()),
        })
    }

    fn key(&self, _ctx: &Context<'_>) -> u64 {
        self.revision
    }

    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn warning(&self) -> Option<String> {
        let small = self.needed.map(|needed| projekt_i18n::t!("engine.particles3d.capacity_too_small", needed = needed));
        self.simulation.warning().or(small)
    }

    fn gpu_bytes(&self) -> u64 {
        let effects = self.effects.buffer.as_ref().map_or(0, |b| b.size());
        let copies = self.mesh.as_ref().map_or(0, |m| m.copies.size());
        self.simulation.bytes() + effects + copies
    }
}

operator!("geometry.particles", GeometryNode<ParticlesNode>);

#[cfg(test)]
pub(super) mod tests {
    use std::time::Duration;

    use super::super::geometry_common::tests::{new_history, preview_drawn};
    use super::*;
    use crate::Engine;
    use crate::geometry::transform_point;
    use crate::particles3d::PARTICLE_BYTES;
    use crate::tests::*;
    use projekt_graph::{Command, History, NodeId, ParamValue, PortType};

    #[repr(C)]
    #[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
    pub(crate) struct Record {
        pub position: [f32; 3],
        pub age: f32,
        pub velocity: [f32; 3],
        pub life: f32,
        pub color: [u32; 2],
        pub size: f32,
        pub id: u32,
    }

    impl Record {
        fn color(&self) -> [f32; 4] {
            let half = |v: u32| crate::f16_to_f32(v as u16);
            [half(self.color[0]), half(self.color[0] >> 16), half(self.color[1]), half(self.color[1] >> 16)]
        }
    }

    fn read(e: &Engine, cloud: &ParticleCloud) -> Vec<Record> {
        let size = u64::from(cloud.count) * PARTICLE_BYTES;
        if size == 0 {
            return Vec::new();
        }
        let copy = e.device().create_buffer(&wgpu::BufferDescriptor {
            label: Some("test.particles"),
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = e.device().create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(&cloud.buffer, 0, &copy, 0, size);
        e.queue().submit(Some(encoder.finish()));
        copy.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        e.device().poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let data = copy.slice(..).get_mapped_range().unwrap();
        bytemuck::cast_slice(&data).to_vec()
    }

    /// The living particles of a node, in birth order.
    pub(crate) fn alive(e: &Engine, n: NodeId) -> Vec<Record> {
        assert_eq!(e.error(n), None);
        let cloud = e.geometry(n).unwrap().particles.clone().expect("particles");
        let mut all: Vec<Record> = read(e, &cloud).into_iter().filter(|p| p.age < p.life).collect();
        all.sort_by_key(|p| p.id);
        all
    }

    pub(crate) fn float(g: &mut History, n: NodeId, p: &str, v: f32) {
        param(g, n, p, ParamValue::Float(v));
    }

    /// 100 births per second at the origin, one second each, without any force nor draw.
    pub(crate) fn still_node(g: &mut History) -> NodeId {
        let n = add_node(g, "geometry.particles");
        for (p, v) in [
            ("rate", 100.0),
            ("life", 1.0),
            ("life_random", 0.0),
            ("speed", 0.0),
            ("gravity_y", 0.0),
            ("drag", 0.0),
            ("noise_strength", 0.0),
            ("size_random", 0.0),
        ] {
            float(g, n, p, v);
        }
        param(g, n, "shape", ParamValue::Int(0));
        param(g, n, "color", ParamValue::Color([1.0; 4]));
        n
    }

    /// Evaluates the frames `from..=to` at `rate` frames per second.
    pub(crate) fn run(e: &mut Engine, g: &History, n: NodeId, rate: u32, from: u32, to: u32) {
        for k in from..=to {
            e.evaluate(g.graph(), k as f32 / rate as f32, &[n]).unwrap();
        }
    }

    #[test]
    fn particles_are_born_at_the_rate_and_die_at_the_end_of_their_life() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let n = still_node(&mut g);
        run(&mut e, &g, n, 60, 0, 30);
        let half = alive(&e, n);
        assert_eq!(half.len(), 50, "0.5 s at 100 per second");
        assert!(half.iter().enumerate().all(|(i, p)| p.id == i as u32), "numbered in birth order");
        // The k-th is born at (k + 1) / rate, inside a frame or not.
        for p in &half {
            let age = 0.5 - (p.id + 1) as f32 / 100.0;
            assert!((p.age - age).abs() < 1e-4, "{p:?}, expected {age}");
        }
        run(&mut e, &g, n, 60, 31, 180);
        let later = alive(&e, n);
        assert!((99..=101).contains(&later.len()), "{}", later.len());
        assert!(later[0].id >= 199, "the first ones are dead: {:?}", later[0]);
        // No more births: everything dies, and nothing is left to draw.
        float(&mut g, n, "rate", 0.0);
        run(&mut e, &g, n, 60, 181, 260);
        assert_eq!(e.geometry(n).unwrap().particles.as_ref().unwrap().count, 0);
        assert!(preview_drawn(&e, n) || e.read_rgba8(n).is_ok(), "an empty cloud has a preview");
    }

    #[test]
    fn the_memory_of_the_particles_grows_with_their_capacity() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let n = still_node(&mut g);
        param(&mut g, n, "capacity", ParamValue::Int(1000));
        run(&mut e, &g, n, 60, 0, 1);
        let small = node_gpu_bytes(&e, n);
        param(&mut g, n, "capacity", ParamValue::Int(100_000));
        run(&mut e, &g, n, 60, 2, 3);
        let large = node_gpu_bytes(&e, n);
        assert!(small > 0 && large > small, "{small} then {large}");
    }

    #[test]
    fn the_simulation_is_the_same_at_any_frame_rate() {
        let Some(mut first) = engine() else { return };
        let mut g = new_history();
        let n = add_node(&mut g, "geometry.particles");
        // Every force but the noise, which is only sampled once per step.
        for (p, v) in [("rate", 777.0), ("noise_strength", 0.0), ("drag", 0.8), ("life", 1.2)] {
            float(&mut g, n, p, v);
        }
        run(&mut first, &g, n, 60, 0, 120);
        let reference = alive(&first, n);
        assert!(reference.len() > 500);
        for rate in [10, 24, 30, 144] {
            let Some(mut e) = engine() else { return };
            run(&mut e, &g, n, rate, 0, 2 * rate);
            let other = alive(&e, n);
            // Those at the very edge of their life may differ by rounding.
            assert!(other.len().abs_diff(reference.len()) <= 2, "{} and {} at {rate} fps", other.len(), reference.len());
            assert_eq!(other.last().unwrap().id, reference.last().unwrap().id, "births at {rate} fps");
            for p in &other {
                let Ok(i) = reference.binary_search_by_key(&p.id, |r| r.id) else { continue };
                let r = &reference[i];
                assert!((0..3).all(|k| (p.position[k] - r.position[k]).abs() < 2e-3), "{rate} fps: {p:?} and {r:?}");
                assert_eq!((p.life, p.color, p.size), (r.life, r.color, r.size));
            }
        }
    }

    #[test]
    fn two_runs_give_the_same_bytes_and_the_seed_changes_them() {
        let mut runs = Vec::new();
        for seed in [3, 3, 4] {
            let Some(mut e) = engine() else { return };
            let mut g = new_history();
            let n = add_node(&mut g, "geometry.particles");
            param(&mut g, n, "seed", ParamValue::Int(seed));
            run(&mut e, &g, n, 30, 0, 45);
            runs.push(alive(&e, n));
        }
        assert!(runs[0].len() > 10_000);
        assert!(runs[0] == runs[1], "same seed, same particles");
        assert!(runs[0] != runs[2], "another seed, other particles");
    }

    #[test]
    fn extreme_settings_stay_finite() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let n = add_node(&mut g, "geometry.particles");
        for (p, v) in [("rate", 2_000_000.0), ("speed", 100.0), ("drag", 50.0), ("noise_strength", 100.0), ("noise_scale", 100.0), ("size", 0.0)] {
            float(&mut g, n, p, v);
        }
        param(&mut g, n, "direction", ParamValue::Vec3([0.0; 3]));
        param(&mut g, n, "shape_size", ParamValue::Vec3([0.0; 3]));
        for shape in 0..4 {
            param(&mut g, n, "shape", ParamValue::Int(shape));
            for k in 0..4 {
                e.evaluate(g.graph(), (shape * 4 + k) as f32, &[n]).unwrap();
            }
        }
        let all = alive(&e, n);
        assert!(!all.is_empty());
        assert!(all.iter().all(|p| p.position.iter().chain(&p.velocity).all(|v| v.is_finite())));
    }

    #[test]
    fn a_burst_fires_once_per_rising_edge() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let n = still_node(&mut g);
        float(&mut g, n, "rate", 0.0);
        param(&mut g, n, "burst_count", ParamValue::Int(300));
        run(&mut e, &g, n, 60, 0, 1);
        assert_eq!(alive(&e, n).len(), 0);
        for (k, burst, expected) in [(2, 1.0, 300), (3, 1.0, 300), (4, 0.0, 300), (5, 0.8, 600)] {
            float(&mut g, n, "burst", burst);
            run(&mut e, &g, n, 60, k, k);
            assert_eq!(alive(&e, n).len(), expected, "frame {k}");
        }
    }

    #[test]
    fn a_full_ring_recycles_the_oldest_and_says_so() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let n = still_node(&mut g);
        param(&mut g, n, "capacity", ParamValue::Int(30));
        run(&mut e, &g, n, 60, 0, 60);
        let ids: Vec<u32> = alive(&e, n).iter().map(|p| p.id).collect();
        assert_eq!(ids, (70..100).collect::<Vec<_>>(), "the last 30 births");
        assert!(e.warning(n).is_some_and(|w| w.contains("100")), "{:?}", e.warning(n));
        // A larger ring keeps them and goes on.
        param(&mut g, n, "capacity", ParamValue::Int(5000));
        run(&mut e, &g, n, 60, 61, 66);
        let ids: Vec<u32> = alive(&e, n).iter().map(|p| p.id).collect();
        assert_eq!(ids, (70..110).collect::<Vec<_>>());
        assert_eq!(e.warning(n), None);
        // More births in a step than slots: the last ones.
        param(&mut g, n, "capacity", ParamValue::Int(8));
        param(&mut g, n, "burst_count", ParamValue::Int(1000));
        float(&mut g, n, "burst", 1.0);
        run(&mut e, &g, n, 60, 67, 67);
        assert_eq!(alive(&e, n).len(), 8);
    }

    #[test]
    fn reset_holds_the_simulation_empty_then_starts_it_over() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let n = still_node(&mut g);
        param(&mut g, n, "shape", ParamValue::Int(1));
        run(&mut e, &g, n, 60, 0, 30);
        let first = alive(&e, n);
        param(&mut g, n, "reset", ParamValue::Bool(true));
        run(&mut e, &g, n, 60, 31, 32);
        assert_eq!(alive(&e, n).len(), 0);
        param(&mut g, n, "reset", ParamValue::Bool(false));
        run(&mut e, &g, n, 60, 33, 62);
        let again = alive(&e, n);
        assert_eq!(again.len(), first.len());
        for (a, b) in first.iter().zip(&again) {
            assert_eq!((a.id, a.position), (b.id, b.position));
        }
    }

    #[test]
    fn the_shapes_hold_their_particles() {
        for (shape, fill) in [(1, true), (1, false), (2, true), (2, false), (3, true), (3, false)] {
            let Some(mut e) = engine() else { return };
            let mut g = new_history();
            let n = still_node(&mut g);
            float(&mut g, n, "rate", 5000.0);
            param(&mut g, n, "shape", ParamValue::Int(shape));
            param(&mut g, n, "shape_fill", ParamValue::Bool(fill));
            param(&mut g, n, "shape_size", ParamValue::Vec3([2.0, 4.0, 6.0]));
            float(&mut g, n, "position_x", 10.0);
            run(&mut e, &g, n, 60, 0, 20);
            let all = alive(&e, n);
            assert!(all.len() > 1000);
            let mut inside = 0;
            for p in &all {
                // Back in the unit shape.
                let q = [(p.position[0] - 10.0) / 2.0, p.position[1] / 4.0, p.position[2] / 6.0];
                let reach = match shape {
                    1 => (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).sqrt(),
                    2 => q.iter().fold(0.0f32, |a, v| a.max(v.abs())),
                    _ => {
                        assert_eq!(p.position[1], 0.0);
                        (q[0] * q[0] + q[2] * q[2]).sqrt()
                    }
                };
                assert!(reach <= 0.5 + 1e-4, "shape {shape}: {q:?}");
                inside += usize::from(reach < 0.499);
            }
            assert_eq!(inside > 0, fill, "shape {shape}, filled {fill}");
        }
    }

    #[test]
    fn particles_are_born_on_the_surface_of_the_emitter_with_its_color() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let cube = add_node(&mut g, "geometry.cube");
        let t = add_node(&mut g, "geometry.transform");
        link(&mut g, cube, t, "input");
        float(&mut g, t, "position_y", 5.0);
        float(&mut g, t, "rotation_z", 30.0);
        float(&mut g, t, "scale", 2.0);
        let m = add_node(&mut g, "geometry.material");
        link(&mut g, t, m, "geometry");
        param(&mut g, m, "color", ParamValue::Color([0.25, 0.5, 1.0, 1.0]));
        let n = still_node(&mut g);
        link(&mut g, m, n, "emitter");
        float(&mut g, n, "rate", 6000.0);
        run(&mut e, &g, n, 60, 0, 30);
        let all = alive(&e, n);
        assert_eq!(all.len(), 3000);
        let source = e.geometry(t).unwrap().clone();
        let half = source.mesh.bounds().unwrap().1;
        let inverse_scale = 0.5;
        let mut faces = [0usize; 6];
        for p in &all {
            // Undo the transform: translation, rotation then scale.
            let d = [p.position[0], p.position[1] - 5.0, p.position[2]];
            let (sin, cos) = (-30f32).to_radians().sin_cos();
            let q = [d[0] * cos - d[1] * sin, d[0] * sin + d[1] * cos, d[2]].map(|v| v * inverse_scale);
            let axis = (0..3).max_by(|&a, &b| (q[a].abs() / half[a]).total_cmp(&(q[b].abs() / half[b]))).unwrap();
            assert!((q[axis].abs() - half[axis]).abs() < 1e-3, "on a face: {q:?}");
            assert!((0..3).all(|k| q[k].abs() <= half[k] + 1e-3), "{q:?}");
            faces[axis * 2 + usize::from(q[axis] > 0.0)] += 1;
            let c = p.color();
            assert!((c[0] - 0.25).abs() < 1e-3 && (c[1] - 0.5).abs() < 1e-3 && (c[2] - 1.0).abs() < 1e-3, "{c:?}");
        }
        assert!(faces.iter().all(|&n| (400..600).contains(&n)), "even over the faces: {faces:?}");

        // Along the normals: away from the faces.
        float(&mut g, n, "normal_speed", 1.0);
        run(&mut e, &g, n, 60, 31, 61);
        let old = alive(&e, n).into_iter().rfind(|p| p.age > 0.4).unwrap();
        let away = [old.position[0], old.position[1] - 5.0, old.position[2]];
        assert!((0..3).map(|k| away[k] * old.velocity[k]).sum::<f32>() > 0.0, "{old:?}");

        // From the vertices.
        param(&mut g, n, "emit_from", ParamValue::Int(1));
        float(&mut g, n, "normal_speed", 0.0);
        run(&mut e, &g, n, 60, 62, 62);
        let last = *alive(&e, n).last().unwrap();
        let matrix = source.instances[0].matrix;
        let near = |v: &crate::geometry::Vertex| {
            let q = transform_point(&matrix, v.position);
            (0..3).all(|k| (q[k] - last.position[k]).abs() < 1e-3)
        };
        assert!(source.mesh.vertices.iter().any(near), "{last:?}");
    }

    #[test]
    fn a_moving_emitter_leaves_an_even_trail_and_a_cloud_is_an_emitter() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let sphere = add_node(&mut g, "geometry.sphere");
        let points = add_node(&mut g, "geometry.mesh_to_points");
        link(&mut g, sphere, points, "input");
        let t = add_node(&mut g, "geometry.transform");
        link(&mut g, points, t, "input");
        float(&mut g, t, "scale", 0.0);
        let n = still_node(&mut g);
        link(&mut g, t, n, "emitter");
        // The emitter, shrunk to a point, moves by 1 per frame.
        for k in 0..=5 {
            float(&mut g, t, "position_x", k as f32);
            e.evaluate(g.graph(), k as f32 * 0.1, &[n]).unwrap();
        }
        let all = alive(&e, n);
        assert_eq!(all.len(), 50);
        for p in &all {
            let x = (p.id + 1) as f32 / 10.0;
            assert!((p.position[0] - x).abs() < 1e-3, "{p:?}, expected {x}");
        }
        // An emitter without any point is an error.
        let light = add_node(&mut g, "geometry.light");
        unlink(&mut g, t, n, "emitter");
        link(&mut g, light, n, "emitter");
        e.evaluate(g.graph(), 0.6, &[n]).unwrap();
        assert!(e.error(n).is_some());
    }

    /// Every node that takes a geometry either hands the particles over or carries an error (or,
    /// for the render, draws them): no panic, no silent loss. Holds for the nodes to come.
    #[test]
    fn every_geometry_input_takes_the_particles_or_refuses_them_with_a_message() {
        let Some(mut e) = engine() else { return };
        let mut handed = Vec::new();
        for kind in projekt_graph::registry().list().filter(|k| !k.structural && k.id != "texture.render3d") {
            for port in kind.inputs.iter().filter(|p| p.type_ == PortType::Geometry) {
                let mut g = new_history();
                let source = still_node(&mut g);
                let cube = add_node(&mut g, "geometry.cube");
                let n = add_node(&mut g, &kind.id);
                for other in kind.inputs.iter().filter(|p| p.type_ == PortType::Geometry) {
                    link(&mut g, if other.name == port.name { source } else { cube }, n, &other.name);
                }
                run(&mut e, &g, n, 60, 0, 10);
                if e.geometry(n).is_some_and(|g| g.particles.is_some()) && e.error(n).is_none() {
                    assert!(e.info(n).is_none_or(|i| i.contains("particules")), "{}: {:?}", kind.id, e.info(n));
                    handed.push(kind.id.clone());
                } else {
                    let error = e.error(n).unwrap_or_else(|| panic!("{} loses the particles of {}", kind.id, port.name));
                    assert!(error.contains(&port.name) && error.contains("particules"), "{}: {error}", kind.id);
                }
            }
        }
        for kind in ["geometry.transform", "geometry.material", "geometry.shader_material", "geometry.instances", "geometry.mesh_to_points"] {
            assert!(handed.iter().any(|h| h == kind), "{kind} hands the particles over: {handed:?}");
        }
    }

    #[test]
    fn too_many_copies_of_a_big_cloud_are_refused() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let n = still_node(&mut g);
        param(&mut g, n, "capacity", ParamValue::Int(1_000_000));
        let copies = add_node(&mut g, "geometry.instances");
        link(&mut g, n, copies, "input");
        param(&mut g, copies, "grid_x", ParamValue::Int(3));
        param(&mut g, copies, "grid_z", ParamValue::Int(3));
        run(&mut e, &g, copies, 60, 0, 2);
        assert!(e.error(copies).is_some());
        param(&mut g, n, "capacity", ParamValue::Int(1000));
        run(&mut e, &g, copies, 60, 3, 4);
        assert_eq!(e.error(copies), None);
        assert_eq!(e.geometry(copies).unwrap().instance_count(), 9);
        assert!(preview_drawn(&e, copies));
    }

    // -----------------------------------------------------------------------------------------
    // Rendering

    /// A steady particle of diameter 1 at the origin (a burst), white, hard disc, alpha blending.
    fn one_particle(g: &mut History) -> NodeId {
        let n = still_node(g);
        float(g, n, "rate", 0.0);
        float(g, n, "life", 100.0);
        float(g, n, "burst", 1.0);
        param(g, n, "burst_count", ParamValue::Int(1));
        for (p, v) in [("size", 1.0), ("size_end", 1.0), ("fade_in", 0.0), ("fade_out", 0.0)] {
            float(g, n, p, v);
        }
        param(g, n, "render", ParamValue::Int(0));
        param(g, n, "blend", ParamValue::Int(1));
        n
    }

    /// Camera facing the origin at 4 units, blue background, no light, halo nor MSAA.
    fn render_node(g: &mut History) -> NodeId {
        let r = add_node(g, "texture.render3d");
        param(g, r, "default_lighting", ParamValue::Bool(false));
        param(g, r, "msaa", ParamValue::Int(0));
        for (p, v) in [("halo", 0.0), ("azimuth", 0.0), ("elevation", 0.0), ("distance", 4.0)] {
            float(g, r, p, v);
        }
        param(g, r, "background", ParamValue::Color([0.0, 0.0, 1.0, 1.0]));
        r
    }

    fn render(e: &mut Engine, g: &History, r: NodeId, time: f32) -> image::RgbaImage {
        e.evaluate(g.graph(), time, &[r]).unwrap();
        assert_eq!(e.error(r), None);
        e.read_rgba8(r).unwrap()
    }

    const WHITE: [u8; 4] = [255; 4];
    const BLUE: [u8; 4] = [0, 0, 255, 255];

    fn count(image: &image::RgbaImage, color: [u8; 4]) -> usize {
        image.pixels().filter(|p| p.0 == color).count()
    }

    #[test]
    fn a_particle_is_a_disc_in_perspective_moved_by_transform_and_tinted_by_material() {
        let Some(mut e) = engine() else { return };
        e.set_resolution(320, 180);
        let mut g = new_history();
        let n = one_particle(&mut g);
        let t = add_node(&mut g, "geometry.transform");
        link(&mut g, n, t, "input");
        let m = add_node(&mut g, "geometry.material");
        link(&mut g, t, m, "geometry");
        param(&mut g, m, "color", ParamValue::Color([1.0; 4]));
        let r = render_node(&mut g);
        link(&mut g, m, r, "object1");
        let near = render(&mut e, &g, r, 0.0);
        assert_eq!(near.get_pixel(160, 90).0, WHITE);
        assert_eq!(near.get_pixel(5, 5).0, BLUE);
        // A disc: the corner of its square is background.
        let area = count(&near, WHITE) as f32;
        let across = (0..320).filter(|&x| near.get_pixel(x, 90).0 == WHITE).count() as f32;
        assert!((area / (across * across) - std::f32::consts::FRAC_PI_4).abs() < 0.06, "{area} for {across} across");
        // Twice as far: a quarter of the area. Twice as large: back to the same.
        float(&mut g, t, "position_z", -4.0);
        let far = count(&render(&mut e, &g, r, 0.1), WHITE) as f32;
        assert!((area / far - 4.0).abs() < 0.4, "{area} then {far}");
        float(&mut g, t, "scale", 2.0);
        let grown = count(&render(&mut e, &g, r, 0.2), WHITE) as f32;
        assert!((grown / area - 1.0).abs() < 0.05, "{area} then {grown}");
        // Moved to the right, and tinted.
        float(&mut g, t, "position_x", 3.0);
        param(&mut g, m, "color", ParamValue::Color([1.0, 0.0, 0.0, 1.0]));
        let moved = render(&mut e, &g, r, 0.3);
        assert_eq!(moved.get_pixel(160, 90).0, BLUE);
        assert!(count(&moved, [255, 0, 0, 255]) > 100);
        // Points mode of the material: a size in pixels, square if asked.
        param(&mut g, m, "render_mode", ParamValue::Int(2));
        param(&mut g, m, "point_round", ParamValue::Bool(false));
        float(&mut g, m, "point_size", 10.0);
        float(&mut g, m, "point_attenuation", 0.0);
        let square = count(&render(&mut e, &g, r, 0.4), [255, 0, 0, 255]);
        assert!((81..=130).contains(&square), "{square}");
        assert_eq!(e.warning(r), None);
        // A material shader cannot apply: said, not silent.
        param(&mut g, m, "shader", ParamValue::Text("fn material(s: Surface) -> Surface { return s; }".into()));
        render(&mut e, &g, r, 0.5);
        assert!(e.warning(r).is_some());
    }

    #[test]
    fn particles_and_objects_hide_each_other_and_the_blending_adds_up() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let n = one_particle(&mut g);
        let t = add_node(&mut g, "geometry.transform");
        link(&mut g, n, t, "input");
        // A small black sphere at the center.
        let sphere = add_node(&mut g, "geometry.sphere");
        float(&mut g, sphere, "radius", 0.3);
        let r = render_node(&mut g);
        link(&mut g, t, r, "object1");
        link(&mut g, sphere, r, "object2");
        let mut time = 0.0;
        for (render_mode, blend) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
            param(&mut g, n, "render", ParamValue::Int(render_mode));
            param(&mut g, n, "blend", ParamValue::Int(blend));
            for (z, visible) in [(1.0, true), (-1.0, false)] {
                float(&mut g, t, "position_z", z);
                time += 0.1;
                let p = render(&mut e, &g, r, time).get_pixel(32, 18).0;
                assert_eq!(p[0] > 200, visible, "render {render_mode}, blend {blend}, z {z}: {p:?}");
                assert_eq!(p[3], 255);
            }
        }
        // Without depth test the particle is drawn anyway.
        param(&mut g, r, "depth", ParamValue::Bool(false));
        assert!(render(&mut e, &g, r, time + 0.1).get_pixel(32, 18).0[0] > 200);

        // Two dim particles at the same place: added or composited.
        unlink(&mut g, sphere, r, "object2");
        param(&mut g, r, "background", ParamValue::Color([0.0; 4]));
        float(&mut g, t, "position_z", 0.0);
        param(&mut g, n, "render", ParamValue::Int(0));
        param(&mut g, n, "color", ParamValue::Color([0.4, 0.4, 0.4, 0.5]));
        param(&mut g, n, "burst_count", ParamValue::Int(2));
        param(&mut g, n, "reset", ParamValue::Bool(true));
        for (blend, expected) in [(0, 0.4), (1, 0.4 * 0.75)] {
            param(&mut g, n, "blend", ParamValue::Int(blend));
            // The dithered points of the alpha blending are opaque: sprites with a hard edge.
            param(&mut g, n, "render", ParamValue::Int(blend));
            float(&mut g, n, "softness", 0.0);
            param(&mut g, n, "reset", ParamValue::Bool(true));
            float(&mut g, n, "burst", 0.0);
            time += 0.2;
            assert_eq!(render(&mut e, &g, r, time).get_pixel(32, 18).0, [0; 4]);
            param(&mut g, n, "reset", ParamValue::Bool(false));
            float(&mut g, n, "burst", 1.0);
            let p = render(&mut e, &g, r, time + 0.1).get_pixel(32, 18).0;
            assert!((f32::from(p[0]) / 255.0 - expected).abs() < 0.01, "blend {blend}: {p:?}");
            assert!((f32::from(p[3]) / 255.0 - 0.75).abs() < 0.01, "alpha composited over: {p:?}");
        }
    }

    #[test]
    fn the_panoramic_projections_the_halo_and_msaa_draw_the_particles() {
        let Some(mut e) = engine() else { return };
        e.set_resolution(256, 128);
        let mut g = new_history();
        let n = one_particle(&mut g);
        float(&mut g, n, "size", 2.0);
        float(&mut g, n, "softness", 0.0);
        let m = add_node(&mut g, "geometry.material");
        link(&mut g, n, m, "geometry");
        param(&mut g, m, "color", ParamValue::Color([1.0; 4]));
        let r = render_node(&mut g);
        link(&mut g, m, r, "object1");
        let mut time = 0.0;
        let mut discs = Vec::new();
        for sprite in [0, 1] {
            param(&mut g, n, "render", ParamValue::Int(sprite));
            for projection in 0..=3 {
                param(&mut g, r, "projection", ParamValue::Int(projection));
                time += 0.1;
                let image = render(&mut e, &g, r, time);
                let lit = image.pixels().filter(|p| p.0[0] > 128).count();
                assert!(lit > 20, "sprite {sprite}, projection {projection}: {lit}");
                discs.push(lit);
            }
        }
        // Without softness, a sprite and a point cover the same disc.
        for (point, sprite) in discs[..4].iter().zip(&discs[4..]) {
            assert!(point.abs_diff(*sprite) * 10 <= *point + 40, "{discs:?}");
        }
        // Emission of the material feeds the halo, around the particle.
        param(&mut g, r, "projection", ParamValue::Int(0));
        param(&mut g, r, "msaa", ParamValue::Int(1));
        param(&mut g, n, "render", ParamValue::Int(0));
        float(&mut g, n, "size", 0.5);
        param(&mut g, m, "emission_color", ParamValue::Color([1.0, 0.0, 0.0, 1.0]));
        float(&mut g, m, "emission_intensity", 2.0);
        let plain = render(&mut e, &g, r, time + 0.1);
        float(&mut g, r, "halo", 2.0);
        let glowing = render(&mut e, &g, r, time + 0.2);
        let red = |i: &image::RgbaImage| i.pixels().filter(|p| p.0[0] > 5).count();
        assert!(red(&glowing) > red(&plain) + 50, "{} then {}", red(&plain), red(&glowing));
    }

    /// A scene that has no living particle is, byte for byte, the scene without the node.
    #[test]
    fn a_cloud_without_particles_changes_nothing_in_the_scene() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let sphere = add_node(&mut g, "geometry.sphere");
        let r = render_node(&mut g);
        param(&mut g, r, "default_lighting", ParamValue::Bool(true));
        param(&mut g, r, "msaa", ParamValue::Int(1));
        link(&mut g, sphere, r, "object1");
        let before = render(&mut e, &g, r, 0.0);
        let n = still_node(&mut g);
        param(&mut g, n, "reset", ParamValue::Bool(true));
        link(&mut g, n, r, "object2");
        assert!(render(&mut e, &g, r, 0.1) == before);
        // On a light input, the particles are reported.
        g.apply(Command::Connect { from: (n, "output".into()), to: (r, "light1".into()) }).unwrap();
        param(&mut g, n, "reset", ParamValue::Bool(false));
        run(&mut e, &g, r, 60, 7, 9);
        assert!(e.warning(r).is_some_and(|w| w.contains("light1")), "{:?}", e.warning(r));
    }

    /// The seam of the forces and collisions: a wind read from a buffer, and a floor.
    #[derive(Default)]
    struct Extended {
        simulation: Simulation,
        wind: Option<wgpu::Buffer>,
    }

    impl crate::Operator for Extended {
        fn time_dependent(&self, _params: &Params<'_>) -> bool {
            true
        }

        fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<crate::OpResult, String> {
            use wgpu::util::DeviceExt;
            let wind = self.wind.get_or_insert_with(|| {
                ctx.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("test.wind"),
                    contents: bytemuck::bytes_of(&[2.0f32, 0.0, 0.0, 0.0]),
                    usage: wgpu::BufferUsages::STORAGE,
                })
            });
            let wgsl = format!(
                "@group(0) @binding({EXTENSION_BINDING}) var<storage, read> wind: array<vec4<f32>>;
                fn external_acceleration(p: Particle, birth: vec3<f32>, base: vec3<f32>, now: f32, step: f32, c1: f32, c2: f32) -> vec3<f32> {{ return base + wind[0].xyz; }}
                fn resolve_collisions(p: ptr<function, Particle>, before: Particle, step: f32) {{
                    if (*p).position.y < -0.1 {{ (*p).position.y = -0.1; (*p).velocity.y = 0.0; }}
                }}"
            );
            let s = settings(&ctx.params);
            self.simulation.emitter.set_shape(ctx, Shape::Point, true, &crate::render3d::identity());
            self.simulation.advance(ctx, &s, 0, &Extension { key: "test", wgsl: &wgsl, custom: "", buffers: &[wind], textures: &[] })?;
            let cloud = self.simulation.cloud(&s, style(&ctx.params), Default::default()).expect("cloud");
            Ok(crate::OpResult::Geometry(Rc::new(Geometry::from_particles(Rc::new(cloud)))))
        }
    }

    #[test]
    fn an_extension_adds_forces_and_collisions() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let n = still_node(&mut g);
        float(&mut g, n, "gravity_y", -4.0);
        run(&mut e, &g, n, 60, 0, 0);
        e.states.get_mut(&n).unwrap().operator = Some(Box::new(Extended::default()));
        run(&mut e, &g, n, 60, 1, 60);
        let all = alive(&e, n);
        assert!(all.len() > 90);
        for p in &all {
            assert!((p.position[0] - p.age * p.age).abs() < 1e-2, "pushed by the wind: {p:?}");
            assert!(p.position[1] >= -0.1001, "held by the floor: {p:?}");
        }
        assert!(all.iter().any(|p| p.position[1] == -0.1));
    }

    // -----------------------------------------------------------------------------------------
    // Advanced rendering

    /// Bounding box (left, top, right, bottom) of what is not background.
    fn drawn(image: &image::RgbaImage) -> (u32, u32, u32, u32) {
        image.enumerate_pixels().filter(|(_, _, p)| p.0 != BLUE).fold((u32::MAX, u32::MAX, 0, 0), |b, (x, y, _)| {
            (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y))
        })
    }

    fn differing(a: &image::RgbaImage, b: &image::RgbaImage, tolerance: u8) -> usize {
        a.pixels().zip(b.pixels()).filter(|(a, b)| a.0.iter().zip(b.0).any(|(x, y)| x.abs_diff(y) > tolerance)).count()
    }

    const RED: ParamValue = ParamValue::Color([1.0, 0.0, 0.0, 1.0]);
    const GREEN: ParamValue = ParamValue::Color([0.0, 1.0, 0.0, 1.0]);

    #[test]
    fn color_and_size_follow_the_age() {
        for textured in [false, true] {
            let Some(mut e) = engine() else { return };
            e.set_resolution(160, 90);
            let mut g = new_history();
            let n = one_particle(&mut g);
            float(&mut g, n, "life", 1.0);
            float(&mut g, n, "size_start", 0.5);
            float(&mut g, n, "size_end", 1.5);
            if textured {
                let ramp = add_node(&mut g, "texture.gradient");
                param(&mut g, ramp, "color_a", RED);
                param(&mut g, ramp, "color_b", GREEN);
                link(&mut g, ramp, n, "gradient");
            } else {
                param(&mut g, n, "color_start", RED);
                param(&mut g, n, "color_end", GREEN);
            }
            let r = render_node(&mut g);
            link(&mut g, n, r, "object1");
            let young = render(&mut e, &g, r, 0.0);
            let mut old = young.clone();
            for k in 1..=54 {
                old = render(&mut e, &g, r, k as f32 / 60.0);
            }
            let (a, b) = (young.get_pixel(80, 45).0, old.get_pixel(80, 45).0);
            assert!(a[0] > 230 && a[1] < 100, "red at birth, textured {textured}: {a:?}");
            assert!(b[1] > 200 && b[0] < 120, "green at the end, textured {textured}: {b:?}");
            let (a, b) = (drawn(&young), drawn(&old));
            let ratio = (b.2 - b.0) as f32 / (a.2 - a.0) as f32;
            assert!((ratio - 1.4 / 0.5).abs() < 0.35, "grown {ratio} times");
        }
    }

    #[test]
    fn a_sprite_texture_covers_the_whole_quad() {
        let Some(mut e) = engine() else { return };
        e.set_resolution(160, 90);
        let mut g = new_history();
        let n = one_particle(&mut g);
        param(&mut g, n, "render", ParamValue::Int(1));
        float(&mut g, n, "softness", 0.0);
        let r = render_node(&mut g);
        link(&mut g, n, r, "object1");
        let disc = render(&mut e, &g, r, 0.0);
        let (left, top, right, bottom) = drawn(&disc);
        let corner = (left + 1, top + 1);
        assert_eq!(disc.get_pixel(corner.0, corner.1).0, BLUE);
        // Black on the left, white on the right.
        let ramp = add_node(&mut g, "texture.gradient");
        link(&mut g, ramp, n, "sprite");
        let textured = render(&mut e, &g, r, 0.1);
        assert_ne!(textured.get_pixel(corner.0, corner.1).0, BLUE, "a square");
        let middle = (top + bottom) / 2;
        let (dark, light) = (textured.get_pixel(left + 2, middle).0, textured.get_pixel(right - 2, middle).0);
        assert!(dark[0] < 60 && light[0] > 200, "{dark:?} {light:?}");
        unlink(&mut g, ramp, n, "sprite");
        assert!(render(&mut e, &g, r, 0.2) == disc);
    }

    #[test]
    fn a_stretched_particle_trails_behind_its_velocity() {
        let Some(mut e) = engine() else { return };
        e.set_resolution(320, 180);
        let mut g = new_history();
        let n = one_particle(&mut g);
        float(&mut g, n, "size", 0.3);
        float(&mut g, n, "speed", 1.0);
        float(&mut g, n, "spread", 0.0);
        param(&mut g, n, "direction", ParamValue::Vec3([1.0, 0.0, 0.0]));
        let r = render_node(&mut g);
        link(&mut g, n, r, "object1");
        let round = drawn(&render(&mut e, &g, r, 0.0));
        float(&mut g, n, "stretch", 0.8);
        let trail = render(&mut e, &g, r, 0.0);
        let long = drawn(&trail);
        assert!(long.2.abs_diff(round.2) <= 1, "the head stays: {round:?} {long:?}");
        assert!(round.0 - long.0 > 2 * (round.2 - round.0), "a trail behind: {round:?} {long:?}");
        assert!((long.3 - long.1).abs_diff(round.3 - round.1) <= 1, "as thick: {round:?} {long:?}");
        // Still: a disc again.
        float(&mut g, n, "speed", 0.0);
        param(&mut g, n, "reset", ParamValue::Bool(true));
        render(&mut e, &g, r, 0.1);
        param(&mut g, n, "reset", ParamValue::Bool(false));
        float(&mut g, n, "burst", 0.0);
        render(&mut e, &g, r, 0.2);
        float(&mut g, n, "burst", 1.0);
        let still = drawn(&render(&mut e, &g, r, 0.3));
        assert_eq!(still, round);
    }

    /// A young particle far from the camera in a later slot than an old one close to it.
    #[test]
    fn sorted_sprites_are_composited_from_back_to_front() {
        let Some(mut e) = engine() else { return };
        e.set_resolution(160, 90);
        let mut g = new_history();
        let n = one_particle(&mut g);
        param(&mut g, n, "render", ParamValue::Int(1));
        float(&mut g, n, "softness", 0.0);
        float(&mut g, n, "life", 2.0);
        float(&mut g, n, "speed", 1.0);
        float(&mut g, n, "spread", 0.0);
        param(&mut g, n, "direction", ParamValue::Vec3([0.0, 0.0, 1.0]));
        param(&mut g, n, "color_start", RED);
        param(&mut g, n, "color_end", GREEN);
        let r = render_node(&mut g);
        link(&mut g, n, r, "object1");
        for k in 0..=89 {
            render(&mut e, &g, r, k as f32 / 60.0);
        }
        float(&mut g, n, "burst", 0.0);
        render(&mut e, &g, r, 1.5);
        float(&mut g, n, "burst", 1.0);
        let unsorted = render(&mut e, &g, r, 1.5).get_pixel(80, 45).0;
        assert!(unsorted[0] > 240, "slot order: the far red one on top, {unsorted:?}");
        param(&mut g, n, "sort", ParamValue::Bool(true));
        let sorted = render(&mut e, &g, r, 1.5).get_pixel(80, 45).0;
        assert!(sorted[1] > 150 && sorted[0] < 100, "the near one on top, {sorted:?}");
        assert_eq!(e.warning(r), None);
        // Placed by the instances of the geometry, like the unsorted quads.
        let t = add_node(&mut g, "geometry.transform");
        unlink(&mut g, n, r, "object1");
        link(&mut g, n, t, "input");
        link(&mut g, t, r, "object1");
        float(&mut g, t, "position_x", 0.7);
        let moved = render(&mut e, &g, r, 1.5);
        param(&mut g, n, "sort", ParamValue::Bool(false));
        let reference = render(&mut e, &g, r, 1.5);
        assert!(drawn(&moved) == drawn(&reference), "{:?} {:?}", drawn(&moved), drawn(&reference));
    }

    /// The buffers of the sort are part of the memory of the render, and grow with the capacity.
    #[test]
    fn the_sort_buffers_of_the_render_are_counted_with_the_capacity() {
        let Some(mut e) = engine() else { return };
        e.set_resolution(160, 90);
        let mut g = new_history();
        let n = one_particle(&mut g);
        param(&mut g, n, "render", ParamValue::Int(1));
        param(&mut g, n, "sort", ParamValue::Bool(true));
        param(&mut g, n, "capacity", ParamValue::Int(1000));
        let r = render_node(&mut g);
        link(&mut g, n, r, "object1");
        render(&mut e, &g, r, 0.5);
        let small = node_gpu_bytes(&e, r);
        param(&mut g, n, "capacity", ParamValue::Int(100_000));
        render(&mut e, &g, r, 0.5);
        let large = node_gpu_bytes(&e, r);
        assert!(small > 0 && large > small, "{small} then {large}");
    }

    /// One particle at the origin carrying a mesh is that mesh: same material, same lights,
    /// same placement by the instances.
    #[test]
    fn a_particle_with_a_mesh_renders_like_the_mesh() {
        let Some(mut e) = engine() else { return };
        e.set_resolution(160, 90);
        let mut g = new_history();
        let cube = add_node(&mut g, "geometry.cube");
        let turned = add_node(&mut g, "geometry.transform");
        link(&mut g, cube, turned, "input");
        float(&mut g, turned, "rotation_y", 30.0);
        float(&mut g, turned, "rotation_x", 20.0);
        let n = one_particle(&mut g);
        link(&mut g, turned, n, "instance");
        let copies = add_node(&mut g, "geometry.instances");
        link(&mut g, turned, copies, "input");
        let r = render_node(&mut g);
        param(&mut g, r, "default_lighting", ParamValue::Bool(true));
        link(&mut g, copies, r, "object1");
        let direct = render(&mut e, &g, r, 0.0);
        unlink(&mut g, turned, copies, "input");
        link(&mut g, n, copies, "input");
        let carried = render(&mut e, &g, r, 0.1);
        assert!(count(&direct, BLUE) < 160 * 90 - 300, "the cubes are seen");
        assert!(differing(&direct, &carried, 2) <= 8, "{} pixels differ", differing(&direct, &carried, 2));
        assert_eq!(e.warning(r), None);
        // With a material on the particles, and a shader that reads their age.
        let m = add_node(&mut g, "geometry.material");
        link(&mut g, n, m, "geometry");
        // Nothing but the emission of the shader.
        param(&mut g, m, "color", ParamValue::Color([0.0, 0.0, 0.0, 1.0]));
        float(&mut g, m, "roughness", 1.0);
        param(&mut g, m, "shader", ParamValue::Text(
            "fn material(s: Surface) -> Surface { var o = s; o.emission = vec3<f32>(0.0, s.instance_value + 0.5, 0.0); return o; }".into(),
        ));
        unlink(&mut g, n, copies, "input");
        unlink(&mut g, copies, r, "object1");
        link(&mut g, m, r, "object1");
        let shaded = render(&mut e, &g, r, 0.2).get_pixel(80, 45).0;
        assert!((120..=140).contains(&shaded[1]) && shaded[0] == 0, "{shaded:?}");
        assert_eq!(e.warning(r), None);
        // Dead: nothing is left.
        param(&mut g, n, "reset", ParamValue::Bool(true));
        assert_eq!(count(&render(&mut e, &g, r, 0.3), BLUE), 160 * 90);
    }

    #[test]
    fn a_mesh_turns_with_the_velocity_or_stays_fixed() {
        let Some(mut e) = engine() else { return };
        e.set_resolution(160, 90);
        let mut g = new_history();
        let rod = add_node(&mut g, "geometry.cube");
        let thin = add_node(&mut g, "geometry.transform");
        link(&mut g, rod, thin, "input");
        float(&mut g, thin, "scale_x", 0.15);
        float(&mut g, thin, "scale_z", 0.15);
        let n = one_particle(&mut g);
        link(&mut g, thin, n, "instance");
        float(&mut g, n, "speed", 0.001);
        float(&mut g, n, "spread", 0.0);
        param(&mut g, n, "direction", ParamValue::Vec3([1.0, 0.0, 0.0]));
        let r = render_node(&mut g);
        param(&mut g, r, "default_lighting", ParamValue::Bool(true));
        link(&mut g, n, r, "object1");
        let along = drawn(&render(&mut e, &g, r, 0.0));
        assert!(along.2 - along.0 > 3 * (along.3 - along.1), "lying along +X: {along:?}");
        param(&mut g, n, "orient", ParamValue::Int(1));
        let fixed = drawn(&render(&mut e, &g, r, 0.1));
        assert!(fixed.3 - fixed.1 > 3 * (fixed.2 - fixed.0), "upright: {fixed:?}");
        // A point cloud has no triangle to draw.
        let points = add_node(&mut g, "geometry.mesh_to_points");
        link(&mut g, rod, points, "input");
        unlink(&mut g, thin, n, "instance");
        link(&mut g, points, n, "instance");
        e.evaluate(g.graph(), 0.2, &[r]).unwrap();
        assert!(e.error(n).is_some_and(|m| m.contains("instance")), "{:?}", e.error(n));
    }

    #[test]
    fn too_many_triangles_thin_the_meshes_and_say_so() {
        let Some(mut e) = engine() else { return };
        e.set_resolution(64, 36);
        let mut g = new_history();
        let sphere = add_node(&mut g, "geometry.sphere");
        let n = add_node(&mut g, "geometry.particles");
        param(&mut g, n, "capacity", ParamValue::Int(1_000_000));
        link(&mut g, sphere, n, "instance");
        let r = render_node(&mut g);
        link(&mut g, n, r, "object1");
        run(&mut e, &g, r, 30, 0, 2);
        assert_eq!(e.error(r), None);
        assert!(e.warning(r).is_some(), "thinned");
    }

    // -----------------------------------------------------------------------------------------
    // Cost

    /// GPU cost of the simulation and of the render with a million living particles.
    fn cost(render_mode: i32, blend: i32) -> Option<(Duration, Duration)> {
        cost_with("", render_mode, blend, |_, _| {})
    }

    fn cost_with(what: &str, render_mode: i32, blend: i32, setup: impl FnOnce(&mut History, NodeId)) -> Option<(Duration, Duration)> {
        let mut e = exclusive_engine()?;
        if !e.gpu_timing_available() {
            eprintln!("GPU timestamps not available: cost not measured");
            return None;
        }
        e.set_resolution(1920, 1080);
        let mut g = new_history();
        let n = add_node(&mut g, "geometry.particles");
        param(&mut g, n, "capacity", ParamValue::Int(1_000_000));
        for (p, v) in [("rate", 100_000.0), ("life", 100.0), ("life_random", 0.0), ("burst", 1.0), ("size", 0.01), ("spread", 180.0), ("gravity_y", 0.0)] {
            float(&mut g, n, p, v);
        }
        param(&mut g, n, "burst_count", ParamValue::Int(1_000_000));
        param(&mut g, n, "render", ParamValue::Int(render_mode));
        param(&mut g, n, "blend", ParamValue::Int(blend));
        setup(&mut g, n);
        let r = render_node(&mut g);
        link(&mut g, n, r, "object1");
        for k in 0..60 {
            e.evaluate(g.graph(), k as f32 / 60.0, &[r]).unwrap();
            let _ = e.device().poll(wgpu::PollType::wait_indefinitely());
        }
        assert_eq!(e.error(r), None);
        assert_eq!(e.geometry(n).unwrap().particles.as_ref().unwrap().count, 1_000_000);
        let costs = (e.gpu_cost(n).expect("simulation cost"), e.gpu_cost(r).expect("render cost"));
        eprintln!("1M particles{what}, render {render_mode}, blend {blend}: simulation {:?}, render {:?}", costs.0, costs.1);
        Some(costs)
    }

    #[test]
    fn cost_of_a_million_particles() {
        let Some((simulation, sprites)) = cost(1, 0) else { return };
        cost(1, 1);
        cost(0, 1);
        let sorted = cost_with(", sorted", 1, 1, |g, n| param(g, n, "sort", ParamValue::Bool(true))).map(|c| c.1);
        cost_with(", colors over the life and trails", 1, 0, |g, n| {
            param(g, n, "color_end", GREEN);
            float(g, n, "stretch", 0.02);
            float(g, n, "speed", 1.0);
        });
        let meshes = cost_with(", one cube each", 1, 0, |g, n| {
            let cube = add_node(g, "geometry.cube");
            link(g, cube, n, "instance");
        })
        .map(|c| c.1);
        if crate::headless::adapter_is_software() {
            eprintln!("budget not checked: software adapter");
            return;
        }
        assert!(simulation < Duration::from_millis(6), "simulation too slow: {simulation:?}");
        assert!(sprites < Duration::from_millis(14), "render too slow: {sprites:?}");
        assert!(sorted.is_some_and(|c| c < Duration::from_millis(30)), "sorted render too slow: {sorted:?}");
        assert!(meshes.is_some_and(|c| c < Duration::from_millis(60)), "meshes too slow: {meshes:?}");
    }

    /// The default scene and the other blendings of the first version of the particles, against
    /// images rendered before the advanced rendering: everything added is off by default.
    /// `PROJEKT_UPDATE_REFERENCES=1` rewrites the reference.
    #[test]
    fn a_scene_without_the_advanced_settings_renders_as_before() {
        let Some(mut e) = engine() else { return };
        e.set_resolution(160, 90);
        let mut sheet = image::RgbaImage::new(160, 270);
        // Defaults (additive sprites), alpha sprites, opaque points.
        for (k, (render_mode, blend)) in [(1, 0), (1, 1), (0, 1)].into_iter().enumerate() {
            let mut g = new_history();
            let n = add_node(&mut g, "geometry.particles");
            float(&mut g, n, "size", 0.08);
            param(&mut g, n, "render", ParamValue::Int(render_mode));
            param(&mut g, n, "blend", ParamValue::Int(blend));
            let r = render_node(&mut g);
            link(&mut g, n, r, "object1");
            run(&mut e, &g, r, 30, 0, 45);
            image::imageops::replace(&mut sheet, &e.read_rgba8(r).unwrap(), 0, 90 * k as i64);
        }
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/tests/particles3d_basic.png");
        if std::env::var("PROJEKT_UPDATE_REFERENCES").is_ok_and(|v| v == "1") {
            sheet.save(&path).unwrap();
            return;
        }
        let reference = image::open(&path).unwrap().to_rgba8();
        assert_eq!(reference.dimensions(), sheet.dimensions());
        let differing = reference.pixels().zip(sheet.pixels()).filter(|(a, b)| a.0.iter().zip(b.0).any(|(x, y)| x.abs_diff(y) > 4)).count();
        eprintln!("{differing} pixels differ from the reference");
        assert!(differing <= 40, "{differing} pixels differ from the reference");
    }
}
