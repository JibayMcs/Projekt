//! `output.websocket`: sends the channels of its input to a WebSocket server as a JSON object,
//! when they change and at most `rate` times per second (see [`WsClient`]). The channels are
//! passed through to the output. Nothing is sent during an offline rendering, nor while the
//! input has no channel.

use std::time::Duration;

use crate::net_channels::to_json;
use crate::websocket::WsClient;
use crate::{Context, OpResult, Operator, Params, operator};

/// Read timeout of the connection: the precision of the sending rate.
const POLL: Duration = Duration::from_millis(4);

#[derive(Default)]
struct WebSocketOutput {
    client: Option<WsClient>,
    info: Option<String>,
}

impl Operator for WebSocketOutput {
    fn time_dependent(&self, params: &Params<'_>) -> bool {
        params.bool("active")
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let channels = ctx.channels("input").to_vec();
        if !ctx.params.bool("active") || ctx.offline() {
            self.client = None;
            self.info = Some(projekt_i18n::t!("node.output.websocket.info.stopped"));
            return Ok(OpResult::Channels(channels));
        }
        let url = ctx.params.text("url").trim().to_string();
        if self.client.as_ref().map(WsClient::url) != Some(url.as_str()) {
            self.client = None;
            self.info = None;
            self.client = Some(WsClient::start(&url, POLL, |_| {})?);
        }
        let Some(client) = self.client.as_mut() else { return Ok(OpResult::Channels(channels)) };
        if !channels.is_empty() {
            let json = to_json(channels.iter().map(|(name, value)| (name, value)));
            client.submit(json, ctx.params.float("rate").clamp(1.0, 120.0));
        }
        let status = client.status();
        self.info = Some(if status.connected {
            projekt_i18n::t!("node.output.websocket.info.sending", url = url, count = channels.len())
        } else {
            projekt_i18n::t!("node.output.websocket.info.connecting", url = url)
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

operator!("output.websocket", WebSocketOutput);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};
    use std::net::TcpListener;
    use std::sync::mpsc;
    use std::time::Duration;
    use tungstenite::Message;

    #[test]
    fn the_node_sends_its_channels_to_a_local_server() {
        let Some(mut e) = engine() else { return };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        let (tx, rx) = mpsc::channel();
        let server = std::thread::spawn(move || {
            let mut socket = tungstenite::accept(listener.accept().unwrap().0).unwrap();
            while let Ok(message) = socket.read() {
                if let Message::Text(text) = message {
                    let _ = tx.send(text.as_str().to_string());
                }
            }
        });
        let mut g = History::new(Graph::new());
        let source = add_node(&mut g, "channels.constant");
        let n = add_node(&mut g, "output.websocket");
        link(&mut g, source, n, "input");
        param(&mut g, n, "url", ParamValue::Text(url));
        let mut received = None;
        for frame in 0..1000 {
            e.evaluate(g.graph(), frame as f32 / 60.0, &[n]).unwrap();
            if let Ok(text) = rx.recv_timeout(Duration::from_millis(5)) {
                received = Some(text);
                break;
            }
        }
        let object: serde_json::Map<String, serde_json::Value> =
            serde_json::from_str(&received.expect("a message")).unwrap();
        let channels = e.channels(n);
        assert!(!channels.is_empty());
        assert_eq!(object.len(), channels.len());
        for (name, value) in channels {
            assert_eq!(object[name.as_str()].as_f64().map(|v| v as f32), Some(*value), "{name}");
        }
        drop(e);
        server.join().unwrap();
    }
}
