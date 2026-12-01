//! `texture.ndi`: image of an NDI source of the network, chosen among the discovered sources.
//!
//! Discovery and reception run on dedicated threads (`share::ndi`); the render thread only
//! uploads the last frame received. A source that is not on the network is "(indisponible)"
//! and the node reconnects by itself when it comes back. Channels `fps` and `connected`.

use crate::share::input::FrameInput;
use crate::share::ndi::{self, NdiReceiver};
use crate::{Context, OpResult, Operator, Params, operator};

#[derive(Default)]
struct NdiInput {
    receiver: Option<NdiReceiver>,
    display: FrameInput,
    info: Option<String>,
    /// No frame can come for now (error, stopped, no source): `ready` does not wait.
    idle: bool,
}

impl Operator for NdiInput {
    fn time_dependent(&self, params: &Params<'_>) -> bool {
        params.bool("active")
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?.texture.clone();
        if !ctx.params.bool("active") {
            self.receiver = None;
            self.idle = true;
            self.info = Some(projekt_i18n::t!("share.info.stopped"));
            return Ok(self.display.finish(&output, false, [0.0, 0.0]));
        }
        if let Err(e) = ndi::library() {
            self.idle = true;
            self.info = None;
            return self.display.fail(&output, e);
        }
        let wanted = ctx.params.text("source").trim().to_string();
        let sources = ndi::sources();
        let list = if sources.is_empty() { projekt_i18n::t!("share.info.none") } else { sources.join(", ") };
        // Empty: the first source found. A named source is received even before discovery sees
        // it (NDI finds it by name), but it is reported unavailable once discovery settled.
        let target = if wanted.is_empty() { sources.first().cloned() } else { Some(wanted.clone()) };
        let Some(target) = target else {
            self.receiver = None;
            self.idle = ndi::discovery_settled();
            self.info = Some(projekt_i18n::t!("share.info.sources", list = list));
            return self.display.fail(&output, projekt_i18n::t!("node.texture.ndi.error.no_source"));
        };
        if self.receiver.as_ref().is_none_or(|r| r.source != target) {
            self.receiver = Some(NdiReceiver::start(&target)?);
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
        let missing = !streaming && ndi::discovery_settled() && !sources.contains(&target);
        let error = status.error.or_else(|| missing.then(|| projekt_i18n::t!("node.texture.ndi.error.unavailable", name = target)));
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

operator!("texture.ndi", NdiInput);

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn channel(e: &crate::Engine, n: NodeId, name: &str) -> f32 {
        e.channels(n).iter().find(|(c, _)| c == name).map_or(-1.0, |(_, v)| *v)
    }

    /// Without the NDI runtime, both nodes carry the clear error and nothing panics; with it,
    /// a source sent by `output.ndi` is received by `texture.ndi` on this machine.
    #[test]
    fn ndi_send_then_receive_or_clear_error_without_runtime() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let color = add_node(&mut g, "texture.color");
        param(&mut g, color, "color", ParamValue::Color([1.0, 0.5, 0.0, 1.0]));
        let out = add_node(&mut g, "output.ndi");
        let name = format!("projekt-test-{}", std::process::id());
        param(&mut g, out, "name", ParamValue::Text(name.clone()));
        link(&mut g, color, out, "input");
        let input = add_node(&mut g, "texture.ndi");
        param(&mut g, input, "tex_format", ParamValue::Int(1));
        param(&mut g, input, "fit", ParamValue::Int(2));
        let mut t = 0.0;
        e.evaluate(g.graph(), t, &[out, input]).unwrap();
        if let Err(missing) = crate::share::ndi::library() {
            eprintln!("NDI send/receive test skipped: {missing}");
            assert!(missing.contains("NDI"), "{missing}");
            assert_eq!(e.error(out), Some(missing.as_str()));
            t += 1.0;
            e.evaluate(g.graph(), t, &[out, input]).unwrap();
            assert_eq!(e.error(input), Some(missing.as_str()));
            assert_ne!(channel(&e, input, "connected"), 1.0);
            return;
        }
        // The full name of a local source is `MACHINE (name)`.
        let start = Instant::now();
        let mut full = None;
        while start.elapsed() < Duration::from_secs(15) && full.is_none() {
            t += 1.0 / 60.0;
            e.evaluate(g.graph(), t, &[out]).unwrap();
            full = crate::share::ndi::sources().into_iter().find(|s| s.ends_with(&format!("({name})")));
            std::thread::sleep(Duration::from_millis(16));
        }
        let full = full.expect("local NDI source discovered");
        param(&mut g, input, "source", ParamValue::Text(full));
        while start.elapsed() < Duration::from_secs(30) && channel(&e, input, "connected") != 1.0 {
            t += 1.0 / 60.0;
            e.evaluate(g.graph(), t, &[out, input]).unwrap();
            std::thread::sleep(Duration::from_millis(16));
        }
        assert_eq!(channel(&e, input, "connected"), 1.0, "{:?}", e.error(input));
        for _ in 0..5 {
            t += 1.0 / 60.0;
            e.evaluate(g.graph(), t, &[out, input]).unwrap();
            std::thread::sleep(Duration::from_millis(20));
        }
        let px = e.read_rgba8(input).unwrap().get_pixel(3, 3).0;
        assert!(px[0] > 240 && (40..=220).contains(&px[1]) && px[2] < 15 && px[3] == 255, "{px:?}");
    }

    #[test]
    fn unknown_source_is_unavailable_once_discovery_settled() {
        let Some(mut e) = engine() else { return };
        if crate::share::ndi::library().is_err() {
            return; // covered by the test above
        }
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.ndi");
        param(&mut g, n, "source", ParamValue::Text("NOWHERE (projekt-test-absent)".into()));
        let start = Instant::now();
        let mut t = 0.0;
        while start.elapsed() < Duration::from_secs(10) && e.error(n).is_none() {
            t += 0.1;
            e.evaluate(g.graph(), t, &[n]).unwrap();
            std::thread::sleep(Duration::from_millis(50));
        }
        let error = e.error(n).unwrap_or("");
        assert!(error.contains("indisponible"), "{error}");
    }
}
