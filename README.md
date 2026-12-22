# HyperIsle

[![Buy Me a Coffee](https://img.shields.io/badge/Buy_Me_a_Coffee-FFDD00?style=flat-square&logo=buymeacoffee&logoColor=black)](https://buymeacoffee.com/jokwa135)

**HyperIsle** is a clean-room Rust + GPUI + HyperGlass Dynamic Island companion for Windows and an official-style add-on for **Rustyfiles**.

## Highlights

- **HyperGlass Optical Engine (`hi-glass`)**: Real-time Direct3D 11 + DirectComposition + DXGI Desktop Duplication liquid glass (`hyperglass.hlsl`) with IOR 1.5 rim refraction, 13-tap Jimenez mip-pyramid frost, chromatic dispersion, specular rim highlights, adaptive backdrop luminance, soft outer shadows, and seamless **Notch <-> Floating Island** corner morphing.
- **Liquid Gestures & Smart Tucking**:
  - Drag the notch down to detach into a Floating Island; push it back up to dock as a Notch.
  - Pull up into the top screen edge to tuck into a minimal bump; hover or pull down to reveal.
  - Fullscreen game & video auto-tuck without stealing keyboard focus (`WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` + `MA_NOACTIVATE`).
- **Complete Widget Deck**:
  - **Now Playing**: Windows SMTC media controls, track/artist/album, scrub bar, play/pause/skip.
  - **Notification Inbox**: Windows `UserNotificationListener` grouped notifications with relative timestamps and dismiss/clear.
  - **Focus & Zen**: Pomodoro session tracker, persistent Focus Journal, real-time pure-Rust WASAPI ambient noise synthesizer (**White**, **Pink**, **Brown** noise), and click-through Zen screen dim overlay.
  - **Clipboard History**: Local deduplicated clipboard history (text & files) with pin, search, delete, and one-click copy.
  - **Quick Notes**: Auto-saving scratchpad notes with pin, delete, and edited timestamps.
  - **Volume Mixer & Mic**: Master volume HUD pill, per-app WASAPI mixer, output device listing, and mic mute.
  - **File Shelf**: Stash files from Rustyfiles ("Send to HyperIsle Shelf"), open, or **Quick Zip** straight to Downloads.
  - **Coding Agents**: Named-pipe hooks (`\\.\pipe\HyperIsle.AgentEvents.v1`, `\\.\pipe\HyperIsle.AgentAsks.v1`) and JSON-RPC for Claude Code, Codex, Cursor, Copilot, and Antigravity, with live status and interactive prompt replies.
  - **Clock & System Pulse**: Local clock, configurable World Clocks, and live CPU/RAM/Battery pulse.
- **Seamless Rustyfiles Add-on**:
  - Auto-syncs HyperGlass frost, tint, refraction, saturation, and light/dark theme from Rustyfiles' `settings.json`.
  - Local authenticated JSON-RPC 2.0 server (`rpc.json`) for live Rustyfiles copy/move/download progress pills, File Shelf handoff, and quick toggle.

## Workspace Layout

- `crates/hi-core` — Settings, spring physics, Focus/Zen engine, local stores, agent hub, JSON-RPC 2.0 server.
- `crates/hi-glass` — Direct3D 11 / DirectComposition HyperGlass shader engine and frameless island windowing.
- `crates/hi-win` — Windows SMTC, Core Audio WASAPI + Zen synth, notifications, clipboard, privacy dots, system pulse, and agent named pipes.
- `crates/hyperisle` — GPUI desktop binary (`hyperisle.exe`).

## Building & Testing

```powershell
cargo test --workspace
cargo build --release -p hyperisle
```

## License

MIT

## Support

HyperIsle is free and open-source. If it helped you out, you can support development on [Buy Me a Coffee](https://buymeacoffee.com/jokwa135).
