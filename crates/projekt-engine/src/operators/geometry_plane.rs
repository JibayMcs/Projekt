//! `geometry.plane`: subdivided plane on XZ.

use super::geometry_common::{GeometryNode, Producer, nonneg_int};
use crate::geometry::{self, Geometry};
use crate::{Context, operator};

#[derive(Default)]
struct Primitive;

impl Producer for Primitive {
    fn produce(&mut self, ctx: &Context<'_>) -> Result<Geometry, String> {
        let p = &ctx.params;
        Ok(Geometry::from_mesh(geometry::plane(
            p.float("width"),
            p.float("depth"),
            nonneg_int(p, "divisions_x"),
            nonneg_int(p, "divisions_z"),
        )))
    }
}

operator!("geometry.plane", GeometryNode<Primitive>);

#[cfg(test)]
mod tests {
    use super::super::geometry_common::tests::*;
    use crate::tests::*;
    use projekt_graph::ParamValue;

    #[test]
    fn the_plane_is_subdivided() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let n = add_node(&mut g, "geometry.plane");
        param(&mut g, n, "divisions_x", ParamValue::Int(3));
        param(&mut g, n, "divisions_z", ParamValue::Int(2));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let geo = e.geometry(n).expect("geometry");
        assert_eq!(geo.vertex_count(), 4 * 3);
        assert_eq!(geo.mesh.triangle_count(), 12);
    }
}
