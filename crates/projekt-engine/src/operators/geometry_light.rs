//! `geometry.light`: a light (ambient, directional, point, spot) carried by an empty geometry, to
//! be linked to a `light` input of the 3D Render node. Directional and spot lights can cast
//! shadows (see [`ShadowSettings`]).

use std::rc::Rc;

use crate::material::{LightKind, Light, ShadowSettings};
use crate::{Context, Geometry, Operator, OpResult, operator};

/// Side of the shadow map for each choice of `shadow_resolution`.
const SHADOW_RESOLUTIONS: [u32; 4] = [512, 1024, 2048, 4096];

#[derive(Default)]
struct LightNode;

impl Operator for LightNode {
    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let p = ctx.params;
        let c = p.color("color");
        let k = p.float("intensity").max(0.0);
        let d = p.vec3("direction");
        let length = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        let direction = if length > 1e-9 { [d[0] / length, d[1] / length, d[2] / length] } else { [0.0, -1.0, 0.0] };
        let resolution = SHADOW_RESOLUTIONS[p.int("shadow_resolution").clamp(0, 3) as usize];
        let light = Light {
            kind: match p.int("type") {
                0 => LightKind::Ambient,
                2 => LightKind::Point,
                3 => LightKind::Spot,
                _ => LightKind::Directional,
            },
            color: [c[0] * k, c[1] * k, c[2] * k],
            direction,
            position: p.vec3("position"),
            range: p.float("range").max(1e-3),
            spot_angle: p.float("spot_angle").clamp(1.0, 89.0),
            spot_blend: p.float("spot_blend").clamp(0.0, 1.0),
            shadow: ShadowSettings {
                cast: p.bool("cast_shadows"),
                resolution,
                softness: p.float("shadow_softness").clamp(0.0, 8.0),
                bias: p.float("shadow_bias").max(0.0),
            },
        };
        Ok(OpResult::Geometry(Rc::new(Geometry::from_light(light))))
    }
}

operator!("geometry.light", LightNode);
