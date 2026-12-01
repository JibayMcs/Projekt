//! `output.spout`: publishes its input texture as a Spout sender (Windows only).
//!
//! The texture is converted to BGRA8 (the Spout format) at the output size and read back
//! asynchronously (`share::readback`); a dedicated thread fills a DX11 shared texture with it
//! (see `share::spout`: no direct GPU interop, one CPU round trip). Outside Windows, the node
//! says that Spout only exists there and still relays its input.

use crate::share::PixelLayout;
use crate::share::output::OutputCore;
use crate::share::spout::SpoutSender;
use crate::{Context, OpResult, Operator, Params, operator};

#[derive(Default)]
struct SpoutOutput {
    sender: Option<SpoutSender>,
    /// Name asked for (the sender may carry a suffix if it was taken).
    asked: String,
    core: OutputCore,
    info: Option<String>,
}

impl Operator for SpoutOutput {
    fn time_dependent(&self, params: &Params<'_>) -> bool {
        params.bool("active") && crate::share::spout::AVAILABLE
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        if !ctx.params.bool("active") {
            self.sender = None;
            self.core.reset();
            self.info = Some(projekt_i18n::t!("share.info.stopped"));
            return Ok(OpResult::Relay("input".into()));
        }
        let name = ctx.params.text("name");
        let name = if name.trim().is_empty() { "Projekt".to_string() } else { name.trim().to_string() };
        if self.sender.is_none() || self.asked != name {
            self.sender = None;
            self.core.reset();
            self.asked = name.clone();
            match SpoutSender::start(&name) {
                Ok(s) => self.sender = Some(s),
                Err(e) => {
                    self.info = Some(projekt_i18n::t!("share.info.stopped"));
                    return Err(e);
                }
            }
        }
        let sender = self.sender.as_mut().unwrap();
        self.core.run(ctx, PixelLayout::Bgra, sender)?;
        let status = sender.status();
        self.info = Some(projekt_i18n::t!(
            "node.output.spout.info.running",
            name = sender.name,
            size = self.core.size_text(),
            fps = format!("{:.0}", status.fps)
        ));
        if let Some(e) = status.error {
            return Err(e);
        }
        Ok(OpResult::Relay("input".into()))
    }

    fn info(&self) -> Option<String> {
        self.info.clone()
    }
}

operator!("output.spout", SpoutOutput);
