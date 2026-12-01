//! `output.ndi`: sends its input texture as a named NDI source on the local network.
//!
//! The texture is converted to RGBA8 at the output size and read back asynchronously
//! (`share::readback`, one frame of latency); a dedicated thread hands it to the NDI runtime,
//! which is loaded at run time (docs/partage-video.md). Without the runtime, the node carries
//! a clear error and still relays its input.

use crate::share::ndi::NdiSender;
use crate::share::output::OutputCore;
use crate::share::PixelLayout;
use crate::{Context, OpResult, Operator, Params, operator};

#[derive(Default)]
struct NdiOutput {
    sender: Option<NdiSender>,
    core: OutputCore,
    info: Option<String>,
}

impl Operator for NdiOutput {
    fn time_dependent(&self, params: &Params<'_>) -> bool {
        params.bool("active")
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
        if self.sender.as_ref().is_none_or(|s| s.name != name) {
            self.sender = None;
            self.core.reset();
            match NdiSender::start(&name) {
                Ok(s) => self.sender = Some(s),
                Err(e) => {
                    self.info = Some(projekt_i18n::t!("share.info.stopped"));
                    return Err(e);
                }
            }
        }
        let sender = self.sender.as_mut().unwrap();
        self.core.run(ctx, PixelLayout::Rgba, sender)?;
        let status = sender.status();
        self.info = Some(projekt_i18n::t!(
            "node.output.ndi.info.running",
            name = name,
            size = self.core.size_text(),
            fps = self.core.measured_fps(),
            receivers = status.connections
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

operator!("output.ndi", NdiOutput);
