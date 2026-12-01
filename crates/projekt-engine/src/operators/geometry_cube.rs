//! `geometry.cube`: cube or cuboid, subdividable faces.

use super::geometry_common::{GeometryNode, Producer, nonneg_int};
use crate::geometry::{self, Geometry};
use crate::{Context, operator};

#[derive(Default)]
struct Primitive;

impl Producer for Primitive {
    fn produce(&mut self, ctx: &Context<'_>) -> Result<Geometry, String> {
        let p = &ctx.params;
        Ok(Geometry::from_mesh(geometry::cube(
            [p.float("size_x"), p.float("size_y"), p.float("size_z")],
            nonneg_int(p, "divisions"),
        )))
    }
}

operator!("geometry.cube", GeometryNode<Primitive>);

#[cfg(test)]
mod tests {
    use super::super::geometry_common::tests::*;
    use crate::tests::*;

    #[test]
    fn the_cube_has_24_vertices_and_12_triangles() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let n = add_node(&mut g, "geometry.cube");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let geo = e.geometry(n).expect("geometry");
        assert_eq!((geo.vertex_count(), geo.mesh.triangle_count()), (24, 12));
        assert!(preview_drawn(&e, n));
    }
}
