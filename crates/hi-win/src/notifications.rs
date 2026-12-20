//! Windows Notification Listener (`UserNotificationListener`) polling.

use chrono::{TimeZone, Utc};
use hi_core::stores::NotificationItem;
use windows::UI::Notifications::Management::{
    UserNotificationListener, UserNotificationListenerAccessStatus,
};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds};

/// Polls active Windows toast notifications when access is granted by Windows.
/// Safely returns an empty list on unpackaged runs where UserNotificationListener is unavailable.
pub fn poll_notifications() -> Vec<NotificationItem> {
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
                // Windows FILETIME (100ns ticks since 1601-01-01) -> Unix seconds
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
