//! `geometry.sphere`: sphere (radius, segments, rings), seamless uv.

use super::geometry_common::{GeometryNode, Producer, nonneg_int};
use crate::geometry::{self, Geometry};
use crate::{Context, operator};

#[derive(Default)]
struct Primitive;

impl Producer for Primitive {
    fn produce(&mut self, ctx: &Context<'_>) -> Result<Geometry, String> {
        let p = &ctx.params;
        Ok(Geometry::from_mesh(geometry::sphere(
            p.float("radius"),
            nonneg_int(p, "segments"),
            nonneg_int(p, "rings"),
        )))
    }
}

operator!("geometry.sphere", GeometryNode<Primitive>);

#[cfg(test)]
mod tests {
    use super::super::geometry_common::tests::*;
    use crate::tests::*;
    use projekt_graph::ParamValue;

    #[test]
    fn the_sphere_has_its_vertices_and_its_preview() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let s = add_node(&mut g, "geometry.sphere");
        param(&mut g, s, "segments", ParamValue::Int(10));
        param(&mut g, s, "rings", ParamValue::Int(5));
        e.evaluate(g.graph(), 0.0, &[s]).unwrap();
        assert_eq!(e.error(s), None);
        let geo = e.geometry(s).expect("geometry");
        assert_eq!(geo.vertex_count(), 11 * 6);
        assert_eq!(geo.instance_count(), 1);
        assert!(preview_drawn(&e, s), "the preview must show the sphere");
    }
}
