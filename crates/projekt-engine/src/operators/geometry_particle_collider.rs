//! `geometry.particle_collider`: adds an obstacle (plane, sphere, box) to the list received on
//! `forces`, applied by `geometry.particles` (see [`crate::particles3d::forces`]).

use super::geometry_particle_force::unit;
use crate::geometry::trs_matrix;
use crate::particles3d::forces::{ColliderRecord, ParticleForces};
use crate::{Context, OpResult, Operator, Params, operator};

/// Unit vectors that make an orthonormal basis with `y`, itself a unit vector.
fn basis(y: [f32; 3]) -> [[f32; 3]; 3] {
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let away = if y[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 0.0, 1.0] };
    let z = unit(cross(away, y));
    [cross(y, z), y, z]
}

fn record(p: &Params<'_>) -> ColliderRecord {
    let kind = p.int("type").clamp(0, 2) as u32;
    let position = [p.float("position_x"), p.float("position_y"), p.float("position_z")];
    let inside = p.bool("inside");
    let offset = p.float("offset").max(0.0);
    // Distance kept on the free side: a container shrinks.
    let grown = |v: f32| (if inside { v - offset } else { v + offset }).max(1e-4);
    let [x, y, z] = if kind == 0 {
        basis(unit(p.vec3("normal")))
    } else {
        let m = trs_matrix([0.0; 3], [p.float("rotation_x"), p.float("rotation_y"), p.float("rotation_z")], [1.0; 3]);
        [0, 1, 2].map(|c| [m[c][0], m[c][1], m[c][2]])
    };
    let center = if kind == 0 {
        let side = if inside { -offset } else { offset };
        std::array::from_fn(|k| position[k] + y[k] * side)
    } else {
        position
    };
    ColliderRecord {
        kind,
        inside: u32::from(inside),
        kill: u32::from(p.bool("kill")),
        center,
        radius: grown(p.float("radius")),
        half_size: p.vec3("size").map(|v| grown(v / 2.0)),
        bounce: p.float("bounce").clamp(0.0, 1.0),
        friction: p.float("friction").max(0.0),
        x,
        y,
        z,
        ..Default::default()
    }
}

#[derive(Default)]
struct ColliderNode {
    info: Option<String>,
}

impl Operator for ColliderNode {
    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let mut list = ParticleForces::clone(&*ParticleForces::received(ctx, "forces")?);
        let refused = list.push_collider(record(&ctx.params)).err();
        self.info = Some(list.info());
        let g = list.into_geometry();
        Ok(match refused {
            Some(e) => OpResult::GeometryWithError(g, e),
            None => OpResult::Geometry(g),
        })
    }

    fn info(&self) -> Option<String> {
        self.info.clone()
    }
}

operator!("geometry.particle_collider", ColliderNode);

#[cfg(test)]
mod tests {
    use super::super::geometry_common::tests::new_history;
    use super::super::geometry_particle_force::tests::burst;
    use super::super::geometry_particles::tests::{Record, alive, float, run};
    use super::basis;
    use crate::tests::*;
    use projekt_graph::{History, NodeId, ParamValue};

    fn collider(g: &mut History, next: NodeId, kind: i32, settings: &[(&str, f32)]) -> NodeId {
        let c = add_node(g, "geometry.particle_collider");
        param(g, c, "type", ParamValue::Int(kind));
        for (p, v) in settings {
            float(g, c, p, *v);
        }
        link(g, c, next, "forces");
        c
    }

    fn throw(g: &mut History, n: NodeId, direction: [f32; 3], speed: f32) {
        param(g, n, "direction", ParamValue::Vec3(direction));
        float(g, n, "spread", 0.0);
        float(g, n, "speed", speed);
    }

    fn distance(p: &Record) -> f32 {
        p.position.iter().map(|v| v * v).sum::<f32>().sqrt()
    }

    #[test]
    fn a_plane_gives_back_the_bounce_at_any_frame_rate() {
        for rate in [10, 60, 144] {
            let Some(mut e) = engine() else { return };
            let mut g = new_history();
            let n = burst(&mut g, [0.0, 1.0, 0.0], 1);
            float(&mut g, n, "gravity_y", -8.0);
            collider(&mut g, n, 0, &[("bounce", 1.0), ("friction", 0.0)]);
            // Falls in 0.5 s, back at the top every second.
            for second in 1..=5 {
                run(&mut e, &g, n, rate, (second - 1) * rate + u32::from(second > 1), second * rate);
                let p = alive(&e, n)[0];
                assert!((p.position[1] - 1.0).abs() < 0.02 && p.velocity[1].abs() < 0.1, "{rate} fps, {second} s: {p:?}");
            }
        }
        // Half of the speed: a quarter of the height.
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let n = burst(&mut g, [0.0, 1.0, 0.0], 1);
        float(&mut g, n, "gravity_y", -8.0);
        collider(&mut g, n, 0, &[("bounce", 0.5)]);
        run(&mut e, &g, n, 60, 0, 45);
        let p = alive(&e, n)[0];
        assert!((p.position[1] - 0.25).abs() < 0.01 && p.velocity[1].abs() < 0.05, "{p:?}");
        // Then rests on the floor, still.
        run(&mut e, &g, n, 60, 46, 400);
        let p = alive(&e, n)[0];
        assert!(p.position[1].abs() < 1e-3 && p.velocity[1].abs() < 0.1, "{p:?}");
    }

    #[test]
    fn friction_stops_the_slide_at_the_same_place_at_any_frame_rate() {
        for rate in [15, 60, 120] {
            let Some(mut e) = engine() else { return };
            let mut g = new_history();
            let n = burst(&mut g, [0.0; 3], 1);
            throw(&mut g, n, [1.0, 0.0, 0.0], 2.0);
            float(&mut g, n, "gravity_y", -10.0);
            collider(&mut g, n, 0, &[("bounce", 0.0), ("friction", 0.2)]);
            // v² / (2 friction g) = 1.
            run(&mut e, &g, n, rate, 0, 2 * rate);
            let p = alive(&e, n)[0];
            assert!((p.position[0] - 1.0).abs() < 0.08 && p.velocity[0].abs() < 1e-3, "{rate} fps: {p:?}");
        }
    }

    #[test]
    fn a_fast_particle_does_not_cross_a_thin_shape() {
        for (kind, settings, stop) in [
            (1, &[("radius", 0.05)][..], 0.05),
            (2, &[("rotation_y", 90.0)][..], 0.02),
            (1, &[("radius", 0.05), ("offset", 0.1)][..], 0.15),
        ] {
            let Some(mut e) = engine() else { return };
            let mut g = new_history();
            let n = burst(&mut g, [3.0, 0.0, 0.0], 1);
            throw(&mut g, n, [-1.0, 0.0, 0.0], 100.0);
            let c = collider(&mut g, n, kind, settings);
            float(&mut g, c, "bounce", 0.0);
            // Turned by 90 degrees: thin along x.
            param(&mut g, c, "size", ParamValue::Vec3([1.0, 1.0, 0.04]));
            run(&mut e, &g, n, 60, 0, 10);
            let p = alive(&e, n)[0];
            assert!((p.position[0] - stop).abs() < 1e-3, "kind {kind}: {p:?}");
        }
        // With a bounce it goes back.
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let n = burst(&mut g, [3.0, 0.0, 0.0], 1);
        throw(&mut g, n, [-1.0, 0.0, 0.0], 100.0);
        collider(&mut g, n, 1, &[("radius", 1.0), ("bounce", 0.5)]);
        run(&mut e, &g, n, 60, 0, 6);
        let p = alive(&e, n)[0];
        // Hit after 0.02 s, then 0.08 s at 50 per second.
        assert!((p.position[0] - 5.0).abs() < 0.02 && (p.velocity[0] - 50.0).abs() < 0.1, "{p:?}");
    }

    #[test]
    fn a_container_holds_its_particles_corners_included() {
        for kind in [1, 2] {
            let Some(mut e) = engine() else { return };
            let mut g = new_history();
            let n = burst(&mut g, [0.0; 3], 500);
            float(&mut g, n, "spread", 180.0);
            float(&mut g, n, "speed", 30.0);
            float(&mut g, n, "gravity_y", -10.0);
            let c = collider(&mut g, n, kind, &[("bounce", 0.9), ("rotation_z", 30.0)]);
            param(&mut g, c, "inside", ParamValue::Bool(true));
            param(&mut g, c, "size", ParamValue::Vec3([2.0; 3]));
            run(&mut e, &g, n, 20, 0, 60);
            let all = alive(&e, n);
            assert_eq!(all.len(), 500);
            let (sin, cos) = 30f32.to_radians().sin_cos();
            for p in &all {
                let q = p.position;
                let local = [q[0] * cos + q[1] * sin, q[1] * cos - q[0] * sin, q[2]];
                let reach = if kind == 1 { distance(p) } else { local.iter().fold(0.0f32, |a, v| a.max(v.abs())) };
                assert!(reach <= 1.0 + 1e-3, "kind {kind}: {p:?}");
            }
        }
    }

    #[test]
    fn kill_removes_on_contact_and_only_then() {
        for kind in 0..3 {
            let Some(mut e) = engine() else { return };
            let mut g = new_history();
            let n = burst(&mut g, [0.0, 2.0, 0.0], 5);
            throw(&mut g, n, [0.0, -1.0, 0.0], 1.0);
            let c = collider(&mut g, n, kind, &[("radius", 0.5)]);
            param(&mut g, c, "kill", ParamValue::Bool(true));
            run(&mut e, &g, n, 60, 0, 80);
            assert_eq!(alive(&e, n).len(), 5, "kind {kind}, still above");
            run(&mut e, &g, n, 60, 81, 125);
            assert_eq!(alive(&e, n).len(), 0, "kind {kind}");
        }
    }

    #[test]
    fn a_collider_that_moves_over_particles_pushes_them_out() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let n = burst(&mut g, [0.0, 0.2, 0.0], 1);
        let wall = collider(&mut g, n, 0, &[("position_x", 50.0)]);
        param(&mut g, wall, "normal", ParamValue::Vec3([-1.0, 0.0, 0.0]));
        let c = collider(&mut g, wall, 1, &[("position_x", 10.0)]);
        run(&mut e, &g, n, 60, 0, 2);
        assert_eq!(alive(&e, n)[0].position, [0.0, 0.2, 0.0]);
        float(&mut g, c, "position_x", 0.0);
        run(&mut e, &g, n, 60, 3, 4);
        let p = alive(&e, n)[0];
        assert!((distance(&p) - 1.0).abs() < 1e-3 && p.position[1] > 0.99, "{p:?}");
        // The plane faces the other way: it holds them on its left.
        float(&mut g, wall, "position_x", -3.0);
        run(&mut e, &g, n, 60, 5, 6);
        assert!((alive(&e, n)[0].position[0] + 3.0).abs() < 1e-3);
    }

    #[test]
    fn the_basis_of_a_plane_is_orthonormal() {
        for y in [[0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.6, 0.0, 0.8]] {
            let b = basis(y);
            for i in 0..3 {
                for j in 0..3 {
                    let dot: f32 = (0..3).map(|k| b[i][k] * b[j][k]).sum();
                    assert!((dot - f32::from(u8::from(i == j))).abs() < 1e-6, "{b:?}");
                }
            }
        }
    }
}
