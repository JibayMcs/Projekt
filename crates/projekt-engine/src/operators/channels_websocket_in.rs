//! `channels.websocket_in`: connects to a WebSocket server and publishes the received messages
//! (`{"name": value}` or `name=value`, see [`crate::net_channels`]) as channels. The network
//! lives on the thread of [`WsClient`]; the node keeps its last values while reconnecting.

use std::time::Duration;

use crate::net_channels::{SharedStore, StoreReader};
use crate::websocket::WsClient;
use crate::{Context, OpResult, Operator, operator};

/// Read timeout of the connection: how late a stop request is noticed (messages are not delayed).
const POLL: Duration = Duration::from_millis(50);

#[derive(Default)]
struct WebSocketIn {
    client: Option<WsClient>,
    store: SharedStore,
    reader: StoreReader,
    connected: bool,
}

impl Operator for WebSocketIn {
    fn time_dependent(&self, _params: &crate::Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let url = ctx.params.text("url").trim().to_string();
        if self.client.as_ref().map(WsClient::url) != Some(url.as_str()) {
            self.client = None;
            self.connected = false;
            self.store = SharedStore::default();
            self.reader = StoreReader::default();
            let store = self.store.clone();
            self.client = Some(WsClient::start(&url, POLL, move |text| {
                if let Ok(mut s) = store.lock() {
                    s.receive(text);
                }
            })?);
        }
        let status = self.client.as_mut().map(WsClient::status).unwrap_or_default();
        self.connected = status.connected;
        match (self.reader.changes(&self.store), status.error) {
            (Some(channels), _) => Ok(OpResult::Channels(channels)),
            (None, Some(error)) => Err(error),
            (None, None) => Ok(OpResult::Unchanged),
        }
    }

    fn info(&self) -> Option<String> {
        let url = self.client.as_ref()?.url();
        let mut info = if self.connected {
            projekt_i18n::t!("node.channels.websocket_in.info.connected", url = url)
        } else {
            projekt_i18n::t!("node.channels.websocket_in.info.connecting", url = url)
        };
        if self.reader.unreadable() > 0 {
            info = format!("{info}\n{}", projekt_i18n::t!("node.channels.websocket_in.info.unreadable", count = self.reader.unreadable()));
        }
        Some(info)
    }
}

operator!("channels.websocket_in", WebSocketIn);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};
    use std::net::TcpListener;
    use std::time::Duration;
    use tungstenite::Message;

    #[test]
    fn the_node_publishes_what_a_local_server_sends() {
        let Some(mut e) = engine() else { return };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let mut socket = tungstenite::accept(listener.accept().unwrap().0).unwrap();
            socket.send(Message::text(r#"{"x": 0.5, "y": true}"#)).unwrap();
            socket.send(Message::text("x=0.75")).unwrap();
            // Held open until the node is gone.
            while socket.read().is_ok() {}
        });
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "channels.websocket_in");
        param(&mut g, n, "url", ParamValue::Text(url));
        let expected = vec![("x".to_string(), 0.75), ("y".to_string(), 1.0)];
        for frame in 0..1000 {
            e.evaluate(g.graph(), frame as f32 / 60.0, &[n]).unwrap();
            if e.channels(n) == expected {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(e.channels(n), expected);
        drop(e);
        server.join().unwrap();
    }

    #[test]
    fn an_url_that_cannot_work_is_an_error_on_the_node() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "channels.websocket_in");
        param(&mut g, n, "url", ParamValue::Text("wss://example.org".into()));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.error(n).is_some());
    }
}
