//! `channels.limit`: bounds each channel between `min` and `max` (clamp, loop or mirror), then
//! quantises it to `step` (grid starting at `min`). The result always stays within the bounds.

use crate::{Context, OpResult, Operator, operator};

/// Bounds of the parameters: the smaller and the larger of the two.
fn bounds(min: f32, max: f32) -> (f32, f32) {
    (min.min(max), min.max(max))
}

/// Folds `value` into `[lo, hi]` according to `mode` (0: clamp, 1: loop, 2: mirror).
pub(crate) fn fold(value: f32, lo: f32, hi: f32, mode: i32) -> f32 {
    let span = hi - lo;
    if span <= 0.0 {
        return lo;
    }
    match mode {
        0 => value.clamp(lo, hi),
        1 => lo + (value - lo).rem_euclid(span),
        _ => {
            let period = 2.0 * span;
            let u = (value - lo).rem_euclid(period);
            lo + if u > span { period - u } else { u }
        }
    }
}

/// Quantises `value` to the grid `lo + k * step` (nearest point). `step <= 0` leaves it unchanged.
fn quantise(value: f32, lo: f32, step: f32) -> f32 {
    if step > 0.0 { lo + ((value - lo) / step).round() * step } else { value }
}

#[derive(Default)]
struct Limit;

impl Operator for Limit {
    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let (lo, hi) = bounds(ctx.params.float("min"), ctx.params.float("max"));
        let mode = ctx.params.int("mode");
        let step = ctx.params.float("step").max(0.0);
        let output = ctx
            .channels("input")
            .iter()
            .map(|(name, value)| {
                let folded = fold(*value, lo, hi, mode);
                (name.clone(), quantise(folded, lo, step).clamp(lo, hi))
            })
            .collect();
        Ok(OpResult::Channels(output))
    }
}

operator!("channels.limit", Limit);

#[cfg(test)]
mod tests {
    use super::{bounds, fold, quantise};

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-5
    }

    #[test]
    fn clamp_mode() {
        assert!(close(fold(1.5, 0.0, 1.0, 0), 1.0));
        assert!(close(fold(-0.5, 0.0, 1.0, 0), 0.0));
        assert!(close(fold(0.3, 0.0, 1.0, 0), 0.3));
    }

    #[test]
    fn loop_mode() {
        assert!(close(fold(1.25, 0.0, 1.0, 1), 0.25));
        assert!(close(fold(-0.25, 0.0, 1.0, 1), 0.75));
        assert!(close(fold(3.0, 0.0, 1.0, 1), 0.0));
    }

    #[test]
    fn mirror_mode() {
        assert!(close(fold(1.25, 0.0, 1.0, 2), 0.75));
        assert!(close(fold(2.5, 0.0, 1.0, 2), 0.5));
        assert!(close(fold(-0.25, 0.0, 1.0, 2), 0.25));
    }

    #[test]
    fn reversed_bounds_are_sorted() {
        assert_eq!(bounds(4.0, -2.0), (-2.0, 4.0));
    }

    #[test]
    fn empty_span_gives_the_bound() {
        assert!(close(fold(7.0, 2.0, 2.0, 1), 2.0));
    }

    #[test]
    fn quantise_to_step_from_min() {
        // Grid 0, 0.25, 0.5...: 0.3 -> 0.25 and 0.5 stays.
        assert!(close(quantise(0.3, 0.0, 0.25), 0.25));
        assert!(close(quantise(0.5, 0.0, 0.25), 0.5));
        // Grid starting at -1 with a step of 0.4: 0.5 is 3.75 steps away, rounded to 4 -> 0.6.
        assert!(close(quantise(0.5, -1.0, 0.4), 0.6));
        // No step: unchanged.
        assert!(close(quantise(0.37, 0.0, 0.0), 0.37));
    }
}
