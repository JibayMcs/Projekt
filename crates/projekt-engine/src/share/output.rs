//! Common part of the sharing outputs (`output.ndi`, `output.spout`, `output.v4l2loopback`):
//! output size, cadence, asynchronous readback, frames handed to the sink's thread.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use super::pixels::{Frame, PixelLayout, output_size};
use super::readback::Readback;
use crate::Context;

/// Where the frames of an output go: a handle on a dedicated thread. `send` never blocks (a
/// frame arriving while the previous one is still being sent replaces it).
pub(crate) trait Sink {
    fn send(&mut self, frame: Frame, fps: f32);
}

/// Readback, cadence and measurement of one output node.
#[derive(Default)]
pub(crate) struct OutputCore {
    readback: Readback,
    last_encode: Option<Instant>,
    /// Output size of the last encoded frame.
    pub size: Option<(u32, u32)>,
    /// Instants of the frames handed to the sink over the last second.
    handed: VecDeque<Instant>,
}

impl OutputCore {
    /// Frame rate asked by the `fps` parameter (1 to 240).
    pub fn rate(ctx: &Context<'_>) -> f32 {
        let f = ctx.params.float("fps");
        if f.is_finite() { f.clamp(1.0, 240.0) } else { 60.0 }
    }

    /// One evaluation: hands the frame read back since the previous one to `sink`, then encodes
    /// the readback of the `input` texture if the cadence allows it.
    pub fn run(&mut self, ctx: &mut Context<'_>, layout: PixelLayout, sink: &mut dyn Sink) -> Result<(), String> {
        let fps = Self::rate(ctx);
        let now = Instant::now();
        if let Some(frame) = self.readback.collect(ctx.device) {
            sink.send(frame, fps);
            self.handed.push_back(now);
        }
        while self.handed.front().is_some_and(|t| now.duration_since(*t) > Duration::from_secs(1)) {
            self.handed.pop_front();
        }
        let Some(input) = ctx.texture("input") else { return Ok(()) };
        let (view, input_size) = (input.view.clone(), (input.width, input.height));
        // A little early rather than a frame late: the render loop does not tick exactly.
        let period = Duration::from_secs_f32(0.9 / fps);
        if self.last_encode.is_some_and(|t| now.duration_since(t) < period) {
            return Ok(());
        }
        let size = output_size(input_size, ctx.params.int("width"), ctx.params.int("height"), layout);
        if self.readback.encode(ctx, &view, size, layout)? {
            self.last_encode = Some(now);
            self.size = Some(size);
        }
        Ok(())
    }

    /// Frames handed to the sink over the last second.
    pub fn measured_fps(&self) -> usize {
        self.handed.len()
    }

    /// Forgets the frames in flight (the output stopped or changed destination).
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Size as text, `1920x1080`, or `--` before the first frame.
    pub fn size_text(&self) -> String {
        self.size.map_or_else(|| "--".into(), |(w, h)| format!("{w}x{h}"))
    }
}
