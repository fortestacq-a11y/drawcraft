#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::io::Cursor;

use drawcraft_mcp::{png_size, Server, PROTOCOL_VERSION};
use serde_json::{json, Value};

fn send(srv: &mut Server, msg: Value) -> Value {
    let reply = srv.handle_line(&msg.to_string()).expect("expected reply");
    serde_json::from_str(&reply).unwrap()
}

#[test]
fn mcp_lifecycle_tools_resources_prompts_and_screenshot() {
    let mut srv = Server::headless();
    let init = send(
        &mut srv,
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": PROTOCOL_VERSION}}),
    );
    assert_eq!(init["result"]["protocolVersion"], PROTOCOL_VERSION);
    assert!(srv
        .handle_line(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}).to_string())
        .is_none());
    assert!(srv.is_initialized());

    let tools = send(
        &mut srv,
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
    );
    assert!(tools["result"]["tools"].as_array().unwrap().len() >= 18);

    // Create two boxes + connect via batch
    let batch = send(
        &mut srv,
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "batch",
                "arguments": {
                    "commands": [
                        {"command": "element.create", "as": "box1", "params": {"type": "rectangle", "x": 50, "y": 50, "width": 160, "height": 80, "backgroundColor": "#a5d8ff"}},
                        {"command": "element.create", "as": "box2", "params": {"type": "diamond", "x": 320, "y": 50, "width": 140, "height": 100, "backgroundColor": "#b2f2bb"}},
                        {"command": "arrow.connect", "params": {"from": {"$ref": "box1"}, "to": {"$ref": "box2"}, "label": "flows to"}}
                    ]
                }
            }
        }),
    );
    assert_eq!(batch["result"]["isError"], false);

    // Screenshot returns valid PNG bytes
    let shot = send(
        &mut srv,
        json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "screenshot", "arguments": {}}}),
    );
    assert_eq!(shot["result"]["isError"], false);
    let content = shot["result"]["content"].as_array().unwrap();
    assert_eq!(content[0]["type"], "image");
    assert_eq!(content[0]["mimeType"], "image/png");
    use base64::Engine as _;
    let png = base64::engine::general_purpose::STANDARD
        .decode(content[0]["data"].as_str().unwrap())
        .unwrap();
    let (w, h) = png_size(&png).expect("valid PNG header");
    assert!(w > 0 && h > 0);

    // Export SVG inline
    let svg = send(
        &mut srv,
        json!({"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {"name": "export", "arguments": {"format": "svg"}}}),
    );
    assert!(svg["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("<svg"));

    // Resources & prompts
    let scene_res = send(
        &mut srv,
        json!({"jsonrpc": "2.0", "id": 6, "method": "resources/read", "params": {"uri": "drawcraft://scene"}}),
    );
    let scene_text = scene_res["result"]["contents"][0]["text"].as_str().unwrap();
    let scene_val: Value = serde_json::from_str(scene_text).unwrap();
    assert_eq!(scene_val["elementCount"], 4);

    let prompt = send(
        &mut srv,
        json!({"jsonrpc": "2.0", "id": 7, "method": "prompts/get", "params": {"name": "create_diagram", "arguments": {"topic": "Auth Flow"}}}),
    );
    assert!(prompt["result"]["messages"][0]["content"]["text"]
        .as_str()
        .unwrap()
        .contains("Auth Flow"));
}

#[test]
fn mcp_stdio_serve_handles_errors_without_panicking() {
    let mut srv = Server::headless();
    let input = concat!(
        "{not json\n",
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"select\",\"arguments\":{\"bogus\":1}}}\n"
    );
    let mut out = Vec::new();
    srv.serve(Cursor::new(input.as_bytes()), &mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    let lines: Vec<Value> = text
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0]["error"]["code"], -32700);
    assert_eq!(lines[1]["result"], json!({}));
    assert_eq!(lines[2]["result"]["isError"], true);
}

#[test]
fn attached_backend_roundtrips_over_tcp_with_token() {
    use drawcraft_mcp::{Attached, Backend};
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut writer = stream;
        let mut line = String::new();
        while reader.read_line(&mut line).unwrap() > 0 {
            let v: Value = serde_json::from_str(&line).unwrap();
            let id = v["id"].clone();
            let reply = if v["token"] != "secret-token" {
                json!({"id": id, "ok": false, "error": "unauthorized"})
            } else if v["method"] == "ui.inspect" {
                json!({"id": id, "ok": true, "result": {"backend": "desktop"}})
            } else {
                json!({"id": id, "ok": false, "error": "unknown"})
            };
            writeln!(writer, "{reply}").unwrap();
            writer.flush().unwrap();
            line.clear();
        }
    });

    let mut attached = Attached::connect(&format!("127.0.0.1:{port}"))
        .unwrap()
        .with_token("secret-token");
    assert!(attached.has_ui());
    let ui = attached.call("ui.inspect", json!({})).unwrap();
    assert_eq!(ui["backend"], "desktop");
    drop(attached);
    let _ = handle.join();
}
