//! `channels.noise`: smooth 1D noise (interpolated value noise), bounded to `[-amplitude, amplitude]`.
//! Deterministic as a function of time and seed.

use crate::{Context, Operator, OpResult, operator};

#[derive(Default)]
struct Noise;

/// Pseudo-random value in [-1, 1] at integer point `i` for the seed `seed`.
fn value_at_point(i: i64, seed: u32) -> f32 {
    let mut h = (i as u32).wrapping_mul(0x9E37_79B1) ^ seed.wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    h as f32 / u32::MAX as f32 * 2.0 - 1.0
}

/// Interpolated value noise as a function of `x` (S-curve interpolation between integer points).
fn noise(x: f32, seed: u32) -> f32 {
    let i = x.floor();
    let f = x - i;
    let s = f * f * (3.0 - 2.0 * f);
    let (a, b) = (value_at_point(i as i64, seed), value_at_point(i as i64 + 1, seed));
    a + (b - a) * s
}

impl Operator for Noise {
    fn time_dependent(&self, _params: &crate::Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let p = ctx.params;
        let seed = p.int("seed").max(0) as u32;
        let v = noise(ctx.time * p.float("speed"), seed) * p.float("amplitude");
        Ok(OpResult::Channels(vec![("noise".to_string(), v)]))
    }
}

operator!("channels.noise", Noise);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn channel(e: &crate::Engine, n: NodeId) -> f32 {
        e.channels(n).iter().find(|(k, _)| k == "noise").unwrap().1
    }

    #[test]
    fn bounded_deterministic_and_varying() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let b = add_node(&mut g, "channels.noise");
        param(&mut g, b, "amplitude", ParamValue::Float(2.0));
        let mut values = Vec::new();
        for k in 0..50 {
            let t = k as f32 * 0.37;
            e.evaluate(g.graph(), t, &[b]).unwrap();
            let v = channel(&e, b);
            assert!(v.abs() <= 2.0, "{v}");
            values.push(v);
        }
        assert!(values.windows(2).any(|w| w[0] != w[1]));
        e.evaluate(g.graph(), 0.37 * 7.0, &[b]).unwrap();
        assert_eq!(channel(&e, b), values[7]);
    }

    #[test]
    fn zero_amplitude_gives_zero_and_seed_changes_the_noise() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let b = add_node(&mut g, "channels.noise");
        param(&mut g, b, "amplitude", ParamValue::Float(0.0));
        e.evaluate(g.graph(), 1.3, &[b]).unwrap();
        assert_eq!(channel(&e, b), 0.0);
        param(&mut g, b, "amplitude", ParamValue::Float(1.0));
        e.evaluate(g.graph(), 1.3, &[b]).unwrap();
        let without_seed = channel(&e, b);
        crate::tests::int(&mut g, b, "seed", 42);
        e.evaluate(g.graph(), 1.3, &[b]).unwrap();
        assert_ne!(channel(&e, b), without_seed);
    }
}
