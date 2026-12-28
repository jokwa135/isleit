# Integrating Apps & Plugins with ISLEit

ISLEit exposes zero-friction integration paths for the entire **`-it` suite** (**CLACKit**, **STACKit**, **RGBit**, **RIPit**, **WIPEit**, **INFRAREDit**, **INTERPOLATEit**) and any third-party desktop app or script.

---

## 1. Suite Discovery & Ecosystem Map

ISLEit automatically discovers installed apps from three locations:

1. `%LOCALAPPDATA%\isleit\plugins\*.json` (drop-in plugin manifests)
2. `%LOCALAPPDATA%\rustyfiles-addons\<id>\<version>\` (Rustyfiles add-ons)
3. `%LOCALAPPDATA%\Programs\<AppName>\` (per-user Windows installs of sibling `-it` apps)

| App | Default ID | Default Accent | Typical ISLEit Surface |
| :--- | :--- | :--- | :--- |
| **CLACKit** | `clackit` | `#F2D08F` | Live card (`pushWidget`: active switch profile + volume) + profile switch toasts |
| **STACKit** | `stackit` | `#60A5FA` | Live focus/task progress (`activityUpdate` / `activityClear`) + `shelfAdd` |
| **RGBit** | `rgbit` | `#A78BFA` | Live card (active lighting scene/preset) + lighting change toasts |
| **RIPit** | `ripit` | `#F87171` | Live download/rip progress (`activityUpdate` / `pushWidget`) + completion toasts + `shelfAdd` |
| **WIPEit** | `wipeit` | `#34D399` | Live cleanup progress (`activityUpdate`) + reclaimed-space toasts |
| **INFRAREDit** | `infraredit` | `#FB7185` | Live card (active IR remote & armed/sending state) + blast/capture toasts |
| **INTERPOLATEit** | `interpolateit` | `#38BDF8` | Live card (playback FPS & target) + export `activityUpdate` + `shelfAdd` |

---

## 2. One-Line CLI (Any App or Script)

No auth boilerplate needed — `isleit.exe` reads `%LOCALAPPDATA%\isleit\rpc.json` automatically:

```powershell
# Live Dynamic Island toast banner
isleit.exe --toast "CLACKit" "Thocky Profile"

# Push a live dashboard card (stays on the Live tab + compact pill)
isleit.exe --push clackit "CLACKit" "Thocky" "Linear · 85%" "#F2D08F"

# Remove a live card
isleit.exe --clear clackit

# Switch shape or opacity dynamically
isleit.exe --shape notch
isleit.exe --opacity 0.88
```

---

## 3. Local JSON-RPC 2.0 API (High-Frequency Live Apps)

Read `%LOCALAPPDATA%\isleit\rpc.json` (`{"port": ..., "token": "...", "pid": ...}`) and `POST` to `http://127.0.0.1:<port>/`:

### Health Check (`isleit.ping`)
```json
{
  "jsonrpc": "2.0",
  "id": 0,
  "method": "isleit.ping",
  "params": { "token": "<token>" }
}
```

### Push Live Dashboard Card (`isleit.pushWidget`)
Pass optional `pid` (your process ID) and/or `ttl_secs` (`5..86400`) so ISLEit automatically cleans up stale cards if your app exits unexpectedly without calling `isleit.removeWidget`.

```json
{
  "jsonrpc": "2.0",
  "id": 1,
  "method": "isleit.pushWidget",
  "params": {
    "token": "<token>",
    "id": "clackit",
    "title": "CLACKit",
    "value": "Thocky",
    "sub": "Linear · 85%",
    "badge": "ON",
    "progress": 0.85,
    "accent": "#F2D08F",
    "pulse": true,
    "pid": 12345,
    "ttl_secs": 300,
    "command": "C:\\Path\\To\\clackit.exe"
  }
}
```

### Remove Live Dashboard Card (`isleit.removeWidget`)
```json
{
  "jsonrpc": "2.0",
  "id": 2,
  "method": "isleit.removeWidget",
  "params": {
    "token": "<token>",
    "id": "clackit"
  }
}
```

### Trigger Live Toast (`isleit.toast`)
```json
{
  "jsonrpc": "2.0",
  "id": 3,
  "method": "isleit.toast",
  "params": {
    "token": "<token>",
    "title": "RIPit",
    "value": "clip_1080p.mp4 saved",
    "accent": "#F87171",
    "duration_ms": 2600
  }
}
```

### Live Progress Activity (`isleit.activityUpdate` / `isleit.activityClear`)
```json
{
  "jsonrpc": "2.0",
  "id": 4,
  "method": "isleit.activityUpdate",
  "params": {
    "token": "<token>",
    "id": "wipeit-clean",
    "label": "WIPEit · Cleaning caches",
    "progress": 0.64
  }
}
```

```json
{
  "jsonrpc": "2.0",
  "id": 5,
  "method": "isleit.activityClear",
  "params": {
    "token": "<token>",
    "id": "wipeit-clean"
  }
}
```

### Send Files to Shelf (`isleit.shelfAdd`)
```json
{
  "jsonrpc": "2.0",
  "id": 6,
  "method": "isleit.shelfAdd",
  "params": {
    "token": "<token>",
    "paths": ["D:\\Exports\\clip_1080p.mp4"]
  }
}
```

### Register Plugin (`isleit.registerPlugin`)
```json
{
  "jsonrpc": "2.0",
  "id": 7,
  "method": "isleit.registerPlugin",
  "params": {
    "token": "<token>",
    "id": "rgbit",
    "name": "RGBit",
    "accent": "#A78BFA",
    "command": "C:\\Path\\To\\rgbit.exe"
  }
}
```

### Place and Look

| Method | Parameters |
| :--- | :--- |
| `isleit.move` | `spot`: `top`, `bottom`, `left`, `right`, `top_left`, `top_right`, `bottom_left` or `bottom_right` |
| `isleit.setTheme` | `theme`: `solid`, `wallpaper`, `outline`, `paper`, `retro` or `glass` |
| `isleit.setVolumeStyle` | `style`: `tube`, `wave`, `bars`, `pulse` or `ripple` |
| `isleit.watch` | `url`: a web link or the path of a video file, turning the island into a screen |

---

## 4. Drop-In Plugin Manifest (`isleit-plugin.json`)

Drop a JSON file into `%LOCALAPPDATA%\isleit\plugins\<name>.json` (or ship `isleit-plugin.json` inside your app install folder or Rustyfiles add-on folder):

```json
{
  "id": "clackit",
  "name": "CLACKit",
  "command": "clackit.exe",
  "accent": "#F2D08F",
  "enabled": true
}
```

A relative `command` in a shipped `isleit-plugin.json` is resolved against the folder holding the manifest.

---

## 5. Built-In Integrations

- **BatTray**: Reads `%APPDATA%\BatTray\status.json` when fresh (modified within 600s), otherwise invokes `battray.exe --probe --json` hidden and joins sparkline samples from `%APPDATA%\BatTray\history.ini`.
- **Windows Notifications**: Captures live OS toast notifications through WinRT `UserNotificationListener` when Windows allows it, otherwise via read-only `wpndatabase.db` + `-wal` scanning.
- **Rustyfiles**: Auto-syncs active `theme.toml`, UI font, HyperGlass sliders, and cross-process snip reveal (`rustyfiles.glass.v1` / `Local\rustyfiles.glass.reveal.v1`).
