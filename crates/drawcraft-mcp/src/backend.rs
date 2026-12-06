//! Backend abstraction: `Headless` in-process engine vs `Attached` running DrawCraft desktop app.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use base64::Engine as _;
use serde_json::{json, Value};

pub trait Backend {
    fn call(&mut self, method: &str, params: Value) -> Result<Value, String>;
    fn has_ui(&self) -> bool;
    fn describe(&self) -> String;

    fn render_png(
        &mut self,
        scale: f64,
        background: bool,
        dark_mode: Option<bool>,
    ) -> Result<Vec<u8>, String> {
        let mut params = json!({
            "scale": scale,
            "background": background,
        });
        if let Some(dm) = dark_mode {
            params["darkMode"] = json!(dm);
        }
        decode_data(&self.call("ui.render", params)?)
    }

    fn screenshot_png(&mut self) -> Result<Vec<u8>, String> {
        decode_data(&self.call("ui.screenshot", json!({}))?)
    }

    fn agent_folders(&mut self) -> Result<Value, String> {
        self.call("agent.folders", json!({}))
    }
}

pub fn decode_data(v: &Value) -> Result<Vec<u8>, String> {
    let d = v
        .get("data")
        .and_then(Value::as_str)
        .ok_or("the export returned no data")?;
    let d = d.split_once(',').map(|(_, b)| b).unwrap_or(d);
    base64::engine::general_purpose::STANDARD
        .decode(d.trim())
        .map_err(|e| format!("bad base64 from the app: {e}"))
}

const MAX_REPLY: usize = 256 * 1024 * 1024;

pub struct Attached {
    addr: String,
    conn: Option<(BufReader<TcpStream>, TcpStream)>,
    next_id: u64,
    max_reply: usize,
    timeout: Option<Duration>,
    token: Option<String>,
}

impl Attached {
    pub fn connect(addr: &str) -> std::io::Result<Self> {
        let mut r = Self {
            addr: addr.to_string(),
            conn: None,
            next_id: 1,
            max_reply: MAX_REPLY,
            timeout: None,
            token: None,
        };
        r.reconnect()?;
        Ok(r)
    }

    pub fn with_timeout(mut self, timeout: Duration) -> std::io::Result<Self> {
        self.timeout = Some(timeout);
        self.reconnect()?;
        Ok(self)
    }

    pub fn with_token(mut self, token: impl Into<String>) -> Self {
        self.token = Some(token.into());
        self
    }

    pub fn addr(&self) -> &str {
        &self.addr
    }

    fn reconnect(&mut self) -> std::io::Result<()> {
        self.conn = None;
        let mut last = std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("cannot resolve {}", self.addr),
        );
        for sa in self.addr.to_socket_addrs()? {
            match TcpStream::connect_timeout(&sa, Duration::from_millis(800)) {
                Ok(s) => {
                    s.set_nodelay(true).ok();
                    s.set_read_timeout(Some(
                        self.timeout
                            .unwrap_or(Duration::from_secs(60))
                            .saturating_add(Duration::from_secs(30)),
                    ))
                    .ok();
                    let read = s.try_clone()?;
                    self.conn = Some((BufReader::new(read), s));
                    return Ok(());
                }
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    fn stale(&mut self) -> bool {
        let Some((reader, writer)) = self.conn.as_mut() else {
            return false;
        };
        if !reader.buffer().is_empty() || writer.set_nonblocking(true).is_err() {
            return true;
        }
        let idle = matches!(
            writer.peek(&mut [0]),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock
        );
        writer.set_nonblocking(false).is_err() || !idle
    }

    fn roundtrip(&mut self, line: &str) -> std::io::Result<String> {
        let max_reply = self.max_reply;
        let Some((reader, writer)) = self.conn.as_mut() else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotConnected,
                "not connected to the app",
            ));
        };
        writer.write_all(line.as_bytes())?;
        writer.write_all(b"\n")?;
        writer.flush()?;
        let mut reply = Vec::new();
        if reader
            .take((max_reply + 1) as u64)
            .read_until(b'\n', &mut reply)?
            == 0
        {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "control channel closed",
            ));
        }
        if reply.last() == Some(&b'\n') {
            reply.pop();
        }
        if reply.len() > max_reply {
            let mib = max_reply / (1024 * 1024);
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("reply larger than {mib} MiB"),
            ));
        }
        String::from_utf8(reply)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
    }
}

impl Backend for Attached {
    fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let id = self.next_id;
        self.next_id += 1;
        let mut line = json!({ "id": id, "method": method, "params": params });
        if let Some(fields) = line.as_object_mut() {
            if let Some(t) = self.timeout {
                fields.insert(
                    "timeoutMs".into(),
                    json!(u64::try_from(t.as_millis()).unwrap_or(u64::MAX)),
                );
            }
            if let Some(token) = &self.token {
                fields.insert("token".into(), json!(token));
            }
        }
        let line = line.to_string();
        if self.conn.is_none() || self.stale() {
            self.reconnect().map_err(|e| {
                format!(
                    "DrawCraft app at {} is not reachable: {e} (request was not sent; start it with `drawcraft --control PORT`)",
                    self.addr
                )
            })?;
        }
        let reply = self.roundtrip(&line).map_err(|e| {
            self.conn = None;
            format!(
                "DrawCraft control call `{method}` at {} failed: {e}; the operation may have completed. Inspect the scene before retrying.",
                self.addr
            )
        })?;
        let v: Value = serde_json::from_str(reply.trim())
            .map_err(|e| format!("bad reply from the app: {e}"))?;
        if v.get("ok").and_then(Value::as_bool) == Some(true) {
            Ok(v.get("result").cloned().unwrap_or(Value::Null))
        } else {
            Err(v
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("unknown error")
                .to_string())
        }
    }

    fn has_ui(&self) -> bool {
        true
    }

    fn describe(&self) -> String {
        format!("attached to the DrawCraft app at {}", self.addr)
    }
}
