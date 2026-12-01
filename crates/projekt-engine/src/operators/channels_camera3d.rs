//! `channels.camera3d`: channels `azimuth` (animated by the automatic rotation), `elevation`,
//! `distance`, `fov`, `target_x`, `target_y`, `target_z`. Connected to the `camera` input of a 3D
//! node, it drives its camera; several nodes connected to the same 3D Camera look at the same scene.

use crate::{Context, Operator, Params, OpResult, operator};

#[derive(Default)]
struct Camera3d;

impl Operator for Camera3d {
    fn time_dependent(&self, params: &Params<'_>) -> bool {
        params.float("rotation") != 0.0
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let p = ctx.params;
        Ok(OpResult::Channels(vec![
            (
                "azimuth".to_string(),
                p.float("azimuth") + p.float("rotation") * ctx.time,
            ),
            ("elevation".to_string(), p.float("elevation")),
            ("distance".to_string(), p.float("distance")),
            ("fov".to_string(), p.float("fov")),
            ("target_x".to_string(), p.float("target_x")),
            ("target_y".to_string(), p.float("target_y")),
            ("target_z".to_string(), p.float("target_z")),
        ]))
    }
}

operator!("channels.camera3d", Camera3d);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    #[test]
    fn automatic_rotation_animates_the_azimuth() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "channels.camera3d");
        param(&mut g, c, "azimuth", ParamValue::Float(10.0));
        param(&mut g, c, "rotation", ParamValue::Float(90.0));
        e.evaluate(g.graph(), 2.0, &[c]).unwrap();
        let channel = |name: &str| e.channels(c).iter().find(|(n, _)| n == name).unwrap().1;
        assert!((channel("azimuth") - 190.0).abs() < 1e-3, "{}", channel("azimuth"));
        assert!((channel("distance") - 3.0).abs() < 1e-3);
    }
}
