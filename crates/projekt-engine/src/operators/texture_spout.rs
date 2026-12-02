//! `texture.spout`: image of a Spout sender of this machine (Windows only).
//!
//! The sender list and the reception run on dedicated threads (`share::spout`): the DX11
//! shared texture of the sender is copied and read on the CPU there, the render thread only
//! uploads the last frame. A sender that is not running is "(indisponible)" and the node
//! reconnects by itself. Outside Windows, the node says that Spout only exists there.
//! Channels `fps` and `connected`.

use crate::share::input::FrameInput;
use crate::share::spout::{self, SpoutReceiver};
use crate::{Context, OpResult, Operator, Params, operator};

#[derive(Default)]
struct SpoutInput {
    receiver: Option<SpoutReceiver>,
    display: FrameInput,
    info: Option<String>,
    idle: bool,
}

impl Operator for SpoutInput {
    fn time_dependent(&self, params: &Params<'_>) -> bool {
        params.bool("active") && spout::AVAILABLE
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?.texture.clone();
        if !ctx.params.bool("active") {
            self.receiver = None;
            self.idle = true;
            self.info = Some(projekt_i18n::t!("share.info.stopped"));
            return Ok(self.display.finish(&output, false, [0.0, 0.0]));
        }
        if !spout::AVAILABLE {
            self.idle = true;
            self.info = None;
            return self.display.fail(&output, spout::unsupported());
        }
        let wanted = ctx.params.text("source").trim().to_string();
        let senders = spout::senders();
        let list = if senders.is_empty() { projekt_i18n::t!("share.info.none") } else { senders.join(", ") };
        let target = if wanted.is_empty() { senders.first().cloned() } else { Some(wanted.clone()) };
        let Some(target) = target else {
            self.receiver = None;
            self.idle = true;
            self.info = Some(projekt_i18n::t!("share.info.sources", list = list));
            return self.display.fail(&output, projekt_i18n::t!("node.texture.spout.error.no_source"));
        };
        if self.receiver.as_ref().is_none_or(|r| r.sender != target) {
            self.receiver = Some(SpoutReceiver::start(&target)?);
        }
        let receiver = self.receiver.as_ref().unwrap();
        let status = receiver.status();
        let streaming = receiver.streaming();
        let mut new_frame = false;
        if receiver.sequence() != self.display.sequence
            && let Some(f) = receiver.latest()
        {
            let sequence = receiver.sequence();
            self.display.upload(ctx, &f, sequence)?;
            new_frame = true;
        }
        let size = self.receiver.as_ref().and_then(|r| r.latest()).map(|f| format!("{}x{}", f.width, f.height));
        self.info = Some(if streaming {
            projekt_i18n::t!("share.info.receiving", source = target, size = size.unwrap_or_default(), fps = format!("{:.0}", status.fps))
        } else {
            projekt_i18n::t!("share.info.sources", list = list)
        });
        let missing = !streaming && !senders.contains(&target);
        let error = status.error.or_else(|| missing.then(|| projekt_i18n::t!("node.texture.spout.error.unavailable", name = target)));
        if let Some(e) = error {
            self.idle = true;
            return self.display.fail(&output, e);
        }
        self.idle = false;
        let drew = self.display.draw(ctx, new_frame)?;
        let channels = [if streaming { status.fps } else { 0.0 }, f32::from(u8::from(streaming))];
        Ok(self.display.finish(&output, drew, channels))
    }

    fn info(&self) -> Option<String> {
        self.info.clone()
    }

    fn ready(&self) -> bool {
        self.display.shown() || self.idle
    }
}

operator!("texture.spout", SpoutInput);

#[cfg(all(test, not(windows)))]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    /// Outside Windows, both Spout nodes say so, without panicking.
    #[test]
    fn spout_nodes_say_they_need_windows() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let color = add_node(&mut g, "texture.color");
        let out = add_node(&mut g, "output.spout");
        link(&mut g, color, out, "input");
        let input = add_node(&mut g, "texture.spout");
        param(&mut g, input, "source", ParamValue::Text("Resolume".into()));
        for t in 0..2 {
            e.evaluate(g.graph(), t as f32, &[out, input]).unwrap();
        }
        assert!(e.error(out).is_some_and(|m| m.contains("Windows")), "{:?}", e.error(out));
        assert!(e.error(input).is_some_and(|m| m.contains("Windows")), "{:?}", e.error(input));
    }
}
