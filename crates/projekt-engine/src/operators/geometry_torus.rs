//! `geometry.torus`: torus (radius, tube radius, segments, sections).

use super::geometry_common::{GeometryNode, Producer, nonneg_int};
use crate::geometry::{self, Geometry};
use crate::{Context, operator};

#[derive(Default)]
struct Primitive;

impl Producer for Primitive {
    fn produce(&mut self, ctx: &Context<'_>) -> Result<Geometry, String> {
        let p = &ctx.params;
        Ok(Geometry::from_mesh(geometry::torus(
            p.float("radius"),
            p.float("tube_radius"),
            nonneg_int(p, "segments"),
            nonneg_int(p, "sections"),
        )))
    }
}

operator!("geometry.torus", GeometryNode<Primitive>);

#[cfg(test)]
mod tests {
    use super::super::geometry_common::tests::*;
    use crate::tests::*;
    use projekt_graph::ParamValue;

    #[test]
    fn the_torus_has_its_vertices() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let n = add_node(&mut g, "geometry.torus");
        param(&mut g, n, "segments", ParamValue::Int(12));
        param(&mut g, n, "sections", ParamValue::Int(6));
        param(&mut g, n, "preview_mode", ParamValue::Int(1));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.error(n), None);
        assert_eq!(e.geometry(n).expect("geometry").vertex_count(), 13 * 7);
        assert!(preview_drawn(&e, n), "wireframe preview");
    }
}
