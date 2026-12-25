//! Windows Notification capture:
//! 1. WinRT `UserNotificationListener` (when Windows grants access)
//! 2. Shared read-only scanner for `%LOCALAPPDATA%\Microsoft\Windows\Notifications\wpndatabase.db`
//!    (+ `-wal`), enabling live OS toast capture on standalone unpackaged `.exe` installs.

use std::collections::{HashMap, HashSet};
use std::fs::OpenOptions;
use std::io::Read;
use std::os::windows::fs::OpenOptionsExt;
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

use hi_core::stores::NotificationItem;
use jiff::{SignedDuration, Timestamp};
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
    let mut items = poll_winrt_notifications().unwrap_or_else(poll_wpn_database);
    add_senders(&mut items);
    items
}

/// App id, app name, link and arguments of a notification.
#[derive(Clone, Default)]
struct Sender {
    app_id: String,
    app_name: Option<String>,
    link: String,
    args: String,
}

/// Fills in who sent each notification and where a click on it leads, from what Windows stored with it.
fn add_senders(items: &mut [NotificationItem]) {
    static KNOWN: Mutex<Option<HashMap<u64, Sender>>> = Mutex::new(None);
    let mut guard = KNOWN.lock().unwrap_or_else(|p| p.into_inner());
    let known = guard.get_or_insert_default();
    let key = |n: &NotificationItem| hash_id(&n.title, &n.body);
    if items.iter().any(|n| !known.contains_key(&key(n)))
        && let Some(base) = dirs::data_local_dir()
    {
        let mut names: HashMap<String, Option<String>> = HashMap::new();
        let _ = crate::apps::each_notification(&base.join(r"Microsoft\Windows\Notifications\wpndatabase.db"), |app, payload| {
            for n in extract_toasts(payload, &mut HashSet::new()) {
                let app_name = names.entry(app.to_string()).or_insert_with(|| crate::apps::name(app)).clone();
                known.insert(n.id, Sender { app_id: app.to_string(), app_name, link: n.link, args: n.args });
            }
        });
    }
    for n in items {
        // One that Windows no longer holds is not looked up again
        let s = known.entry(key(n)).or_default();
        if !s.app_id.is_empty() {
            (n.app_id, n.link, n.args) = (s.app_id.clone(), s.link.clone(), s.args.clone());
            n.app_name = s.app_name.clone().unwrap_or_else(|| n.app_name.clone());
        }
    }
}

/// Where a click on this toast leads: an address, or arguments for the app.
fn click_target(toast: &str) -> (String, String) {
    let mut quote = None;
    let end = toast.find(|c: char| {
        match quote {
            Some(q) if c == q => quote = None,
            None if c == '"' || c == '\'' => quote = Some(c),
            None => return c == '>',
            _ => {}
        }
        false
    });
    let tag = &toast[..end.unwrap_or(0)];
    let attr = |name: &str| {
        let (_, rest) = tag.split_once(&format!(" {name}="))?;
        let quote = rest.chars().next()?;
        rest[1..].split_once(quote).map(|(v, _)| unescape_xml(v))
    };
    let launch = attr("launch").unwrap_or_default();
    if attr("activationType").is_some_and(|t| t == "protocol") { (launch, String::new()) } else { (String::new(), launch) }
}

/// Returns `None` when Windows does not grant this process listener access.
fn poll_winrt_notifications() -> Option<Vec<NotificationItem>> {
    let listener = UserNotificationListener::Current().ok()?;
    let status = listener.RequestAccessAsync().ok()?.join().ok()?;
    if status != UserNotificationListenerAccessStatus::Allowed {
        return None;
    }
    let Ok(list) = listener
        .GetNotificationsAsync(NotificationKinds::Toast)
        .and_then(|op| op.join())
    else {
        return Some(Vec::new());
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
                Timestamp::from_second(unix_ticks / 10_000_000).ok()
            })
            .unwrap_or_else(Timestamp::now);

        if !title.is_empty() || !body.is_empty() {
            out.push(NotificationItem {
                id,
                app_name,
                app_id: n.AppInfo().and_then(|a| a.AppUserModelId()).map(|s| s.to_string_lossy()).unwrap_or_default(),
                link: String::new(),
                args: String::new(),
                title,
                body,
                received_at,
                read: false,
            });
        }
    }
    Some(out)
}

fn read_shared(path: &std::path::Path) -> Option<Vec<u8>> {
    // FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE = 7
    let mut f = OpenOptions::new().read(true).share_mode(7).open(path).ok()?;
    let mut buf = Vec::new();
    let _ = f.read_to_end(&mut buf);
    Some(buf)
}

fn unescape_xml(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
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

/// Returns the toasts in `bytes` whose id was not in `seen`, in file order.
fn extract_toasts(bytes: &[u8], seen: &mut HashSet<u64>) -> Vec<NotificationItem> {
    let mut out = Vec::new();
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
            let (link, args) = click_target(block);
            out.push(NotificationItem {
                id,
                app_name: "System".into(),
                app_id: String::new(),
                link,
                args,
                title,
                body,
                received_at: Timestamp::now(),
                read: false,
            });
        }
    }
    out
}

/// Toasts not returned by an earlier scan, newest first, at most `MAX_TOASTS`.
fn unseen_toasts(wal: &[u8], db: &[u8], seen: &mut HashSet<u64>) -> Vec<NotificationItem> {
    // SQLite appends to the WAL, so its last toast is the newest; the main file is older
    let mut out = extract_toasts(wal, seen);
    out.reverse();
    out.extend(extract_toasts(db, seen));
    out.truncate(MAX_TOASTS);
    let now = Timestamp::now();
    for (age, item) in out.iter_mut().enumerate() {
        item.received_at = now - SignedDuration::from_millis(age as i64);
    }
    out
}

type WpnSig = (u64, u64, u64, u64, u64);

struct WpnScan {
    sig: WpnSig,
    seen: HashSet<u64>,
}

static WPN_SCAN: Mutex<Option<WpnScan>> = Mutex::new(None);
const MAX_TOASTS: usize = 25;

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

    let mut guard = WPN_SCAN.lock().unwrap_or_else(|p| p.into_inner());
    let scan = guard.get_or_insert_with(|| WpnScan { sig: WpnSig::default(), seen: HashSet::new() });
    if scan.sig == sig {
        return Vec::new();
    }
    scan.sig = sig;
    unseen_toasts(
        &read_shared(&wal_path).unwrap_or_default(),
        &read_shared(&db_path).unwrap_or_default(),
        &mut scan.seen,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toast(title: &str) -> String {
        format!("junk<toast><visual><text>{title}</text><text>body</text></visual></toast>")
    }

    #[test]
    fn a_toast_says_where_its_click_leads() {
        let of = |tag: &str| click_target(&format!("<toast {tag}><visual/></toast>"));
        assert_eq!(of(r#"launch="app://a?x=1&amp;y=>2" activationType="protocol""#), ("app://a?x=1&y=>2".into(), String::new()));
        assert_eq!(of("launch='action=view'"), (String::new(), "action=view".into()));
        assert_eq!(of(r#"scenario="reminder""#), Default::default());
        assert_eq!(click_target("<toast><actions><action launch=\"no\"/></actions>"), Default::default());
    }

    #[test]
    fn newest_toasts_survive_a_full_database_and_are_returned_once() {
        let db: String = (0..40).map(|i| toast(&format!("old {i}"))).collect();
        let wal = toast("new 1") + &toast("new 2");
        let mut seen = HashSet::new();

        let first = unseen_toasts(wal.as_bytes(), db.as_bytes(), &mut seen);
        assert_eq!(first.len(), MAX_TOASTS);
        assert_eq!((first[0].title.as_str(), first[1].title.as_str()), ("new 2", "new 1"));
        assert!(first[0].received_at > first[1].received_at);

        let wal = wal + &toast("new 3");
        let second = unseen_toasts(wal.as_bytes(), db.as_bytes(), &mut seen);
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].title, "new 3");
    }
}
