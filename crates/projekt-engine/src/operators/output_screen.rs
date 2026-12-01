//! `output.screen`: relays the texture of its input, without copying.

use crate::{Context, Operator, OpResult, operator};

#[derive(Default)]
struct ScreenOutput;

impl Operator for ScreenOutput {
    fn evaluate(&mut self, _ctx: &mut Context<'_>) -> Result<OpResult, String> {
        Ok(OpResult::Relay("input".into()))
    }
}

operator!("output.screen", ScreenOutput);
