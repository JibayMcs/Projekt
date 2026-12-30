//! `channels.camera3d`: channels `azimuth` (animated by the automatic rotation), `elevation`,
//! `distance`, `fov`, `target_x`, `target_y`, `target_z`, `roll`, `shift_x`,
//! `shift_y`. Connected to the `camera` input of a 3D node, it drives its camera; several nodes connected to the same 3D Camera look at the same
//! scene. With at least one key in `path` (see [`projekt_graph::camera`]), the channels follow that
//! trajectory on the project time instead of the parameters; the automatic rotation still adds to
//! the azimuth.

use crate::{Context, Operator, Params, OpResult, operator};
use projekt_graph::camera::{CameraKey, CameraSettings, parse_path, sample_path};

#[derive(Default)]
struct Camera3d {
    /// Last parsed text of `path` and its keys: the JSON is read again only when the text changes.
    cache: Option<(String, Vec<CameraKey>)>,
}

impl Camera3d {
    fn keys(&mut self, text: String) -> Result<&[CameraKey], String> {
        if self.cache.as_ref().is_none_or(|(t, _)| *t != text) {
            let keys = parse_path(&text)?;
            self.cache = Some((text, keys));
        }
        Ok(&self.cache.as_ref().expect("cache filled").1)
    }
}

impl Operator for Camera3d {
    fn time_dependent(&self, params: &Params<'_>) -> bool {
        if params.float("rotation") != 0.0 {
            return true;
        }
        let text = params.text("path");
        match &self.cache {
            Some((t, keys)) if *t == text => keys.len() >= 2,
            _ => parse_path(&text).is_ok_and(|keys| keys.len() >= 2),
        }
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let p = ctx.params;
        let keys = self.keys(p.text("path"))?;
        let mut settings = sample_path(keys, f64::from(ctx.time)).unwrap_or_else(|| CameraSettings {
            azimuth: p.float("azimuth"),
            elevation: p.float("elevation"),
            distance: p.float("distance"),
            fov: p.float("fov"),
            target_x: p.float("target_x"),
            target_y: p.float("target_y"),
            target_z: p.float("target_z"),
            roll: p.float("roll"),
            shift_x: p.float("shift_x"),
            shift_y: p.float("shift_y"),
        });
        settings.azimuth += p.float("rotation") * ctx.time;
        Ok(OpResult::Channels(CameraSettings::NAMES.iter().map(|n| n.to_string()).zip(settings.values()).collect()))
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

    #[test]
    fn the_channels_follow_the_keys_on_the_project_time() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "channels.camera3d");
        let path = r#"[{"t":1,"azimuth":170,"distance":2,"roll":0},{"t":3,"azimuth":-170,"distance":6,"roll":40}]"#;
        param(&mut g, c, "path", ParamValue::Text(path.into()));
        param(&mut g, c, "rotation", ParamValue::Float(10.0));
        let mut at = |time: f32| {
            e.evaluate(g.graph(), time, &[c]).unwrap();
            assert_eq!(e.error(c), None);
            let channel = |name: &str| e.channels(c).iter().find(|(n, _)| n == name).unwrap().1;
            [channel("azimuth"), channel("distance"), channel("roll")]
        };
        for (time, expected) in [(0.0, [170.0, 2.0, 0.0]), (2.0, [200.0, 4.0, 20.0]), (5.0, [-120.0, 6.0, 40.0])] {
            let got = at(time);
            assert!(got.iter().zip(expected).all(|(a, b)| (a - b).abs() < 1e-3), "t = {time}: {got:?}");
        }
        param(&mut g, c, "path", ParamValue::Text("[{".into()));
        e.evaluate(g.graph(), 0.0, &[c]).unwrap();
        assert!(e.error(c).is_some());
    }
}
