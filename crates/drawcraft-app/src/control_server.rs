//! Localhost JSON-lines TCP server for `drawcraft --control <PORT>`.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use drawcraft_engine::file_access::Roots;
use eframe::egui;
use serde_json::{json, Value};

use crate::control::{ControlReply, ControlRequest, RequestGate, RequestState};

pub type Queue = Arc<Mutex<Vec<ControlRequest>>>;
pub type CtxSlot = Arc<Mutex<Option<egui::Context>>>;

const MAX_LINE: usize = 32 * 1024 * 1024;
const MAX_QUEUED: usize = 8;
const MAX_CONNECTIONS: usize = 8;
const TIMEOUT: Duration = Duration::from_secs(60);
const MAX_TIMEOUT: Duration = Duration::from_secs(600);

pub struct Running {
    port: u16,
    stop: Arc<AtomicBool>,
    token_path: Option<PathBuf>,
}

impl Running {
    pub fn port(&self) -> u16 {
        self.port
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect_timeout(
            &std::net::SocketAddr::from(([127, 0, 0, 1], self.port)),
            Duration::from_millis(200),
        );
        if let Some(p) = &self.token_path {
            let _ = std::fs::remove_file(p);
        }
    }
}

pub fn control_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("DRAWCRAFT_CONTROL_DIR").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(d));
    }
    #[cfg(target_os = "macos")]
    let base =
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"));
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(all(unix, not(target_os = "macos")))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
    base.map(|b| b.join("DrawCraft").join("control"))
}

pub fn generate_or_env_token() -> Result<String, String> {
    if let Ok(tok) = std::env::var("DRAWCRAFT_CONTROL_TOKEN") {
        let t = tok.trim();
        if t.len() >= 16 {
            return Ok(t.to_string());
        }
    }
    let mut bytes = [0u8; 32];
    getrandom::getrandom(&mut bytes).map_err(|e| format!("token rng failed: {e}"))?;
    let mut hex = String::with_capacity(64);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(hex, "{b:02x}");
    }
    Ok(hex)
}

fn write_token_file(port: u16, token: &str) -> Result<Option<PathBuf>, String> {
    let Some(dir) = control_dir() else {
        return Ok(None);
    };
    std::fs::create_dir_all(&dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let path = dir.join(format!("{port}.token"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&path)
            .map_err(|e| format!("open {}: {e}", path.display()))?;
        f.write_all(token.as_bytes())
            .map_err(|e| format!("write {}: {e}", path.display()))?;
    }
    #[cfg(not(unix))]
    {
        std::fs::write(&path, token).map_err(|e| format!("write {}: {e}", path.display()))?;
    }
    Ok(Some(path))
}

pub fn start(
    port: u16,
    roots: Option<Arc<Roots>>,
    queue: Queue,
    ctx: CtxSlot,
) -> Result<Running, String> {
    let listener = TcpListener::bind(("127.0.0.1", port))
        .map_err(|e| format!("bind 127.0.0.1:{port}: {e}"))?;
    let actual_port = listener
        .local_addr()
        .map_err(|e| format!("local_addr: {e}"))?
        .port();
    let token = generate_or_env_token()?;
    let token_path = write_token_file(actual_port, &token)?;
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    let active_conns = Arc::new(AtomicUsize::new(0));

    std::thread::Builder::new()
        .name("drawcraft-control".into())
        .spawn(move || {
            let token: Arc<str> = token.into();
            for incoming in listener.incoming() {
                if stopped.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(stream) = incoming else {
                    std::thread::sleep(Duration::from_millis(50));
                    continue;
                };
                if active_conns.load(Ordering::SeqCst) >= MAX_CONNECTIONS {
                    let _ = stream.shutdown(Shutdown::Both);
                    continue;
                }
                active_conns.fetch_add(1, Ordering::SeqCst);
                let token = token.clone();
                let roots = roots.clone();
                let queue = queue.clone();
                let ctx = ctx.clone();
                let stopped_conn = stopped.clone();
                let counter = active_conns.clone();
                std::thread::spawn(move || {
                    handle_connection(stream, &token, roots, queue, ctx, stopped_conn);
                    counter.fetch_sub(1, Ordering::SeqCst);
                });
            }
        })
        .map_err(|e| format!("spawn control thread: {e}"))?;

    Ok(Running {
        port: actual_port,
        stop,
        token_path,
    })
}

fn handle_connection(
    stream: TcpStream,
    expected_token: &str,
    roots: Option<Arc<Roots>>,
    queue: Queue,
    ctx: CtxSlot,
    stopped: Arc<AtomicBool>,
) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(60)));
    let Ok(read_stream) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(read_stream);
    let mut writer = stream;
    let mut authed = false;
    let mut line_buf = Vec::new();

    loop {
        if stopped.load(Ordering::SeqCst) {
            break;
        }
        line_buf.clear();
        let Ok(n) = (&mut reader)
            .take((MAX_LINE + 1) as u64)
            .read_until(b'\n', &mut line_buf)
        else {
            break;
        };
        if n == 0 {
            break;
        }
        if line_buf.last() == Some(&b'\n') {
            line_buf.pop();
        }
        if line_buf.len() > MAX_LINE {
            let _ = writeln!(
                writer,
                "{}",
                json!({"id": null, "ok": false, "error": "message too large"})
            );
            break;
        }
        let line = String::from_utf8_lossy(&line_buf);
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let v: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(e) => {
                let _ = writeln!(
                    writer,
                    "{}",
                    json!({"id": null, "ok": false, "error": format!("bad JSON: {e}")})
                );
                break;
            }
        };
        let id = v.get("id").cloned().unwrap_or(Value::Null);
        if !authed {
            let given = v.get("token").and_then(Value::as_str).unwrap_or("");
            if given != expected_token {
                let _ = writeln!(
                    writer,
                    "{}",
                    json!({"id": id, "ok": false, "error": "unauthorized: invalid or missing control token"})
                );
                break;
            }
            authed = true;
        }
        let Some(method) = v.get("method").and_then(Value::as_str) else {
            let _ = writeln!(
                writer,
                "{}",
                json!({"id": id, "ok": false, "error": "missing `method`"})
            );
            continue;
        };
        let params = v.get("params").cloned().unwrap_or_else(|| json!({}));
        let timeout = v
            .get("timeoutMs")
            .and_then(Value::as_u64)
            .map_or(TIMEOUT, |ms| Duration::from_millis(ms).min(MAX_TIMEOUT));

        let (tx, rx) = mpsc::channel::<ControlReply>();
        let gate = RequestGate::new();
        {
            let mut q = queue
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if q.len() >= MAX_QUEUED {
                let _ = writeln!(
                    writer,
                    "{}",
                    json!({"id": id, "ok": false, "error": "control request queue is full"})
                );
                continue;
            }
            q.push(ControlRequest {
                id: id.clone(),
                method: method.to_string(),
                params,
                reply: tx,
                state: gate.clone(),
                roots: roots.clone(),
            });
        }
        if let Some(c) = ctx
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
        {
            c.request_repaint();
        }

        let reply_line = match rx.recv_timeout(timeout) {
            Ok(r) => match r.result {
                Ok(res) => json!({"id": r.id, "ok": true, "result": res}),
                Err(err) => json!({"id": r.id, "ok": false, "error": err}),
            },
            Err(mpsc::RecvTimeoutError::Timeout) => match gate.cancel_if_open() {
                RequestState::Replied => match rx.try_recv() {
                    Ok(r) => match r.result {
                        Ok(res) => json!({"id": r.id, "ok": true, "result": res}),
                        Err(err) => json!({"id": r.id, "ok": false, "error": err}),
                    },
                    Err(_) => json!({"id": id, "ok": false, "error": "control reply lost"}),
                },
                RequestState::Running => json!({
                    "id": id,
                    "ok": false,
                    "error": "timed out while request is running; check the scene before retrying",
                }),
                _ => json!({
                    "id": id,
                    "ok": false,
                    "error": "timed out waiting for UI thread (request cancelled)",
                }),
            },
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                json!({"id": id, "ok": false, "error": "DrawCraft window closed"})
            }
        };
        if writeln!(writer, "{reply_line}").is_err() || writer.flush().is_err() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_server_rejects_bad_token_and_serves_authorized_request() {
        // Use a scratch dir under the project's target folder rather than
        // the system temp dir: on this machine /tmp has its own small quota
        // that can be full even when the home drive has plenty of space,
        // which otherwise fails this test with "Disk quota exceeded".
        let tmp_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-scratch")
            .join(format!("drawcraft_ctrl_test_{}", std::process::id()));
        std::fs::create_dir_all(&tmp_dir).unwrap();
        std::env::set_var("DRAWCRAFT_CONTROL_DIR", &tmp_dir);
        let queue: Queue = Arc::new(Mutex::new(Vec::new()));
        let ctx: CtxSlot = Arc::new(Mutex::new(None));
        std::env::set_var("DRAWCRAFT_CONTROL_TOKEN", "test_control_token_0123456789");
        let running = start(0, None, queue.clone(), ctx).unwrap();
        let port = running.port();

        // Unauthorized request gets rejected
        let mut bad = TcpStream::connect(("127.0.0.1", port)).unwrap();
        writeln!(bad, r#"{{"id":1,"method":"ui.inspect","token":"wrong"}}"#).unwrap();
        let mut bad_line = String::new();
        BufReader::new(bad).read_line(&mut bad_line).unwrap();
        let bad_v: Value = serde_json::from_str(&bad_line).unwrap();
        assert_eq!(bad_v["ok"], false);

        // Spawn mock UI consumer
        let q2 = queue.clone();
        let ui = std::thread::spawn(move || {
            for _ in 0..50 {
                let req = {
                    let mut g = q2.lock().unwrap();
                    if g.is_empty() {
                        None
                    } else {
                        Some(g.remove(0))
                    }
                };
                if let Some(r) = req {
                    assert!(r.state.start());
                    let _ = r.reply.send(ControlReply {
                        id: r.id,
                        result: Ok(json!({"backend": "desktop"})),
                    });
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        });

        let mut good = TcpStream::connect(("127.0.0.1", port)).unwrap();
        writeln!(
            good,
            r#"{{"id":2,"method":"ui.inspect","token":"test_control_token_0123456789"}}"#
        )
        .unwrap();
        let mut good_line = String::new();
        BufReader::new(good).read_line(&mut good_line).unwrap();
        let good_v: Value = serde_json::from_str(&good_line).unwrap();
        assert_eq!(good_v["ok"], true);
        assert_eq!(good_v["result"]["backend"], "desktop");
        ui.join().unwrap();
        drop(running);
        std::env::remove_var("DRAWCRAFT_CONTROL_TOKEN");
        std::env::remove_var("DRAWCRAFT_CONTROL_DIR");
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
