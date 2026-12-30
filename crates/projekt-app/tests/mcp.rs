//! The application's built-in MCP server: a real rmcp client (streamable HTTP) calls the
//! tools, and the application's real host (`McpHost`, on this thread, as in the frame
//! loop) answers on a real `History`. Without a GPU, set PROJEKT_NO_GPU=1: the engine
//! is then absent and the render tools answer with a clear error.

use std::sync::mpsc::{self, TryRecvError};
use std::time::Duration;

use projekt_app::mcp::{self, McpHost};
use projekt_app::project::Project;
use projekt_engine::Engine;
use projekt_graph::Graph;
use rmcp::ServiceExt;
use rmcp::model::{CallToolRequestParams, ClientConfig, ContentBlock};
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use serde_json::{Value, json};

/// Calls a tool and returns its JSON, or the error described by the server.
async fn call(
    client: &rmcp::service::RunningService<rmcp::RoleClient, ClientConfig>,
    tool: &str,
    args: Value,
) -> Result<Value, String> {
    let mut p = CallToolRequestParams::new(tool.to_string());
    if let Value::Object(m) = args {
        p = p.with_arguments(m);
    }
    let r = client.call_tool(p).await.map_err(|e| format!("{tool}: {e}"))?;
    let text = match r.content.first() {
        Some(ContentBlock::Text(t)) => t.text.clone(),
        other => return Err(format!("{tool}: expected text, got {other:?}")),
    };
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("{tool}: invalid JSON ({e}): {text}"))?;
    if r.is_error == Some(true) {
        return Err(format!("{tool}: error returned: {v}"));
    }
    Ok(v)
}

/// Client-side scenario: lists the tools, adds two nodes and links them in a batch, undoes
/// them, then redoes them. Returns the tool names and the useful answers.
async fn scenario(url: String) -> Result<(Vec<String>, Value), String> {
    let transport = StreamableHttpClientTransport::from_config(StreamableHttpClientTransportConfig::with_uri(url));
    let client = ClientConfig::default().serve(transport).await.map_err(|e| format!("connection: {e}"))?;

    let names: Vec<String> = client
        .list_all_tools()
        .await
        .map_err(|e| format!("list_tools : {e}"))?
        .into_iter()
        .map(|t| t.name.to_string())
        .collect();

    let batch = json!({ "commands": [
        { "op": "add_node", "kind": "texture.color", "ref": "c", "params": { "color": [1, 0, 0.2, 1] } },
        { "op": "add_node", "kind": "output.screen", "ref": "s", "position": [240, 0] },
        { "op": "connect", "from": { "node": "c", "port": "output" }, "to": { "node": "s", "port": "input" } }
    ]});
    let applied = call(&client, "apply_commands", batch).await?;
    if applied["applied"] != json!(true) || applied["created_ids"].as_array().map(Vec::len) != Some(2) {
        return Err(format!("unexpected apply_commands: {applied}"));
    }

    let cancelled = call(&client, "undo", json!({})).await?;
    if cancelled["done"] != json!(true) {
        return Err(format!("unexpected undo: {cancelled}"));
    }
    let graph = call(&client, "get_graph", json!({})).await?;
    let nb = graph["graph"]["nodes"].as_object().map_or(0, |m| m.len());
    if nb != 0 {
        return Err(format!("after undo, {nb} node(s) remaining"));
    }
    let restored = call(&client, "redo", json!({})).await?;
    if restored["done"] != json!(true) {
        return Err(format!("unexpected redo: {restored}"));
    }
    let ableton = call(&client, "get_ableton", json!({})).await?;

    client.cancel().await.ok();
    Ok((names, ableton))
}

#[test]
fn server_exposes_the_tools_and_goes_through_history() {
    let server = mcp::launch(0).expect("test MCP server");
    let url = server.server.url();

    let mut project = Project::from_graph(Graph::new(), None);
    let mut main = None;
    let mut engine = match Engine::new_headless() {
        Ok(e) => Some(e),
        Err(e) if std::env::var("PROJEKT_NO_GPU").is_ok_and(|v| v == "1") => {
            eprintln!("engine absent (PROJEKT_NO_GPU=1): {e}");
            None
        }
        Err(e) => panic!("no GPU adapter ({e}); set PROJEKT_NO_GPU=1 to skip rendering"),
    };

    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let r = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|e| e.to_string())
            .and_then(|rt| rt.block_on(scenario(url)));
        let _ = tx.send(r);
    });

    // Frame loop: the server is handled here, on the "window" thread.
    let result = loop {
        match rx.try_recv() {
            Ok(r) => break r,
            Err(TryRecvError::Disconnected) => panic!("the test client stopped without a result"),
            Err(TryRecvError::Empty) => {}
        }
        let mut host = McpHost {
            project: &mut project,
            main: &mut main,
            engine: engine.as_mut(),
            component: None,
            time: 0.0,
            project_replaces: false,
            settings: None,
            code_windows: None,
            renaming: None,
            comments: None,
            frame_times: None,
            cues: None,
        };
        server.bridge.process_one(&mut host, Duration::from_millis(10));
    };

    let (names, ableton) = result.expect("MCP scenario");
    for expected in ["apply_commands", "get_graph", "get_errors", "snapshot", "undo", "redo", "get_ableton"] {
        assert!(names.iter().any(|n| n == expected), "tool « {expected} » missing: {names:?}");
    }
    assert_eq!(ableton["available"], json!(false), "without Link, get_ableton says so");
    // After the scenario's redo, both nodes are back in the project.
    assert_eq!(project.history.graph().nodes().count(), 2);
    assert!(project.history.can_undo());
}

#[test]
fn busy_port_gives_a_message_without_crashing() {
    let occupied = std::net::TcpListener::bind("127.0.0.1:0").expect("free port");
    let port = occupied.local_addr().unwrap().port();
    let error = mcp::launch(port).err().expect("the port is busy");
    assert!(error.contains("occupé"), "{error}");
    assert!(error.contains(&port.to_string()), "{error}");
}
