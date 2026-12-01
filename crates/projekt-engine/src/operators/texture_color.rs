//! `texture.color`: the output texture is cleared with the chosen color.

use crate::{Context, Operator, OpResult, operator};

#[derive(Default)]
struct Color;

impl Operator for Color {
    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        let c = ctx.params.color("color");
        ctx.clear(&output.view, c);
        Ok(OpResult::Image)
    }
}

operator!("texture.color", Color);
