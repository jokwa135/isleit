<p align="center">
  <img src="assets/isleit-256.png" alt="ISLEit Icon" width="112" />
</p>

<h1 align="center">ISLEit</h1>

<p align="center">
  <strong>Lightweight, single-swapchain native Rust Dynamic Live Dashboard &amp; HyperGlass island for Windows</strong>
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

**ISLEit** is a lightweight, single-swapchain native Rust Dynamic Live Dashboard and HyperGlass island companion for Windows (and Rustyfiles add-on), with cross-platform `hi-core` and CI packaging for Windows, macOS, and Linux.

## More Views

<p align="center">
  <img src="docs/screenshots/compact.png" alt="ISLEit Compact Pill" /><br />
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
      <img src="docs/screenshots/settings.png" alt="ISLEit HyperGlass Style Settings" /><br />
      <sub>HyperGlass Style Settings</sub>
    </td>
  </tr>
</table>

<p align="center">
  <img src="docs/screenshots/about.png" alt="ISLEit About Page" width="460" /><br />
  <sub>About</sub>
</p>

## Highlights

- **Unified Native GPU Engine (`hi-glass`)**: Single Direct3D 11 + DirectWrite + DirectComposition swapchain (`3.50 MiB` release binary, zero Direct2D, zero glass-vs-UI frame lag, VSync-locked spring motion, refractive Liquid Glass controls).
- **4 Island Shapes**: **Pill** (floating), **Notch** (bonded flush to top edge), **Slim** (thin top bar), and **Dock** (compact capsule), with **Dock** or **Dots** navigation.
- **Full Visual Customization**: Opacity, Frost, Tint, Refraction, and Saturation sliders, per-mode Background, Big Text, Small Text, Rim Glow, and Text Glow colors (native OS color pickers), plus live Rustyfiles theme & font sync.
- **Live Small-Screen Dashboard**: `Live`, `Media` (SMTC + live spectrum), `Battery` (BatTray peripherals + discharge sparklines), `Focus` (Pomodoro ring + WASAPI Zen noise + dim overlay), `Mixer` (Master + per-app WASAPI), `Shelf` (drag-and-drop + Quick Zip), `Clips`, `Notes`, `Inbox` (standalone OS notification capture), `Add-ons`, and `Clock` (12h/24h + customizable World Clocks).
- **Effortless App & Plugin Integration**: Built-in **BatTray** peripheral battery bridge, auto-discovery of Rustyfiles add-ons (`CLACKit`, `HyperDownload`, `HyperSnip`, `HyperTask`), one-line CLI push flags (`--toast`, `--push`, `--clear`), and local JSON-RPC 2.0 API. See [docs/INTEGRATION.md](docs/INTEGRATION.md).
- **Screenshot-Safe**: Participates in Rustyfiles' cross-process reveal handshake (`Local\rustyfiles.glass.reveal.v1`) and detects Windows Snipping Tool / `Win+Shift+S` / PrintScreen / ShareX.

## Download & Install

Grab the latest release from [GitHub Releases](https://github.com/jokwa135/isleit/releases):

- **Windows (x64)**: Run `ISLEit-Setup-0.2.4-x64.exe` or download `isleit-0.2.4-win-x64.zip` (extract and run `isleit.exe`, or run `install.ps1` to install into `%LOCALAPPDATA%\Programs\ISLEit`, create a Start Menu shortcut, and sync the Rustyfiles add-on slot if present).

## Building & Testing

```powershell
cargo test --workspace
cargo build --release -p isleit
```

## License

MIT

## Support

ISLEit is free and open-source, built by [JSX Creatives](https://www.jsxcreatives.com). If it helped you out, you can support development on [Buy Me a Coffee](https://buymeacoffee.com/jokwa135).
