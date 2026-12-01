//! `geometry.cylinder`: cylinder (radius, height, segments, divisions, caps).

use super::geometry_common::{GeometryNode, Producer, nonneg_int};
use crate::geometry::{self, Geometry};
use crate::{Context, operator};

#[derive(Default)]
struct Primitive;

impl Producer for Primitive {
    fn produce(&mut self, ctx: &Context<'_>) -> Result<Geometry, String> {
        let p = &ctx.params;
        Ok(Geometry::from_mesh(geometry::cylinder(
            p.float("radius"),
            p.float("height"),
            nonneg_int(p, "segments"),
            nonneg_int(p, "divisions"),
            p.bool("caps"),
        )))
    }
}

operator!("geometry.cylinder", GeometryNode<Primitive>);

#[cfg(test)]
mod tests {
    use super::super::geometry_common::tests::*;
    use crate::tests::*;
    use projekt_graph::ParamValue;

    #[test]
    fn the_cylinder_has_caps_by_default() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let n = add_node(&mut g, "geometry.cylinder");
        param(&mut g, n, "segments", ParamValue::Int(8));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.geometry(n).expect("geometry").vertex_count(), 9 * 2 + 2 * 10);
        param(&mut g, n, "caps", ParamValue::Bool(false));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.geometry(n).expect("geometry").vertex_count(), 9 * 2);
    }
}
