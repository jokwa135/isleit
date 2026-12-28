//! Live BatTray integration (Rustyfiles battery status add-on).
//!
//! Reads `%APPDATA%\BatTray\status.json` when fresh (modified within 600s) and falls back
//! to `battray.exe --probe --json` (hidden `CREATE_NO_WINDOW`) joined with `%APPDATA%\BatTray\history.ini`
//! sparkline samples so real wireless peripheral names, icons, and live levels appear in ISLEit.

use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use hi_core::ipc::LivePluginCard;
use serde::Deserialize;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Debug, Default)]
pub struct BatteryDeviceInfo {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub sub: String,
    pub percent: u8,
    pub charging: bool,
    pub pinned: bool,
    pub eta_minutes: Option<u32>,
    pub history: Vec<u8>,
}

#[derive(Debug, Deserialize)]
struct BatTrayStatus {
    #[serde(default)]
    devices: Vec<BatTrayDevice>,
}

#[derive(Debug, Deserialize)]
struct BatTrayDevice {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    connection: String,
    #[serde(default)]
    percent: Option<u8>,
    #[serde(default)]
    status: String,
    #[serde(default)]
    eta_minutes: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct InstalledAddon {
    #[serde(default)]
    version: String,
    #[serde(default)]
    exe: String,
}

fn battray_dir() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("BatTray"))
}

pub fn accent_for_pct(pct: u8, charging: bool) -> &'static str {
    if charging {
        "#4ADE80"
    } else if pct <= 20 {
        "#E78A4E"
    } else if pct <= 50 {
        "#F2D08F"
    } else {
        "#4ADE80"
    }
}

/// Formats ALL-CAPS hardware strings (e.g. `ROG GLADIUS III WIRELESS`) into clean Title Case
/// while preserving acronyms and model codes (`ROG`, `TUF`, `MQT52`, `III`, `2.4G`).
pub fn format_device_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "Peripheral".into();
    }
    let has_lower = trimmed.chars().any(|c| c.is_ascii_lowercase());
    if has_lower {
        return trimmed.to_string();
    }
    const KEEP_UPPER: &[&str] = &[
        "ROG", "TUF", "RGB", "USB", "BT", "PRO", "DPI", "LED", "II", "III", "IV", "VI", "TWS",
        "ANC", "DAC", "HX", "GPRO",
    ];
    trimmed
        .split_whitespace()
        .map(|tok| {
            let up = tok.to_ascii_uppercase();
            if KEEP_UPPER.contains(&up.as_str()) || tok.chars().any(|c| c.is_ascii_digit()) {
                up
            } else if up == "GHZ" {
                "GHz".to_string()
            } else {
                let mut chars = tok.chars();
                match chars.next() {
                    Some(first) => {
                        let mut s = String::with_capacity(tok.len());
                        s.push(first.to_ascii_uppercase());
                        for c in chars {
                            s.push(c.to_ascii_lowercase());
                        }
                        s
                    }
                    None => String::new(),
                }
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn format_eta(mins: u32) -> String {
    if mins >= 60 {
        let h = mins / 60;
        let m = mins % 60;
        if m == 0 || h >= 10 {
            format!("{h}h")
        } else {
            format!("{h}h {m}m")
        }
    } else {
        format!("{mins}m")
    }
}

fn read_pinned_device_id(dir: &Path) -> Option<String> {
    let cfg = std::fs::read_to_string(dir.join("config.ini")).ok()?;
    for line in cfg.lines() {
        let line = line.trim();
        if let Some((k, v)) = line.split_once('=')
            && k.trim() == "pinned_device_id"
        {
            let val = v.trim();
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

fn read_history_map(dir: &Path) -> HashMap<String, Vec<u8>> {
    let mut map = HashMap::new();
    let Ok(text) = std::fs::read_to_string(dir.join("history.ini")) else {
        return map;
    };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, val)) = line.split_once('=') else {
            continue;
        };
        let parts: Vec<&str> = val.split('|').collect();
        if parts.len() < 3 {
            continue;
        }
        let samples: Vec<u8> = parts[2]
            .split(',')
            .filter_map(|s| s.split_once(':')?.1.parse::<u8>().ok().map(|p| p.min(100)))
            .collect();
        if !samples.is_empty() {
            let len = samples.len();
            let recent: Vec<u8> = samples.into_iter().skip(len.saturating_sub(14)).collect();
            let dev_id = key.strip_prefix("device:").unwrap_or(key).to_string();
            map.insert(dev_id, recent);
        }
    }
    map
}

fn find_battray_exe() -> Option<PathBuf> {
    if let Some(local) = dirs::data_local_dir() {
        let addon_dir = local.join("rustyfiles-addons").join("battray");
        if let Ok(bytes) = std::fs::read(addon_dir.join("installed.json"))
            && let Ok(meta) = serde_json::from_slice::<InstalledAddon>(&bytes)
            && !meta.version.is_empty()
            && !meta.exe.is_empty()
        {
            let candidate = addon_dir.join(&meta.version).join(&meta.exe);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        if let Ok(rd) = std::fs::read_dir(&addon_dir) {
            let mut candidates: Vec<(SystemTime, PathBuf)> = rd
                .flatten()
                .filter_map(|e| {
                    let p = e.path().join("battray.exe");
                    if p.is_file() {
                        let m = p.metadata().ok().and_then(|md| md.modified().ok()).unwrap_or(SystemTime::UNIX_EPOCH);
                        Some((m, p))
                    } else {
                        None
                    }
                })
                .collect();
            candidates.sort_by_key(|a| std::cmp::Reverse(a.0));
            if let Some((_, p)) = candidates.into_iter().next() {
                return Some(p);
            }
        }
        let prog = local.join("Programs").join("BatTray").join("battray.exe");
        if prog.is_file() {
            return Some(prog);
        }
    }
    if let Ok(path_env) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_env) {
            let p = dir.join("battray.exe");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn is_fresh_file(path: &Path, max_age: Duration) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    let Ok(modified) = meta.modified() else {
        return false;
    };
    SystemTime::now().duration_since(modified).is_ok_and(|age| age <= max_age)
}

fn parse_status_devices(
    parsed: BatTrayStatus,
    pinned_id: Option<&str>,
    history_map: &HashMap<String, Vec<u8>>,
) -> Vec<BatteryDeviceInfo> {
    let mut out = Vec::new();
    for d in parsed.devices.into_iter().filter(|d| d.percent.is_some()) {
        let pct = d.percent.unwrap_or(0).min(100);
        let charging = d.status.eq_ignore_ascii_case("charging");
        let sub = if charging {
            "Charging".to_string()
        } else if let Some(eta) = d.eta_minutes.filter(|&m| m > 0) {
            if !d.connection.is_empty() {
                format!("{} · {}", d.connection, format_eta(eta))
            } else {
                format_eta(eta)
            }
        } else if !d.connection.is_empty() {
            d.connection.clone()
        } else if !d.kind.is_empty() {
            d.kind.clone()
        } else {
            "Wireless".to_string()
        };
        let is_pinned = pinned_id == Some(d.id.as_str());
        let history = history_map
            .get(&d.id)
            .cloned()
            .unwrap_or_else(|| vec![pct]);
        out.push(BatteryDeviceInfo {
            id: d.id,
            name: format_device_name(&d.name),
            kind: d.kind,
            sub,
            percent: pct,
            charging,
            pinned: is_pinned,
            eta_minutes: d.eta_minutes,
            history,
        });
    }
    out.sort_by_key(|a| std::cmp::Reverse(a.pinned));
    out
}

/// Polls live BatTray peripheral devices (`status.json` if fresh, else `battray.exe --probe --json`).
pub fn poll_battray_devices() -> Vec<BatteryDeviceInfo> {
    let dir = battray_dir();
    let pinned_id = dir.as_deref().and_then(read_pinned_device_id);
    let history_map = dir.as_deref().map(read_history_map).unwrap_or_default();

    // 1. Primary: fresh `%APPDATA%\BatTray\status.json` (<= 10 min old)
    if let Some(ref d) = dir {
        let status_path = d.join("status.json");
        if is_fresh_file(&status_path, Duration::from_secs(600))
            && let Ok(bytes) = std::fs::read(&status_path)
            && let Ok(parsed) = serde_json::from_slice::<BatTrayStatus>(&bytes)
        {
            let out = parse_status_devices(parsed, pinned_id.as_deref(), &history_map);
            if !out.is_empty() {
                return out;
            }
        }
    }

    // 2. Live HID/Bluetooth probe via `battray.exe --probe --json`
    if let Some(exe) = find_battray_exe()
        && let Ok(output) = std::process::Command::new(exe)
            .args(["--probe", "--json"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        && output.status.success()
        && let Ok(parsed) = serde_json::from_slice::<BatTrayStatus>(&output.stdout)
    {
        return parse_status_devices(parsed, pinned_id.as_deref(), &history_map);
    }

    Vec::new()
}

/// Converts polled BatTray devices into up to 2 `LivePluginCard`s for the Live dashboard.
pub fn to_live_cards(devices: &[BatteryDeviceInfo]) -> Vec<LivePluginCard> {
    devices
        .iter()
        .take(2)
        .map(|d| {
            let short_sub = if d.charging {
                "Charging".to_string()
            } else {
                d.sub
                    .split(" · ")
                    .next()
                    .unwrap_or(&d.sub)
                    .to_string()
            };
            LivePluginCard {
                id: format!("battray:{}", d.id),
                title: d.name.clone(),
                value: format!("{}%", d.percent),
                sub: short_sub,
                badge: Some(d.kind.clone()),
                progress: Some(d.percent as f32 / 100.0),
                accent: Some(accent_for_pct(d.percent, d.charging).into()),
                pulse: false,
                command: String::new(),
                pid: None,
                ttl_secs: None,
                updated_at: jiff::Timestamp::now(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_uppercase_device_names_cleanly() {
        assert_eq!(format_device_name("ROG GLADIUS III WIRELESS"), "ROG Gladius III Wireless");
        assert_eq!(format_device_name("Monster Maxstar MQT52"), "Monster Maxstar MQT52");
        assert_eq!(format_device_name("TUF GAMING H3 WIRELESS"), "TUF Gaming H3 Wireless");
    }
}
