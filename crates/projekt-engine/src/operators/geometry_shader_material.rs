//! `geometry.shader_material`: applies a material written in WGSL to the input geometry. The code
//! defines `fn material(s: Surface) -> vec4<f32>` (the hook of `texture.render3d`, which returns the
//! base color here), reads `p1` to `p8`, `c1` and `c2`, and may write `emissive`. A compilation
//! error is carried by this node; the render keeps the last valid geometry.
//!
//! # Stable contract of the material shaders
//!
//! Shared by this node and by the `material` function of `geometry.material`. These names and
//! types are stable: a patch that uses them keeps working across versions.
//!
//! - `Surface`: `couleur: vec4<f32>`, `emission: vec3<f32>`, `rugosite: f32`, `position: vec3<f32>`,
//!   `normale: vec3<f32>`, `uv: vec2<f32>`, `temps: f32`, `instance_index: u32`,
//!   `instance_time: f32`, `instance_value: f32`.
//! - Textures (`texture_2d<f32>`, bound empty when nothing is connected): `color_tex`,
//!   `emission_tex`, `displacement_tex`, and the extra inputs `tex1` to `tex4`.
//! - Sampler: `smp: sampler` (linear).
//! - Helper: `sample_tex(t: texture_2d<f32>, uv: vec2<f32>) -> vec4<f32>` samples `t` at `uv`
//!   (mip 0, sampler `smp`), e.g. `sample_tex(tex1, s.uv)`.
//! - Values `p1` to `p8` (`f32`), colors `c1` and `c2` (`vec4<f32>`), and `emissive: vec3<f32>`
//!   (a variable added to the emission, unlit) for [`ShaderKind::Color`](crate::material::ShaderKind::Color).
//!
//! The contract is written in French in `docs/scene-3d.md` and in the user guide.

use std::rc::Rc;

use super::texture_render3d::validate_material_shader;
use crate::material::{Material, ShaderKind};
use crate::{Context, Operator, OpResult, operator};

/// The extra textures `tex1` to `tex4` of the shader (`None` when the input is not connected).
pub(crate) fn texture_inputs(ctx: &Context<'_>) -> [Option<wgpu::TextureView>; 4] {
    std::array::from_fn(|i| ctx.texture(&format!("tex{}", i + 1)).map(|t| t.view.clone()))
}

#[derive(Default)]
struct ShaderMaterial {
    /// Code last checked and its result: the check compiles the whole object module, far too
    /// slow to run on each change of a texture or of a value.
    checked: Option<(String, Result<(), String>)>,
}

impl Operator for ShaderMaterial {
    /// A material shader can read `s.temps` (the time): this node does not know, and the render
    /// node of the scene is time dependent as soon as a shader is present, so nothing is needed here.
    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let input = ctx.geometry_deferred("geometry").ok_or_else(|| projekt_i18n::t!("engine.geometry.input_without_geometry"))?;
        let p = ctx.params;
        let code = p.text("code");
        if self.checked.as_ref().is_none_or(|(c, _)| *c != code) {
            self.checked = Some((code.clone(), validate_material_shader(ctx.device, &code, ShaderKind::Color)));
        }
        if let Some((_, result)) = &self.checked {
            result.clone()?;
        }
        let e = p.color("emission_color");
        let k = p.float("emission_intensity").max(0.0);
        let mut shader_params = [0.0; 8];
        for (i, v) in shader_params.iter_mut().enumerate() {
            *v = p.float(&format!("p{}", i + 1));
        }
        let material = Material {
            color: p.color("color"),
            color_texture: ctx.texture("color").map(|t| t.view.clone()),
            emission: [e[0] * k, e[1] * k, e[2] * k],
            emission_texture: ctx.texture("emission").map(|t| t.view.clone()),
            roughness: p.float("roughness").clamp(0.0, 1.0),
            metallic: p.float("metallic").clamp(0.0, 1.0),
            displacement: p.float("displacement"),
            displacement_texture: ctx.texture("displacement").map(|t| t.view.clone()),
            shader_textures: texture_inputs(ctx),
            shader: (!code.trim().is_empty()).then_some(code),
            shader_kind: ShaderKind::Color,
            shader_params,
            shader_colors: [p.color("c1"), p.color("c2")],
            ..Default::default()
        };
        Ok(OpResult::Geometry(Rc::new(input.with_material(material).baking_from(input))))
    }
}

operator!("geometry.shader_material", ShaderMaterial);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn scene(g: &mut History, code: &str) -> (NodeId, NodeId) {
        let s = add_node(g, "geometry.sphere");
        let m = add_node(g, "geometry.shader_material");
        link(g, s, m, "geometry");
        param(g, m, "code", ParamValue::Text(code.into()));
        let r = add_node(g, "texture.render3d");
        param(g, r, "default_lighting", ParamValue::Bool(false));
        param(g, r, "halo", ParamValue::Float(0.0));
        param(g, r, "msaa", ParamValue::Int(0));
        param(g, r, "azimuth", ParamValue::Float(0.0));
        param(g, r, "elevation", ParamValue::Float(0.0));
        param(g, r, "distance", ParamValue::Float(6.0));
        param(g, r, "background", ParamValue::Color([0.0, 0.0, 0.0, 1.0]));
        link(g, m, r, "object1");
        (m, r)
    }

    const GLOW: &str = "fn material(s: Surface) -> vec4<f32> {\n    emissive = c1.rgb * p1;\n    return vec4<f32>(0.0, 0.0, 0.0, 1.0);\n}";

    #[test]
    fn the_values_and_colors_modulate_the_material() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (m, r) = scene(&mut g, GLOW);
        param(&mut g, m, "c1", ParamValue::Color([0.0, 1.0, 0.0, 1.0]));
        param(&mut g, m, "p1", ParamValue::Float(1.0));
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        assert_eq!(e.error(m), None);
        assert_eq!(e.error(r), None);
        assert_eq!(e.read_rgba8(r).unwrap().get_pixel(32, 18).0, [0, 255, 0, 255]);
        param(&mut g, m, "c1", ParamValue::Color([1.0, 0.0, 0.0, 1.0]));
        param(&mut g, m, "p1", ParamValue::Float(0.5));
        e.evaluate(g.graph(), 0.1, &[r]).unwrap();
        let p = e.read_rgba8(r).unwrap().get_pixel(32, 18).0;
        assert!((127..=128).contains(&p[0]) && p[1] == 0 && p[2] == 0, "{p:?}");
    }

    #[test]
    fn the_returned_color_is_the_base_color_of_the_surface() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (m, r) = scene(&mut g, "fn material(s: Surface) -> vec4<f32> { return vec4<f32>(0.0, 0.0, 1.0, 1.0); }");
        let sun = add_node(&mut g, "geometry.light");
        param(&mut g, sun, "type", ParamValue::Int(1));
        param(&mut g, sun, "direction", ParamValue::Vec3([0.0, 0.0, -1.0]));
        param(&mut g, m, "roughness", ParamValue::Float(1.0));
        link(&mut g, sun, r, "light1");
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        let p = e.read_rgba8(r).unwrap().get_pixel(32, 18).0;
        assert!(p[0] == 0 && p[1] == 0 && p[2] >= 250, "{p:?}");
    }

    /// A compilation error is shown by the node itself, with the lines of the entered code.
    #[test]
    fn a_compilation_error_is_carried_by_the_node() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (m, r) = scene(&mut g, GLOW);
        param(&mut g, m, "c1", ParamValue::Color([0.0, 1.0, 0.0, 1.0]));
        param(&mut g, m, "p1", ParamValue::Float(1.0));
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        assert_eq!(e.error(m), None);

        param(&mut g, m, "code", ParamValue::Text("fn material(s: Surface) -> vec4<f32> {\n    return unknown;\n}".into()));
        e.evaluate(g.graph(), 0.1, &[r]).unwrap();
        let message = e.error(m).expect("error on the shader material node").to_string();
        assert!(message.contains("unknown") && message.contains("wgsl:2:"), "{message}");
        // The render keeps its last valid image.
        assert_eq!(e.read_rgba8(r).unwrap().get_pixel(32, 18).0, [0, 255, 0, 255]);

        // The error goes away with the fix.
        param(&mut g, m, "code", ParamValue::Text(GLOW.into()));
        e.evaluate(g.graph(), 0.2, &[r]).unwrap();
        assert_eq!(e.error(m), None);
    }

    /// The extra input `tex1` is bound to the shader: the texel at the uv of the surface is the
    /// color of the object.
    #[test]
    fn the_extra_texture_tex1_is_read_by_the_shader() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (m, r) = scene(&mut g, "fn material(s: Surface) -> vec4<f32> {\n    emissive = sample_tex(tex1, s.uv).rgb;\n    return vec4<f32>(0.0, 0.0, 0.0, 1.0);\n}");
        let t = add_node(&mut g, "texture.color");
        param(&mut g, t, "color", ParamValue::Color([0.0, 1.0, 0.0, 1.0]));
        link(&mut g, t, m, "tex1");
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        assert_eq!(e.error(m), None);
        assert_eq!(e.read_rgba8(r).unwrap().get_pixel(32, 18).0, [0, 255, 0, 255]);
    }

    #[test]
    fn a_wrong_return_type_is_an_error_too() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (m, r) = scene(&mut g, "fn material(s: Surface) -> Surface { return s; }");
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        assert!(e.error(m).is_some(), "the contract is `-> vec4<f32>`");
    }
}
