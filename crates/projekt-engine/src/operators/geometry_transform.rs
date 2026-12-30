//! `geometry.transform`: position, rotation (degrees, X then Y then Z) and scale of a
//! geometry. The mesh is shared with the input: only the instance matrices change.

use std::rc::Rc;

use super::geometry_common::{GeometryNode, Producer};
use crate::geometry::{Geometry, Instance, trs_matrix};
use crate::render3d::multiply;
use crate::{Context, operator};

#[derive(Default)]
struct Transformation;

impl Producer for Transformation {
    const INPUTS: &'static [&'static str] = &["input"];
    const PARTICLE_INPUTS: &'static [&'static str] = &["input"];

    fn produce(&mut self, ctx: &Context<'_>) -> Result<Geometry, String> {
        let input = ctx.geometry_deferred("input").ok_or_else(|| projekt_i18n::t!("engine.geometry.input_without_geometry"))?;
        let p = &ctx.params;
        let s = p.float("scale");
        let m = trs_matrix(
            [p.float("position_x"), p.float("position_y"), p.float("position_z")],
            [p.float("rotation_x"), p.float("rotation_y"), p.float("rotation_z")],
            [s * p.float("scale_x"), s * p.float("scale_y"), s * p.float("scale_z")],
        );
        let instances: Vec<_> = input.instances.iter().map(|i| Instance { matrix: multiply(&m, &i.matrix), ..*i }).collect();
        Ok(Geometry::with_instances(Rc::clone(&input.mesh), instances).inheriting_from(input).baking_from(input))
    }
}

operator!("geometry.transform", GeometryNode<Transformation>);

#[cfg(test)]
mod tests {
    use super::super::geometry_common::tests::*;
    use crate::geometry::transform_point;
    use crate::tests::*;
    use projekt_graph::ParamValue;
    use std::rc::Rc;

    #[test]
    fn the_transform_moves_the_instances_without_copying_the_mesh() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let cube = add_node(&mut g, "geometry.cube");
        let t = add_node(&mut g, "geometry.transform");
        link(&mut g, cube, t, "input");
        param(&mut g, t, "position_x", ParamValue::Float(3.0));
        param(&mut g, t, "rotation_z", ParamValue::Float(90.0));
        param(&mut g, t, "scale", ParamValue::Float(2.0));
        e.evaluate(g.graph(), 0.0, &[t]).unwrap();
        assert_eq!(e.error(t), None);
        let (a, b) = (e.geometry(cube).unwrap().clone(), e.geometry(t).unwrap().clone());
        assert!(Rc::ptr_eq(&a.mesh, &b.mesh), "the vertices are shared");
        // The point (1, 0, 0) is scaled (2), rotated 90 degrees around Z (0, 2, 0), then moved.
        let p = transform_point(&b.instances[0].matrix, [1.0, 0.0, 0.0]);
        assert!((p[0] - 3.0).abs() < 1e-5 && (p[1] - 2.0).abs() < 1e-5 && p[2].abs() < 1e-5, "{p:?}");
        assert!(preview_drawn(&e, t));
    }

    #[test]
    fn without_a_linked_input_the_node_is_in_error() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let t = add_node(&mut g, "geometry.transform");
        e.evaluate(g.graph(), 0.0, &[t]).unwrap();
        assert!(e.error(t).is_some_and(|m| m.contains("non reliée")));
    }
}
