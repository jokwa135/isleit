//! Windows Notification capture:
//! 1. WinRT `UserNotificationListener` (when running with MSIX package identity)
//! 2. Shared read-only scanner for `%LOCALAPPDATA%\Microsoft\Windows\Notifications\wpndatabase.db`
//!    (+ `-wal`), enabling live OS toast capture on standalone unpackaged `.exe` installs.

use std::collections::HashSet;
use std::fs::OpenOptions;
use std::io::Read;
use std::os::windows::fs::OpenOptionsExt;
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

use chrono::{TimeZone, Utc};
use hi_core::stores::NotificationItem;
use windows::UI::Notifications::Management::{
    UserNotificationListener, UserNotificationListenerAccessStatus,
};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds};

/// Polls active Windows toast notifications (MSIX/desktop WinRT listener first, then unpackaged WPN DB).
pub fn poll_notifications() -> Vec<NotificationItem> {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_MULTITHREADED,
        );
    }
    let winrt = poll_winrt_notifications();
    if !winrt.is_empty() {
        return winrt;
    }
    poll_wpn_database()
}

fn poll_winrt_notifications() -> Vec<NotificationItem> {
    let Ok(listener) = UserNotificationListener::Current() else {
        return Vec::new();
    };
    let Ok(access_op) = listener.RequestAccessAsync() else {
        return Vec::new();
    };
    let Ok(status) = access_op.join() else {
        return Vec::new();
    };
    if status != UserNotificationListenerAccessStatus::Allowed {
        return Vec::new();
    }
    let Ok(list_op) = listener.GetNotificationsAsync(NotificationKinds::Toast) else {
        return Vec::new();
    };
    let Ok(list) = list_op.join() else {
        return Vec::new();
    };
    let count = list.Size().unwrap_or(0);
    let mut out = Vec::with_capacity(count as usize);
    let toast_kind = KnownNotificationBindings::ToastGeneric().ok();

    for i in 0..count {
        let Ok(n) = list.GetAt(i) else { continue };
        let id = n.Id().unwrap_or(0) as u64;
        let app_name = n
            .AppInfo()
            .ok()
            .and_then(|a| a.DisplayInfo().ok())
            .and_then(|d| d.DisplayName().ok())
            .map(|s| s.to_string_lossy())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Windows".into());

        let mut title = String::new();
        let mut body = String::new();
        if let Some(ref tk) = toast_kind
            && let Ok(notif) = n.Notification()
            && let Ok(visual) = notif.Visual()
            && let Ok(binding) = visual.GetBinding(tk)
            && let Ok(elems) = binding.GetTextElements()
        {
            let ec = elems.Size().unwrap_or(0);
            if ec >= 1
                && let Ok(el) = elems.GetAt(0)
            {
                title = el.Text().map(|s| s.to_string_lossy()).unwrap_or_default();
            }
            if ec >= 2
                && let Ok(el) = elems.GetAt(1)
            {
                body = el.Text().map(|s| s.to_string_lossy()).unwrap_or_default();
            }
        }

        let received_at = n
            .CreationTime()
            .ok()
            .and_then(|dt| {
                let unix_ticks = dt.UniversalTime - 116_444_736_000_000_000;
                Utc.timestamp_opt(unix_ticks / 10_000_000, 0).single()
            })
            .unwrap_or_else(Utc::now);

        if !title.is_empty() || !body.is_empty() {
            out.push(NotificationItem {
                id,
                app_name,
                title,
                body,
                received_at,
                read: false,
            });
        }
    }
    out
}

fn read_shared(path: &std::path::Path) -> Option<Vec<u8>> {
    // FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE = 7
    let mut f = OpenOptions::new().read(true).share_mode(7).open(path).ok()?;
    let mut buf = Vec::new();
    let _ = f.read_to_end(&mut buf);
    Some(buf)
}

fn unescape_xml(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .trim()
        .to_string()
}

fn hash_id(a: &str, b: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for byte in a.as_bytes().iter().chain(b.as_bytes()) {
        h ^= *byte as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn extract_toasts(bytes: &[u8], seen: &mut HashSet<u64>, out: &mut Vec<NotificationItem>) {
    let text = String::from_utf8_lossy(bytes);
    let mut pos = 0usize;
    while let Some(rel) = text[pos..].find("<toast") {
        let start = pos + rel;
        let end_rel = match text[start..].find("</toast>") {
            Some(e) if e < 4096 => e + 8,
            _ => {
                pos = start + 6;
                continue;
            }
        };
        let block = &text[start..start + end_rel];
        pos = start + end_rel;

        let mut texts = Vec::new();
        let mut tpos = 0usize;
        while let Some(tr) = block[tpos..].find("<text") {
            let ts = tpos + tr;
            let Some(gt) = block[ts..].find('>') else { break };
            let val_start = ts + gt + 1;
            let Some(te) = block[val_start..].find("</text>") else { break };
            let raw = &block[val_start..val_start + te];
            let clean = unescape_xml(raw);
            if !clean.is_empty() {
                texts.push(clean);
            }
            tpos = val_start + te + 7;
            if texts.len() >= 2 {
                break;
            }
        }
        if texts.is_empty() {
            continue;
        }
        let title = texts[0].clone();
        let body = texts.get(1).cloned().unwrap_or_default();
        let id = hash_id(&title, &body);
        if seen.insert(id) {
            out.push(NotificationItem {
                id,
                app_name: "System".into(),
                title,
                body,
                received_at: Utc::now(),
                read: false,
            });
        }
    }
}

type WpnSig = (u64, u64, u64, u64, u64);
static LAST_WPN_SIG: Mutex<Option<WpnSig>> = Mutex::new(None);

fn file_sig(path: &std::path::Path) -> (u64, u64) {
    let Ok(m) = std::fs::metadata(path) else {
        return (0, 0);
    };
    let len = m.len();
    let secs = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    (len, secs)
}

fn wal_fingerprint(path: &std::path::Path) -> u64 {
    let Ok(mut f) = OpenOptions::new().read(true).share_mode(7).open(path) else {
        return 0;
    };
    let mut buf = Vec::new();
    if f.read_to_end(&mut buf).is_err() {
        return 0;
    }
    let mut h: u64 = 0xcbf29ce484222325 ^ (buf.len() as u64);
    // Sample header + stride across WAL frames so in-place SQLite WAL overwrites always bust cache
    let stride = (buf.len() / 256).max(1);
    let mut i = 0usize;
    while i < buf.len() {
        h ^= buf[i] as u64;
        h = h.wrapping_mul(0x100000001b3);
        i += stride;
    }
    h
}

/// Reads live Windows toast payloads directly from `wpndatabase.db` and `wpndatabase.db-wal`.
fn poll_wpn_database() -> Vec<NotificationItem> {
    let Some(base) = dirs::data_local_dir() else {
        return Vec::new();
    };
    let notif_dir = base.join("Microsoft").join("Windows").join("Notifications");
    let wal_path = notif_dir.join("wpndatabase.db-wal");
    let db_path = notif_dir.join("wpndatabase.db");
    let (wl, wt) = file_sig(&wal_path);
    let (dl, dt) = file_sig(&db_path);
    let wal_hash = wal_fingerprint(&wal_path);
    let sig = (wl, wt, dl, dt, wal_hash);
    {
        let mut guard = LAST_WPN_SIG.lock().unwrap_or_else(|p| p.into_inner());
        if *guard == Some(sig) {
            return Vec::new();
        }
        *guard = Some(sig);
    }

    let mut seen = HashSet::new();
    let mut out = Vec::new();

    // Check WAL first (newest uncheckpointed notifications), then main DB
    for path in [&wal_path, &db_path] {
        if let Some(bytes) = read_shared(path) {
            extract_toasts(&bytes, &mut seen, &mut out);
        }
    }
    if out.len() > 25 {
        let start = out.len() - 25;
        out.drain(..start);
    }
    out.reverse();
    out
}
