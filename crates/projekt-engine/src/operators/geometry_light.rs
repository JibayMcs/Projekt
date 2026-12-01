//! `geometry.light`: a light (ambient, directional, point) carried by an empty geometry, to be
//! linked to a `light` input of the 3D Render node.

use std::rc::Rc;

use crate::material::{LightKind, Light};
use crate::{Context, Geometry, Operator, OpResult, operator};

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
        let light = Light {
            kind: match p.int("type") {
                0 => LightKind::Ambient,
                2 => LightKind::Point,
                _ => LightKind::Directional,
            },
            color: [c[0] * k, c[1] * k, c[2] * k],
            direction,
            position: p.vec3("position"),
            range: p.float("range").max(1e-3),
        };
        Ok(OpResult::Geometry(Rc::new(Geometry::from_light(light))))
    }
}

operator!("geometry.light", LightNode);
