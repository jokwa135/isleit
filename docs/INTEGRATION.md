# Integrating Apps & Plugins with ISLEit

ISLEit exposes three zero-friction ways for any desktop app, script, or Rustyfiles add-on (such as **CLACKit**, **BatTray**, or **HyperDownload**) to show live cards, progress, and alerts on the island.

---

## 1. One-Line CLI (Any App or Script)

No auth boilerplate needed — `isleit.exe` reads `%LOCALAPPDATA%\ISLEit\rpc.json` automatically:

```powershell
# Live Dynamic Island toast banner
isleit.exe --toast "CLACKit" "Thocky Profile"

# Push a live dashboard card (stays on the Live tab + compact pill)
isleit.exe --push clackit "CLACKit" "84 WPM" "Thocky" "#F2D08F"

# Remove a live card
isleit.exe --clear clackit

# Switch shape or opacity dynamically
isleit.exe --shape notch
isleit.exe --opacity 0.88
```

---

## 2. Local JSON-RPC 2.0 API (High-Frequency Live Apps)

Read `%LOCALAPPDATA%\ISLEit\rpc.json` (`{"port": ..., "token": "...", "pid": ...}`) and `POST` to `http://127.0.0.1:<port>/`:

### Push Live Dashboard Card (`isleit.pushWidget`)
```json
{
  "jsonrpc": "2.0",
  "id": 1,
  "method": "isleit.pushWidget",
  "params": {
    "token": "<token>",
    "id": "clackit",
    "title": "CLACKit",
    "value": "84 WPM",
    "sub": "Thocky",
    "progress": 0.84,
    "accent": "#F2D08F",
    "pulse": true,
    "command": "C:\\Path\\To\\CLACKit.exe"
  }
}
```

### Trigger Live Toast (`isleit.toast`)
```json
{
  "jsonrpc": "2.0",
  "id": 2,
  "method": "isleit.toast",
  "params": {
    "token": "<token>",
    "title": "Download Complete",
    "value": "archive.zip",
    "accent": "#4ADE80",
    "duration_ms": 2600
  }
}
```

### Place and Look

| Method | Parameters |
| :--- | :--- |
| `isleit.move` | `spot`: `top`, `bottom`, `left`, `right`, `top_left`, `top_right`, `bottom_left` or `bottom_right` |
| `isleit.setTheme` | `theme`: `solid`, `wallpaper`, `outline`, `paper`, `retro` or `glass` |
| `isleit.setVolumeStyle` | `style`: `tube`, `wave`, `bars`, `pulse` or `ripple` |
| `isleit.watch` | `url`: a web link or the path of a video file, which turns the island into a screen |

### Register Plugin (`isleit.registerPlugin`)
```json
{
  "jsonrpc": "2.0",
  "id": 3,
  "method": "isleit.registerPlugin",
  "params": {
    "token": "<token>",
    "id": "clackit",
    "name": "CLACKit",
    "accent": "#F2D08F",
    "command": "C:\\Path\\To\\CLACKit.exe"
  }
}
```

---

## 3. Drop-In Plugin Manifest (`isleit-plugin.json`)

Drop a JSON file into `%LOCALAPPDATA%\ISLEit\plugins\<name>.json` (or ship `isleit-plugin.json` inside your Rustyfiles add-on folder under `%LOCALAPPDATA%\rustyfiles-addons\<id>\<version>\`):

```json
{
  "id": "clackit",
  "name": "CLACKit",
  "command": "CLACKit.exe",
  "accent": "#F2D08F",
  "enabled": true
}
```

A relative `command` in a shipped `isleit-plugin.json` is resolved against the folder holding the manifest.

---

## 4. Built-In Integrations

- **BatTray (Rustyfiles Battery Add-on)**: Reads `%APPDATA%\BatTray\status.json` when fresh (modified within 600s), otherwise invokes `battray.exe --probe --json` hidden and joins sparkline samples from `%APPDATA%\BatTray\history.ini`.
- **Windows Notifications**: Automatically captures live OS toast notifications through WinRT `UserNotificationListener` when Windows allows it, otherwise via read-only `wpndatabase.db` + `-wal` scanning.
- **Rustyfiles**: Auto-syncs active `theme.toml`, UI font, HyperGlass sliders, and cross-process snip reveal (`rustyfiles.glass.v1` / `Local\rustyfiles.glass.reveal.v1`).
