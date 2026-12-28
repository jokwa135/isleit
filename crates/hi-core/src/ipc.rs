//! Local JSON-RPC 2.0 server on 127.0.0.1 with a random per-session token written to `rpc.json`.
//! Mirrors Rustyfiles' HyperDownload add-on IPC convention so Rustyfiles can seamlessly push
//! live transfer/download progress, send files to the Shelf, sync HyperGlass sliders, and toggle the island.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::activity::LiveActivity;
use crate::dock::Spot;
use crate::settings::{IslandShape, NavStyle, PluginEntry, Theme, VolumeStyle, is_own_id};

/// Live dynamic dashboard card pushed by any external add-on or sibling `-it` app.
#[derive(Clone, Debug)]
pub struct LivePluginCard {
    pub id: String,
    pub title: String,
    pub value: String,
    pub sub: String,
    pub badge: Option<String>,
    pub progress: Option<f32>,
    pub accent: Option<String>,
    pub pulse: bool,
    pub command: String,
    /// Optional sender process ID; if the process exits without clearing, ISLEit prunes the card.
    pub pid: Option<u32>,
    /// Optional expiry duration in seconds since `updated_at`.
    pub ttl_secs: Option<u32>,
    pub updated_at: Timestamp,
}

impl LivePluginCard {
    pub fn is_expired(&self, now: Timestamp) -> bool {
        self.ttl_secs.is_some_and(|ttl| {
            let age = now.duration_since(self.updated_at);
            age >= SignedDuration::from_secs(ttl as i64)
        })
    }
}

/// Ephemeral Dynamic Island live alert banner (auto-dismisses after `duration_ms`).
#[derive(Clone, Debug)]
pub struct LiveToast {
    pub title: String,
    pub value: String,
    pub accent: Option<String>,
    pub duration_ms: u32,
}

#[derive(Clone, Debug)]
pub enum IpcCommand {
    Show,
    Hide,
    Toggle,
    Expand,
    Compact,
    OpenSettings,
    SetSettingsPage(String),
    SetDarkMode(bool),
    SetWidget(String),
    SetShape(IslandShape),
    SetNavStyle(NavStyle),
    SetTheme(Theme),
    SetVolumeStyle(VolumeStyle),
    /// Sends the island to a spot on its screen.
    Move(Spot),
    /// Turns the island into a screen that plays a link or a video file.
    Watch(String),
    SetClock12h(bool),
    SetOpacity(f32),
    ShelfAdd(Vec<PathBuf>),
    ActivityUpdate(LiveActivity),
    ActivityClear(String),
    RegisterPlugin(PluginEntry),
    PushWidget(LivePluginCard),
    RemoveWidget(String),
    Toast(LiveToast),
    SyncGlass {
        frost: Option<f32>,
        tint: Option<f32>,
        refraction: Option<f32>,
        saturation: Option<f32>,
        dark: Option<bool>,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RpcInfo {
    pub port: u16,
    pub token: String,
    pub pid: u32,
}

fn generate_token() -> String {
    let now = Timestamp::now().as_nanosecond();
    let pid = std::process::id();
    let r1 = RandomState::new().build_hasher().finish();
    let r2 = RandomState::new().build_hasher().finish();
    let mut h = Sha256::new();
    h.update(format!("isleit-{pid}-{now}-{r1:016x}-{r2:016x}").as_bytes());
    h.finalize().iter().take(16).map(|b| format!("{b:02x}")).collect()
}

struct ConnGuard(Arc<AtomicUsize>);
impl Drop for ConnGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Starts the JSON-RPC 2.0 HTTP server on an ephemeral loopback port and writes `rpc.json`.
pub fn start_rpc_server<F>(data_dir: &Path, on_cmd: F) -> anyhow::Result<RpcInfo>
where
    F: Fn(IpcCommand) + Send + Sync + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    let token = generate_token();
    let info = RpcInfo {
        port,
        token: token.clone(),
        pid: std::process::id(),
    };
    std::fs::create_dir_all(data_dir)?;
    let rpc_path = data_dir.join("rpc.json");
    let rpc_tmp = data_dir.join("rpc.json.tmp");
    std::fs::write(&rpc_tmp, serde_json::to_vec_pretty(&info).unwrap_or_default())?;
    std::fs::rename(&rpc_tmp, &rpc_path)?;

    let handler = Arc::new(on_cmd);
    let active_conns = Arc::new(AtomicUsize::new(0));
    std::thread::Builder::new()
        .name("hi-rpc".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                if active_conns.load(Ordering::Relaxed) >= 16 {
                    drop(stream);
                    continue;
                }
                active_conns.fetch_add(1, Ordering::Relaxed);
                let guard = ConnGuard(active_conns.clone());
                let tok = token.clone();
                let h = handler.clone();
                std::thread::spawn(move || {
                    let _g = guard;
                    let _ = handle_http_conn(stream, &tok, &*h);
                });
            }
        })?;

    Ok(info)
}

fn handle_http_conn<F>(
    mut stream: std::net::TcpStream,
    expected_token: &str,
    on_cmd: &F,
) -> std::io::Result<()>
where
    F: Fn(IpcCommand),
{
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(5)));
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut content_length = 0usize;
    let mut header_bytes = 0usize;
    let mut header_lines = 0usize;
    let mut line = String::new();
    // Read request line + headers (bounded to 64 lines / 8 KB)
    loop {
        line.clear();
        let n = reader.read_line(&mut line)?;
        header_bytes += n;
        header_lines += 1;
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if header_lines > 64 || header_bytes > 8192 {
            return write_json_response(&mut stream, 400, json!({"error": "headers too large"}));
        }
        if let Some((k, v)) = line.split_once(':')
            && k.trim().eq_ignore_ascii_case("content-length")
        {
            content_length = v.trim().parse().unwrap_or(0);
        }
    }
    if content_length == 0 || content_length > 2 * 1024 * 1024 {
        return write_json_response(&mut stream, 400, json!({"error": "invalid body"}));
    }
    let mut body = vec![0u8; content_length];
    reader.read_exact(&mut body)?;

    let req: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(_) => return write_json_response(&mut stream, 400, json!({"error": "invalid json"})),
    };

    let id = req.get("id").cloned().unwrap_or(json!(1));
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or(Value::Null);

    // Token check (passed either as params.token or params[0] = "token:<secret>")
    let provided = params
        .get("token")
        .and_then(Value::as_str)
        .or_else(|| {
            params
                .as_array()
                .and_then(|a| a.first())
                .and_then(Value::as_str)
                .and_then(|s| s.strip_prefix("token:"))
        });
    if provided != Some(expected_token) {
        return write_json_response(
            &mut stream,
            401,
            json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32001, "message": "unauthorized"}}),
        );
    }

    let result = dispatch_rpc(method, &params, on_cmd);
    let resp = match result {
        Ok(val) => json!({"jsonrpc": "2.0", "id": id, "result": val}),
        Err(msg) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32602, "message": msg}}),
    };
    write_json_response(&mut stream, 200, resp)
}

fn dispatch_rpc<F>(method: &str, params: &Value, on_cmd: &F) -> Result<Value, String>
where
    F: Fn(IpcCommand),
{
    match method {
        "isleit.ping" => Ok(json!({
            "name": "ISLEit",
            "version": env!("CARGO_PKG_VERSION"),
        })),
        "isleit.show" => {
            on_cmd(IpcCommand::Show);
            Ok(json!({"ok": true}))
        }
        "isleit.hide" => {
            on_cmd(IpcCommand::Hide);
            Ok(json!({"ok": true}))
        }
        "isleit.toggle" => {
            on_cmd(IpcCommand::Toggle);
            Ok(json!({"ok": true}))
        }
        "isleit.expand" => {
            on_cmd(IpcCommand::Expand);
            Ok(json!({"ok": true}))
        }
        "isleit.compact" => {
            on_cmd(IpcCommand::Compact);
            Ok(json!({"ok": true}))
        }
        "isleit.openSettings" => {
            if let Some(page) = params.get("page").and_then(Value::as_str) {
                on_cmd(IpcCommand::SetSettingsPage(page.to_string()));
            } else {
                on_cmd(IpcCommand::OpenSettings);
            }
            Ok(json!({"ok": true}))
        }
        "isleit.setDarkMode" => {
            let dark = params
                .get("dark")
                .and_then(Value::as_bool)
                .ok_or("missing dark")?;
            on_cmd(IpcCommand::SetDarkMode(dark));
            Ok(json!({"ok": true}))
        }
        "isleit.setWidget" => {
            let widget = params
                .get("widget")
                .and_then(Value::as_str)
                .ok_or("missing widget")?;
            on_cmd(IpcCommand::SetWidget(widget.to_string()));
            Ok(json!({"ok": true}))
        }
        "isleit.setShape" => {
            let name = params
                .get("shape")
                .and_then(Value::as_str)
                .ok_or("missing shape")?;
            let shape = IslandShape::from_name(name).ok_or("unknown shape")?;
            on_cmd(IpcCommand::SetShape(shape));
            Ok(json!({"ok": true}))
        }
        "isleit.setTheme" => {
            let name = params.get("theme").and_then(Value::as_str).ok_or("missing theme")?;
            on_cmd(IpcCommand::SetTheme(Theme::from_name(name).ok_or("unknown theme")?));
            Ok(json!({"ok": true}))
        }
        "isleit.setVolumeStyle" => {
            let name = params.get("style").and_then(Value::as_str).ok_or("missing style")?;
            on_cmd(IpcCommand::SetVolumeStyle(VolumeStyle::from_name(name).ok_or("unknown style")?));
            Ok(json!({"ok": true}))
        }
        "isleit.move" => {
            let name = params.get("spot").and_then(Value::as_str).ok_or("missing spot")?;
            on_cmd(IpcCommand::Move(Spot::from_name(name).ok_or("unknown spot")?));
            Ok(json!({"ok": true}))
        }
        "isleit.watch" => {
            let what = params.get("url").and_then(Value::as_str).ok_or("missing url")?;
            on_cmd(IpcCommand::Watch(what.to_string()));
            Ok(json!({"ok": true}))
        }
        "isleit.setNavStyle" => {
            let name = params
                .get("style")
                .and_then(Value::as_str)
                .ok_or("missing style")?;
            let style = NavStyle::from_name(name).ok_or("unknown style")?;
            on_cmd(IpcCommand::SetNavStyle(style));
            Ok(json!({"ok": true}))
        }
        "isleit.setClock12h" => {
            let enabled = params
                .get("enabled")
                .and_then(Value::as_bool)
                .ok_or("missing enabled")?;
            on_cmd(IpcCommand::SetClock12h(enabled));
            Ok(json!({"ok": true}))
        }
        "isleit.setOpacity" => {
            let opacity = params
                .get("opacity")
                .and_then(Value::as_f64)
                .ok_or("missing opacity")? as f32;
            on_cmd(IpcCommand::SetOpacity(opacity.clamp(0.15, 1.0)));
            Ok(json!({"ok": true}))
        }
        "isleit.registerPlugin" => {
            let id = params
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or("missing id")?
                .to_string();
            if is_own_id(&id) {
                return Err("reserved plugin id".into());
            }
            let plugin = PluginEntry {
                id,
                name: params
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("Plugin")
                    .to_string(),
                description: params
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                command: params
                    .get("command")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                poll_command: params
                    .get("poll_command")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                poll_secs: params
                    .get("poll_secs")
                    .and_then(Value::as_u64)
                    .unwrap_or(5)
                    .clamp(1, 300) as u32,
                accent: params.get("accent").and_then(Value::as_str).map(String::from),
                source: params
                    .get("source")
                    .and_then(Value::as_str)
                    .unwrap_or("rpc")
                    .to_string(),
                enabled: params.get("enabled").and_then(Value::as_bool).unwrap_or(true),
            };
            on_cmd(IpcCommand::RegisterPlugin(plugin));
            Ok(json!({"ok": true}))
        }
        "isleit.pushWidget" => {
            let id = params
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or("missing id")?
                .to_string();
            let card = LivePluginCard {
                id,
                title: params
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("Plugin")
                    .to_string(),
                value: params
                    .get("value")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                sub: params
                    .get("sub")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                badge: params.get("badge").and_then(Value::as_str).map(String::from),
                progress: params.get("progress").and_then(Value::as_f64).map(|v| (v as f32).clamp(0.0, 1.0)),
                accent: params.get("accent").and_then(Value::as_str).map(String::from),
                pulse: params.get("pulse").and_then(Value::as_bool).unwrap_or(false),
                command: params
                    .get("command")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                pid: params
                    .get("pid")
                    .and_then(Value::as_u64)
                    .and_then(|v| u32::try_from(v).ok())
                    .filter(|&p| p > 0),
                ttl_secs: params
                    .get("ttl_secs")
                    .and_then(Value::as_u64)
                    .map(|v| v.clamp(5, 86_400) as u32),
                updated_at: Timestamp::now(),
            };
            on_cmd(IpcCommand::PushWidget(card));
            Ok(json!({"ok": true}))
        }
        "isleit.removeWidget" => {
            let id = params
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or("missing id")?
                .to_string();
            on_cmd(IpcCommand::RemoveWidget(id));
            Ok(json!({"ok": true}))
        }
        "isleit.toast" => {
            let title = params
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let value = params
                .get("value")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if title.is_empty() && value.is_empty() {
                return Err("missing title or value".into());
            }
            let toast = LiveToast {
                title,
                value,
                accent: params.get("accent").and_then(Value::as_str).map(String::from),
                duration_ms: params
                    .get("duration_ms")
                    .and_then(Value::as_u64)
                    .unwrap_or(2400)
                    .clamp(600, 8000) as u32,
            };
            on_cmd(IpcCommand::Toast(toast));
            Ok(json!({"ok": true}))
        }
        "isleit.shelfAdd" => {
            let paths: Vec<PathBuf> = params
                .get("paths")
                .and_then(Value::as_array)
                .ok_or("missing paths")?
                .iter()
                .filter_map(Value::as_str)
                .map(PathBuf::from)
                .collect();
            let count = paths.len();
            on_cmd(IpcCommand::ShelfAdd(paths));
            Ok(json!({"added": count}))
        }
        "isleit.activityUpdate" => {
            let act = LiveActivity {
                id: params.get("id").and_then(Value::as_str).unwrap_or("op").into(),
                label: params.get("label").and_then(Value::as_str).unwrap_or("Working").into(),
                progress: (params.get("progress").and_then(Value::as_f64).unwrap_or(0.0) as f32).clamp(0.0, 1.0),
                updated_at: Timestamp::now(),
            };
            on_cmd(IpcCommand::ActivityUpdate(act));
            Ok(json!({"ok": true}))
        }
        "isleit.activityClear" => {
            let id = params.get("id").and_then(Value::as_str).unwrap_or("op").into();
            on_cmd(IpcCommand::ActivityClear(id));
            Ok(json!({"ok": true}))
        }
        "isleit.syncGlass" => {
            on_cmd(IpcCommand::SyncGlass {
                frost: params.get("frost").and_then(Value::as_f64).map(|v| v as f32),
                tint: params.get("tint").and_then(Value::as_f64).map(|v| v as f32),
                refraction: params.get("refraction").and_then(Value::as_f64).map(|v| v as f32),
                saturation: params.get("saturation").and_then(Value::as_f64).map(|v| v as f32),
                dark: params.get("dark").and_then(Value::as_bool),
            });
            Ok(json!({"ok": true}))
        }
        _ => Err(format!("unknown method: {method}")),
    }
}

fn write_json_response(stream: &mut std::net::TcpStream, status: u16, body: Value) -> std::io::Result<()> {
    let payload = body.to_string();
    let status_text = match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        _ => "Error",
    };
    let header = format!(
        "HTTP/1.1 {status} {status_text}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        payload.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(payload.as_bytes())?;
    stream.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn rpc_server_authenticates_and_dispatches() {
        let tmp = std::env::temp_dir().join(format!("hi-rpc-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let received = Arc::new(Mutex::new(Vec::new()));
        let rec_clone = received.clone();
        let info = start_rpc_server(&tmp, move |cmd| {
            rec_clone.lock().unwrap().push(format!("{cmd:?}"));
        })
        .unwrap();

        let mut stream = std::net::TcpStream::connect(("127.0.0.1", info.port)).unwrap();
        let body = json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "isleit.shelfAdd",
            "params": { "token": info.token, "paths": ["sample.txt"] }
        })
        .to_string();
        let req = format!(
            "POST /jsonrpc HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        stream.write_all(req.as_bytes()).unwrap();
        let mut resp = String::new();
        stream.read_to_string(&mut resp).unwrap();
        assert!(resp.contains("200 OK"), "{resp}");
        assert!(resp.contains("\"added\":1"), "{resp}");
        assert_eq!(received.lock().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ecosystem_rpc_methods_dispatch_and_validate() {
        let cmds = std::cell::RefCell::new(Vec::new());
        let call = |method: &str, params: Value| dispatch_rpc(method, &params, &|c| cmds.borrow_mut().push(c));

        assert!(call("isleit.pushWidget", json!({
            "id": "clackit",
            "title": "CLACKit",
            "value": "Thocky",
            "sub": "Linear · 80%",
            "progress": 0.8,
            "accent": "#F2D08F",
            "pid": 1234,
            "ttl_secs": 30
        })).is_ok());
        assert!(call("isleit.pushWidget", json!({ "id": "  " })).is_err());
        assert!(call("isleit.removeWidget", json!({ "id": "clackit" })).is_ok());
        assert!(call("isleit.toast", json!({ "title": "RGBit", "value": "Aurora", "duration_ms": 2000 })).is_ok());
        assert!(call("isleit.toast", json!({ "title": "", "value": "" })).is_err());
        assert!(call("isleit.registerPlugin", json!({
            "id": "stackit",
            "name": "STACKit",
            "accent": "#60A5FA",
            "command": "stackit.exe"
        })).is_ok());
        assert!(call("isleit.registerPlugin", json!({ "id": "isleit", "name": "Self" })).is_err());
        assert!(call("isleit.activityUpdate", json!({ "id": "ripit-1", "label": "Downloading", "progress": 0.65 })).is_ok());
        assert!(call("isleit.activityClear", json!({ "id": "ripit-1" })).is_ok());
        assert!(call("isleit.shelfAdd", json!({ "paths": ["a.mp4", "b.mp4"] })).is_ok());

        let cmds = cmds.into_inner();
        assert_eq!(cmds.len(), 7);
        if let IpcCommand::PushWidget(card) = &cmds[0] {
            assert_eq!(card.pid, Some(1234));
            assert_eq!(card.ttl_secs, Some(30));
            assert!(!card.is_expired(card.updated_at + SignedDuration::from_secs(10)));
            assert!(card.is_expired(card.updated_at + SignedDuration::from_secs(31)));
        } else {
            panic!("expected PushWidget");
        }
    }
}
