<p align="center">
  <img src="assets/isleit-256.png" alt="ISLEit Icon" width="112" />
</p>

<h1 align="center">ISLEit</h1>

<p align="center">
  <strong>The live command island for Windows. Native Rust, single-swapchain Direct3D 11, and zero Electron bloat.</strong>
</p>

<p align="center">
  <a href="https://www.jsxcreatives.com"><img src="assets/jsx-creatives-logo.png" alt="JSX Creatives" height="36" /></a>
</p>

<p align="center">
  <a href="https://github.com/jokwa135/isleit/releases/latest"><img src="https://img.shields.io/github/v/release/jokwa135/isleit?style=flat-square&color=111111" alt="Latest Release" /></a>
  <img src="https://img.shields.io/badge/Platform-Windows%2010%2F11%20x64-0078D6?style=flat-square&logo=windows" alt="Windows 10/11 x64" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue?style=flat-square" alt="MIT License" /></a>
  <a href="https://buymeacoffee.com/jokwa135"><img src="https://img.shields.io/badge/Buy_Me_a_Coffee-FFDD00?style=flat-square&logo=buymeacoffee&logoColor=black" alt="Buy Me a Coffee" /></a>
</p>

<p align="center">
  <img src="docs/screenshots/dashboard.png" alt="ISLEit Live Dashboard" width="466" />
</p>

**ISLEit** turns any edge or corner of your monitor into a tactile, GPU-accelerated live dashboard for Windows. Glance at media, per-app volume, Focus timers, peripheral batteries, notifications, dropped files, AI agents, and live video in one lightweight native binary — with zero background bloat and built-in live integration across the entire **`-it` suite**.

<p align="center">
  <a href="https://github.com/jokwa135/isleit/releases/latest"><strong>Download ISLEit for Windows (x64)</strong></a> &middot;
  <a href="docs/INTEGRATION.md"><strong>Integration API</strong></a>
</p>

## More Views

<p align="center">
  <img src="docs/screenshots/compact.png" alt="ISLEit Compact Pill" width="312" /><br />
  <sub>Compact Pill</sub>
</p>

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/screenshots/dashboard-light.png" alt="ISLEit Live Dashboard (Light)" /><br />
      <sub>Live Dashboard (Light Mode)</sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/screenshots/battery.png" alt="ISLEit Battery Tab with BatTray sparkline" /><br />
      <sub>Battery &amp; Peripherals (BatTray)</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="docs/screenshots/focus.png" alt="ISLEit Focus Pomodoro and Zen Noise" /><br />
      <sub>Focus Timer &amp; WASAPI Zen Noise</sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/screenshots/settings.png" alt="ISLEit Style Settings" /><br />
      <sub>Style Settings</sub>
    </td>
  </tr>
</table>

<p align="center">
  <img src="docs/screenshots/screen.png" alt="ISLEit playing a video" width="466" /><br />
  <sub>The island as a screen</sub>
</p>

<p align="center">
  <img src="docs/screenshots/about.png" alt="ISLEit About Page" width="460" /><br />
  <sub>About</sub>
</p>

## Highlights

- **Unified Native GPU Engine (`hi-glass`)**: Single Direct3D 11 + DirectWrite + DirectComposition swapchain (~7.5 MiB release binary, zero Direct2D, zero glass-vs-UI frame lag, VSync-locked spring motion, bundled **GoldmanUI** typography, refractive Liquid Glass controls).
- **4 Island Shapes**: **Pill** (floating), **Notch** (bonded flush to top edge), **Slim** (thin top bar), and **Dock** (compact capsule), with **Dock** or **Dots** navigation.
- **Put It Anywhere**: Drag the island to eight spots on any screen: top, bottom, left, right or a corner, where it bends into an L. A nearby spot pulls at it while you hold it and snaps it in on release.
- **Any Size**: Drag an end to make it shorter or longer; details drop out one by one, down to a dot with the avatar. Drag a corner of the open panel to scale it.
- **Your Agent's Avatar & Tandem**: Live portrait that blinks, glances, moves its mouth while talking, and shows when an agent thinks, searches or works. Type to Tandem, stop runs, or approve agent actions right from the island.
- **A Real Screen**: Drop a link or a video on the island and choose *Watch here*, or right-click and pick *Show on island* for a copied link, video file, or any open window. It stays edge to edge in the video's own aspect ratio while you carry or resize it.
- **Six Looks, Five Volume Bars**: Solid, Wallpaper, Outline, Paper, Retro and Glass, paired with a live sound-reactive volume bar in Tube, Wave, Bars, Pulse or Ripple.
- **Drop and Swipe**: Drop files, links or text on the island, drag files back out of the Shelf, swipe rows away, and swipe between sections.
- **Click Behind It**: Press `Ctrl` over the island to turn it see-through and click straight through to whatever sits underneath.
- **Full Visual Customization**: Opacity, Frost, Tint, Refraction, and Saturation sliders, per-mode Background, Big Text, Small Text, Rim Glow, and Text Glow colors (native OS color pickers), plus live Rustyfiles theme & font sync.
- **Live Small-Screen Dashboard**: `Live`, `Media` (SMTC + live spectrum), `Battery` (BatTray peripherals + discharge sparklines), `Focus` (Pomodoro ring + WASAPI Zen noise + dim overlay), `Mixer` (Master + per-app WASAPI), `Shelf` (drag-and-drop + Quick Zip), `Clips`, `Notes`, `Inbox` (standalone OS notification capture with click-to-open), `Add-ons`, `Clock` (12h/24h + customizable World Clocks), and `Tandem`.
- **Full `-it` Ecosystem Integration**: Auto-discovers and displays live cards, progress, and toasts from **CLACKit**, **STACKit**, **RGBit**, **RIPit**, **WIPEit**, **INFRAREDit**, **INTERPOLATEit**, and third-party plugins over one-line CLI flags (`--toast`, `--push`, `--clear`), drop-in manifests, and a local JSON-RPC 2.0 server with automatic stale-card cleanup. See [docs/INTEGRATION.md](docs/INTEGRATION.md).
- **Screenshot-Safe**: Participates in Rustyfiles' cross-process reveal handshake (`Local\rustyfiles.glass.reveal.v1`) and detects Windows Snipping Tool / `Win+Shift+S` / PrintScreen / ShareX.

## Download & Install

Grab the latest release from [GitHub Releases](https://github.com/jokwa135/isleit/releases):

- **Installer (Recommended)**: Run `ISLEit-Setup-0.3.2-x64.exe` for a per-user Windows install with optional autostart and Start Menu shortcut.
- **Portable**: Download `isleit-0.3.2-win-x64.zip`, extract, and run `isleit.exe` (or run `install.ps1` to install into `%LOCALAPPDATA%\Programs\ISLEit` and sync the Rustyfiles add-on slot if present).

## Building & Testing

```powershell
cargo test --workspace
cargo build --release -p isleit
```

## License

MIT — see [LICENSE](LICENSE) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Support

ISLEit is free and open-source, built by [JSX Creatives](https://www.jsxcreatives.com). Star the repo on [GitHub](https://github.com/jokwa135/isleit) or support development on [Buy Me a Coffee](https://buymeacoffee.com/jokwa135).
