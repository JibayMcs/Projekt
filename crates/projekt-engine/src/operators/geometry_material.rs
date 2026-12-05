//! `geometry.material`: applies a material to the input geometry. The linked textures
//! (color, emission, displacement) are read by the 3D Render node. The mesh stays shared.

use std::rc::Rc;

use crate::material::{Material, RenderMode};
use crate::{Context, Operator, OpResult, operator};

#[derive(Default)]
struct ApplyMaterial;

impl Operator for ApplyMaterial {
    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let input = ctx.geometry_deferred("geometry").ok_or_else(|| projekt_i18n::t!("engine.geometry.input_without_geometry"))?;
        let p = ctx.params;
        let e = p.color("emission_color");
        let k = p.float("emission_intensity").max(0.0);
        let shader = p.text("shader");
        let material = Material {
            color: p.color("color"),
            color_texture: ctx.texture("color").map(|t| t.view.clone()),
            emission: [e[0] * k, e[1] * k, e[2] * k],
            emission_texture: ctx.texture("emission").map(|t| t.view.clone()),
            roughness: p.float("roughness").clamp(0.0, 1.0),
            displacement: p.float("displacement"),
            displacement_texture: ctx.texture("displacement").map(|t| t.view.clone()),
            shader: (!shader.trim().is_empty()).then_some(shader),
            mode: match p.int("render_mode") {
                1 => RenderMode::Wireframe,
                2 => RenderMode::Points,
                _ => RenderMode::Surface,
            },
            wire_width: p.float("wire_width").clamp(0.5, 16.0),
            wire_color: {
                let c = p.color("wire_color");
                [c[0], c[1], c[2]]
            },
            wire_edges_only: p.bool("wire_edges_only"),
            point_size: p.float("point_size").clamp(1.0, 256.0),
            point_round: p.bool("point_round"),
            point_attenuation: p.float("point_attenuation").max(0.0),
            ..Default::default()
        };
        // Always a new value: a linked texture may have changed without the parameters
        // changing, and the render must re-read its views.
        Ok(OpResult::Geometry(Rc::new(input.with_material(material).baking_from(input))))
    }
}

operator!("geometry.material", ApplyMaterial);

#[cfg(test)]
mod tests {
    use super::super::geometry_common::tests::*;
    use crate::tests::*;
    use projekt_graph::ParamValue;

    #[test]
    fn the_material_is_applied_without_copying_the_mesh() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let s = add_node(&mut g, "geometry.sphere");
        let m = add_node(&mut g, "geometry.material");
        link(&mut g, s, m, "geometry");
        param(&mut g, m, "emission_intensity", ParamValue::Float(2.0));
        param(&mut g, m, "roughness", ParamValue::Float(0.1));
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_eq!(e.error(m), None);
        let (upstream, geo) = (e.geometry(s).unwrap().clone(), e.geometry(m).unwrap());
        assert!(std::rc::Rc::ptr_eq(&upstream.mesh, &geo.mesh));
        let mat = geo.material.as_ref().expect("material");
        assert_eq!(mat.emission, [2.0; 3]);
        assert!((mat.roughness - 0.1).abs() < 1e-6);
        assert!(mat.emits());
    }
}
