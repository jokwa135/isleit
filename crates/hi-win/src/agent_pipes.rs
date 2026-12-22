//! Windows Named Pipe servers for coding agent hook integration
//! (`\\.\pipe\ISLEit.AgentEvents.v1` and `\\.\pipe\ISLEit.AgentAsks.v1`).

#![allow(unsafe_op_in_unsafe_fn)]

use std::sync::Arc;

use hi_core::agents::{ActivityHub, AgentEventPayload, AgentKind, AgentQuestion};
use windows::Win32::Foundation::{CloseHandle, ERROR_PIPE_CONNECTED, HANDLE};
use windows::Win32::Storage::FileSystem::{
    FlushFileBuffers, PIPE_ACCESS_DUPLEX, PIPE_ACCESS_INBOUND, ReadFile, WriteFile,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
    PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};
use windows_core::PCWSTR;

pub const EVENTS_PIPE: &str = r"\\.\pipe\ISLEit.AgentEvents.v1";
pub const ASKS_PIPE: &str = r"\\.\pipe\ISLEit.AgentAsks.v1";

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Spawns background named-pipe listeners feeding the shared `ActivityHub`.
pub fn start_agent_pipes(hub: Arc<ActivityHub>) {
    let hub_ev = hub.clone();
    let _ = std::thread::Builder::new()
        .name("hi-agent-events".into())
        .spawn(move || events_pipe_loop(hub_ev));

    let _ = std::thread::Builder::new()
        .name("hi-agent-asks".into())
        .spawn(move || asks_pipe_loop(hub));
}

fn events_pipe_loop(hub: Arc<ActivityHub>) {
    let pipe_w = to_wide(EVENTS_PIPE);
    loop {
        let handle = unsafe {
            CreateNamedPipeW(
                PCWSTR(pipe_w.as_ptr()),
                PIPE_ACCESS_INBOUND,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                PIPE_UNLIMITED_INSTANCES,
                0,
                16 * 1024,
                0,
                None,
            )
        };
        if handle.is_invalid() {
            std::thread::sleep(std::time::Duration::from_millis(500));
            continue;
        }
        let connected = match unsafe { ConnectNamedPipe(handle, None) } {
            Ok(()) => true,
            Err(e) => e.code() == windows_core::HRESULT::from_win32(ERROR_PIPE_CONNECTED.0),
        };
        if connected {
            let mut buf = vec![0u8; 16 * 1024];
            let mut read = 0u32;
            let ok = unsafe { ReadFile(handle, Some(&mut buf), Some(&mut read), None).is_ok() };
            if ok && read > 0 {
                let text = String::from_utf8_lossy(&buf[..read as usize]);
                for line in text.lines() {
                    if let Ok(ev) = serde_json::from_str::<AgentEventPayload>(line.trim()) {
                        hub.record_event(ev);
                    }
                }
            }
            unsafe {
                let _ = DisconnectNamedPipe(handle);
            }
        }
        unsafe {
            let _ = CloseHandle(handle);
        }
    }
}

fn asks_pipe_loop(hub: Arc<ActivityHub>) {
    let pipe_w = to_wide(ASKS_PIPE);
    loop {
        let handle = unsafe {
            CreateNamedPipeW(
                PCWSTR(pipe_w.as_ptr()),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                PIPE_UNLIMITED_INSTANCES,
                8 * 1024,
                16 * 1024,
                0,
                None,
            )
        };
        if handle.is_invalid() {
            std::thread::sleep(std::time::Duration::from_millis(500));
            continue;
        }
        let connected = match unsafe { ConnectNamedPipe(handle, None) } {
            Ok(()) => true,
            Err(e) => e.code() == windows_core::HRESULT::from_win32(ERROR_PIPE_CONNECTED.0),
        };
        if connected {
            let hub_clone = hub.clone();
            let raw = handle.0 as isize;
            std::thread::spawn(move || handle_ask_client(HANDLE(raw as *mut _), hub_clone));
        } else {
            unsafe {
                let _ = CloseHandle(handle);
            }
        }
    }
}

fn handle_ask_client(handle: HANDLE, hub: Arc<ActivityHub>) {
    let mut buf = vec![0u8; 16 * 1024];
    let mut read = 0u32;
    let ok = unsafe { ReadFile(handle, Some(&mut buf), Some(&mut read), None).is_ok() };
    if ok && read > 0
        && let Ok(v) = serde_json::from_slice::<serde_json::Value>(&buf[..read as usize])
    {
        let session_id = v
            .get("session_id")
            .and_then(|x| x.as_str())
            .unwrap_or("agent")
            .to_string();
        let ask_id = v
            .get("ask_id")
            .and_then(|x| x.as_str())
            .unwrap_or("ask-1")
            .to_string();
        let prompt = v
            .get("prompt")
            .and_then(|x| x.as_str())
            .unwrap_or("Agent needs your input")
            .to_string();
        let options: Vec<String> = v
            .get("options")
            .and_then(|x| x.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|i| i.as_str().map(str::to_string))
                    .collect()
            })
            .filter(|o: &Vec<String>| !o.is_empty())
            .unwrap_or_else(|| vec!["Allow".into(), "Deny".into()]);

        let kind: AgentKind = v
            .get("kind")
            .cloned()
            .and_then(|k| serde_json::from_value(k).ok())
            .unwrap_or(AgentKind::ClaudeCode);
        let (tx, rx) = std::sync::mpsc::channel();
        hub.register_question(
            session_id,
            kind,
            AgentQuestion {
                ask_id,
                prompt,
                options,
            },
            tx,
        );
        if let Ok(answer) = rx.recv_timeout(std::time::Duration::from_secs(300)) {
            let line = format!("{answer}\n");
            let mut written = 0u32;
            unsafe {
                let _ = WriteFile(handle, Some(line.as_bytes()), Some(&mut written), None);
                let _ = FlushFileBuffers(handle);
            }
        }
    }
    unsafe {
        let _ = DisconnectNamedPipe(handle);
        let _ = CloseHandle(handle);
    }
}
