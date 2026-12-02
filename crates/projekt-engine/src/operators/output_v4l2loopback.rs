//! `output.v4l2loopback`: writes its input texture into a v4l2loopback device `/dev/videoN`
//! (Linux only), a virtual webcam for OBS, a browser or a video call.
//!
//! The texture is converted to YUYV on the GPU at the output size (even width), read back
//! asynchronously and written by a dedicated thread (see `share::v4l2`). Without a loopback
//! device, the node says how to create one and still relays its input.

use crate::share::PixelLayout;
use crate::share::output::OutputCore;
use crate::share::v4l2::{self, LoopbackWriter};
use crate::{Context, OpResult, Operator, Params, operator};

#[derive(Default)]
struct LoopbackOutput {
    writer: Option<LoopbackWriter>,
    /// Start of the current writer: after an error, a new one is tried every two seconds.
    started: Option<std::time::Instant>,
    core: OutputCore,
    info: Option<String>,
}

impl Operator for LoopbackOutput {
    fn time_dependent(&self, params: &Params<'_>) -> bool {
        params.bool("active") && v4l2::AVAILABLE
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        if !ctx.params.bool("active") {
            self.writer = None;
            self.core.reset();
            self.info = Some(projekt_i18n::t!("share.info.stopped"));
            return Ok(OpResult::Relay("input".into()));
        }
        if !v4l2::AVAILABLE {
            self.info = None;
            return Err(v4l2::unsupported());
        }
        let wanted = ctx.params.text("device");
        let devices = v4l2::devices();
        let Some(device) = v4l2::resolve(&wanted, &devices) else {
            self.writer = None;
            self.core.reset();
            let list = devices.iter().map(|d| format!("{} ({})", d.path, d.name)).collect::<Vec<_>>().join(", ");
            self.info = Some(if list.is_empty() {
                projekt_i18n::t!("node.output.v4l2loopback.info.none")
            } else {
                projekt_i18n::t!("node.output.v4l2loopback.info.devices", list = list)
            });
            return Err(if wanted.trim().is_empty() {
                projekt_i18n::t!("share.v4l2.error.no_device")
            } else {
                projekt_i18n::t!("share.v4l2.error.unavailable", device = wanted.trim())
            });
        };
        if self.writer.as_ref().is_none_or(|w| w.path != device.path) {
            self.core.reset();
            self.writer = Some(LoopbackWriter::start(&device.path)?);
            self.started = Some(std::time::Instant::now());
        }
        let writer = self.writer.as_mut().unwrap();
        self.core.run(ctx, PixelLayout::Yuyv, writer)?;
        let status = writer.status();
        self.info = Some(projekt_i18n::t!(
            "node.output.v4l2loopback.info.running",
            device = device.path,
            size = self.core.size_text(),
            fps = self.core.measured_fps()
        ));
        if let Some(e) = status.error {
            // The device may be gone or busy: try again from scratch a little later.
            if self.started.is_none_or(|t| t.elapsed() > std::time::Duration::from_secs(2)) {
                self.writer = None;
            }
            return Err(e);
        }
        Ok(OpResult::Relay("input".into()))
    }

    fn info(&self) -> Option<String> {
        self.info.clone()
    }
}

operator!("output.v4l2loopback", LoopbackOutput);
