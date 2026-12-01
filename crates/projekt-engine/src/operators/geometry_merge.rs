//! `geometry.merge`: combines up to four geometries into a single mesh (instances applied to
//! the vertices; their color is not kept).

use super::geometry_common::{GeometryNode, Producer};
use crate::geometry::{self, Geometry};
use crate::{Context, operator};

#[derive(Default)]
struct Merge;

impl Producer for Merge {
    const INPUTS: &'static [&'static str] = &["a", "b", "c", "d"];

    fn produce(&mut self, ctx: &Context<'_>) -> Result<Geometry, String> {
        let parts: Vec<&Geometry> = Self::INPUTS.iter().filter_map(|p| ctx.geometry(p).map(|g| &**g)).collect();
        if parts.is_empty() {
            return Err(projekt_i18n::t!("engine.geometry.nothing_to_merge"));
        }
        geometry::merge(&parts)
    }
}

operator!("geometry.merge", GeometryNode<Merge>);

#[cfg(test)]
mod tests {
    use super::super::geometry_common::tests::*;
    use crate::tests::*;
    use projekt_graph::ParamValue;

    #[test]
    fn merge_adds_up_the_vertices_of_the_linked_inputs() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let cube = add_node(&mut g, "geometry.cube");
        let plane = add_node(&mut g, "geometry.plane");
        param(&mut g, plane, "divisions_x", ParamValue::Int(2));
        param(&mut g, plane, "divisions_z", ParamValue::Int(2));
        let f = add_node(&mut g, "geometry.merge");
        link(&mut g, cube, f, "a");
        e.evaluate(g.graph(), 0.0, &[f]).unwrap();
        assert_eq!(e.geometry(f).unwrap().vertex_count(), 24);
        link(&mut g, plane, f, "b");
        e.evaluate(g.graph(), 0.0, &[f]).unwrap();
        assert_eq!(e.error(f), None);
        let geo = e.geometry(f).unwrap();
        assert_eq!(geo.vertex_count(), 24 + 9);
        assert_eq!(geo.mesh.triangle_count(), 12 + 8);
        assert!(preview_drawn(&e, f));
    }
}
