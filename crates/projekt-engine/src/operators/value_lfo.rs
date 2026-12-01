//! `value.lfo`: oscillator (sine, triangle, square, sawtooth).

use crate::{Context, Operator, Params, OpResult, operator};

#[derive(Default)]
struct Lfo;

impl Operator for Lfo {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let p = &ctx.params;
        let (f, amp) = (p.float("frequency"), p.float("amplitude"));
        let phase = (ctx.time * f).rem_euclid(1.0);
        let raw = match p.int("shape") {
            1 => 1.0 - 4.0 * (phase - 0.5).abs(),
            2 => {
                if phase < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            3 => 2.0 * phase - 1.0,
            _ => (phase * std::f32::consts::TAU).sin(),
        };
        Ok(OpResult::Value(raw * amp))
    }
}

operator!("value.lfo", Lfo);
