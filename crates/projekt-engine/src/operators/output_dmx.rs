//! `output.dmx`: sends the channels of its input to lights, as Art-Net or sACN universes (see
//! [`crate::dmx`]). The channels are passed through to the output. Nothing is sent during an
//! offline rendering, nor while the input has no channel yet.

use crate::dmx::{DmxSender, Frame, MAX_RATE, Patch, Protocol, map_channels};
use crate::{Context, OpResult, Operator, Params, operator};

#[derive(Default)]
struct DmxOutput {
    sender: Option<DmxSender>,
    /// Destination the sender was started for.
    built_for: Option<(Protocol, String)>,
    info: Option<String>,
}

impl DmxOutput {
    fn stop(&mut self) {
        self.sender = None;
        self.built_for = None;
    }
}

impl Operator for DmxOutput {
    fn time_dependent(&self, params: &Params<'_>) -> bool {
        params.bool("active")
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let channels = ctx.channels("input").to_vec();
        if !ctx.params.bool("active") || ctx.offline() {
            self.stop();
            self.info = Some(projekt_i18n::t!("node.output.dmx.info.stopped"));
            return Ok(OpResult::Channels(channels));
        }
        let protocol = if ctx.params.int("protocol") == 1 { Protocol::Sacn } else { Protocol::ArtNet };
        let (low, high) = protocol.universes();
        let raw = ctx.params.int("universe");
        let Some(universe) = u16::try_from(raw).ok().filter(|u| (low..=high).contains(u)) else {
            self.stop();
            self.info = None;
            return Err(projekt_i18n::t!("node.output.dmx.error.universe", universe = raw, low = low, high = high));
        };
        let host = ctx.params.text("host");
        let destination = (protocol, host.trim().to_string());
        if self.built_for.as_ref() != Some(&destination) {
            self.stop();
            self.sender = Some(DmxSender::start(protocol, &destination.1)?);
            self.built_for = Some(destination);
        }
        let Some(sender) = self.sender.as_ref() else { return Ok(OpResult::Channels(channels)) };
        let patch = Patch {
            address: ctx.params.int("address").clamp(1, 512) as u16,
            last_slot: ctx.params.int("last_slot").clamp(1, 512) as u16,
            sixteen_bit: ctx.params.bool("sixteen_bit"),
        };
        let mut mapping = map_channels(&channels, ctx.params.int("mapping") == 1, patch);
        let mut frame = Frame::new();
        for (offset, slots) in std::mem::take(&mut mapping.universes) {
            match u16::try_from(usize::from(universe) + offset).ok().filter(|u| *u <= high) {
                Some(u) => {
                    frame.insert(u, slots);
                }
                None => mapping.ignored += 1,
            }
        }
        let universes = frame.len();
        if !channels.is_empty() {
            let rate = ctx.params.float("rate").clamp(1.0, MAX_RATE);
            sender.submit(frame, rate, ctx.params.int("priority").clamp(0, 200) as u8);
        }
        let status = sender.status();
        self.info = status.destination.map(|destination| {
            let mut info = projekt_i18n::t!("node.output.dmx.info.sending", destination = destination, universes = universes);
            if mapping.ignored > 0 {
                info = format!("{info}\n{}", projekt_i18n::t!("node.output.dmx.info.ignored", count = mapping.ignored));
            }
            info
        });
        match status.error {
            Some(error) => Err(error),
            None => Ok(OpResult::Channels(channels)),
        }
    }

    fn info(&self) -> Option<String> {
        self.info.clone()
    }
}

operator!("output.dmx", DmxOutput);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};
    use std::net::UdpSocket;
    use std::time::Duration;

    #[test]
    fn the_node_sends_its_channels_to_a_local_socket() {
        let Some(mut e) = engine() else { return };
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut g = History::new(Graph::new());
        let source = add_node(&mut g, "channels.pixel_map");
        let color = add_node(&mut g, "texture.color");
        param(&mut g, color, "color", ParamValue::Color([1.0, 0.0, 0.5, 1.0]));
        link(&mut g, color, source, "input");
        int(&mut g, source, "count", 2);
        let n = add_node(&mut g, "output.dmx");
        link(&mut g, source, n, "input");
        param(&mut g, n, "host", ParamValue::Text(socket.local_addr().unwrap().to_string()));
        int(&mut g, n, "universe", 5);
        // The pixel readback is asynchronous: evaluate until it reaches the sender.
        for frame in 0..200 {
            e.evaluate(g.graph(), frame as f32 / 60.0, &[n]).unwrap();
            assert_eq!(e.error(n), None);
            if !e.channels(n).is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        let mut buffer = [0u8; 700];
        let length = socket.recv(&mut buffer).expect("a packet");
        assert_eq!(length, 18 + 512);
        assert_eq!(buffer[14], 5);
        assert_eq!(buffer[18..25], [255, 0, 128, 255, 0, 128, 0]);
    }

    #[test]
    fn an_universe_outside_the_protocol_range_is_an_error() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let source = add_node(&mut g, "channels.constant");
        let n = add_node(&mut g, "output.dmx");
        link(&mut g, source, n, "input");
        int(&mut g, n, "protocol", 1);
        int(&mut g, n, "universe", 0);
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.error(n).is_some());
    }
}
