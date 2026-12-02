//! `texture.remap`: each pixel of `input` is read at the UV position given by `map` (R = u,
//! G = v), mixed with the identity (the pixel's own position) by `strength`.

use crate::{Context, Fullscreen, Uniforms, fullscreen};

struct Remap;

impl Fullscreen for Remap {
    const INPUTS: &'static [&'static str] = &["input", "map"];
    // u.p.x = strength (0 keeps the image, 1 follows the map).
    const FRAGMENT: &'static str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let m = textureSampleLevel(map, smp, in.uv, 0.0);
    let target_uv = vec2<f32>(m.r, m.g);
    let uv = clamp(mix(in.uv, target_uv, u.p.x), vec2<f32>(0.0), vec2<f32>(1.0));
    return textureSampleLevel(input, smp, uv, 0.0);
}
"#;

    fn uniforms(ctx: &Context<'_>) -> Uniforms {
        Uniforms::p([ctx.params.float("strength"), 0.0, 0.0, 0.0])
    }
}

fullscreen!("texture.remap", Remap);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    /// Remap node and its gradient source.
    fn remap(g: &mut History, strength: f32, map: Option<[f32; 4]>) -> (NodeId, NodeId) {
        let source = add_node(g, "texture.gradient");
        let n = add_node(g, "texture.remap");
        link(g, source, n, "input");
        param(g, n, "strength", ParamValue::Float(strength));
        if let Some(c) = map {
            let m = add_node(g, "texture.color");
            param(g, m, "color", ParamValue::Color(c));
            link(g, m, n, "map");
        }
        (n, source)
    }

    /// Strength 0 keeps the image whatever the map.
    #[test]
    fn zero_strength_is_the_identity() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (n, source) = remap(&mut g, 0.0, Some([0.9, 0.1, 0.0, 1.0]));
        e.evaluate(g.graph(), 0.0, &[n, source]).unwrap();
        assert_eq!(e.read_rgba8(n).unwrap().as_raw(), e.read_rgba8(source).unwrap().as_raw());
    }

    /// A constant map at the centre samples the same point for every pixel: a flat image.
    #[test]
    fn a_map_at_the_centre_gives_a_flat_image() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (n, _) = remap(&mut g, 1.0, Some([0.5, 0.5, 0.0, 1.0]));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let img = e.read_rgba8(n).unwrap();
        let first = img.get_pixel(0, 0).0;
        for p in img.pixels() {
            assert!(p.0.iter().zip(first).all(|(a, b)| approx_eq(*a, b)), "{:?} != {first:?}", p.0);
        }
    }

    #[test]
    fn an_unconnected_map_is_an_error() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (n, _) = remap(&mut g, 1.0, None);
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.error(n).is_some());
    }
}
