# ISLEit

[![Buy Me a Coffee](https://img.shields.io/badge/Buy_Me_a_Coffee-FFDD00?style=flat-square&logo=buymeacoffee&logoColor=black)](https://buymeacoffee.com/jokwa135)

**ISLEit** is a lightweight, single-swapchain native Rust Dynamic Live Dashboard and HyperGlass island companion for Windows (and Rustyfiles add-on), with cross-platform `hi-core` and CI packaging for Windows, macOS, and Linux.

## Highlights

- **Unified Native GPU Engine (`hi-glass`)**: Single Direct3D 11 + DirectWrite + DirectComposition swapchain (`3.45 MB` release binary, zero Direct2D, zero glass-vs-UI frame lag, VSync-locked spring motion, refractive Liquid Glass controls).
- **4 Island Shapes**: **Pill** (floating), **Notch** (bonded flush to top edge), **Slim** (thin top bar), and **Dock** (compact capsule), with **Dock** or **Dots** navigation.
- **Full Visual Customization**: Opacity, Frost, Tint, Refraction, and Saturation sliders, per-mode Background, Big Text, Small Text, Rim Glow, and Text Glow colors (native OS color pickers), plus live Rustyfiles theme & font sync.
- **Live Small-Screen Dashboard**: `Live`, `Media` (SMTC + live spectrum), `Battery` (BatTray peripherals + discharge sparklines), `Focus` (Pomodoro ring + WASAPI Zen noise + dim overlay), `Mixer` (Master + per-app WASAPI), `Shelf` (drag-and-drop + Quick Zip), `Clips`, `Notes`, `Inbox` (standalone OS notification capture), `Add-ons`, and `Clock` (12h/24h + customizable World Clocks).
- **Effortless App & Plugin Integration**: Built-in **BatTray** peripheral battery bridge, auto-discovery of Rustyfiles add-ons (`CLACKit`, `HyperDownload`, `HyperSnip`, `HyperTask`), one-line CLI push flags (`--toast`, `--push`, `--clear`), and local JSON-RPC 2.0 API. See [docs/INTEGRATION.md](docs/INTEGRATION.md).
- **Screenshot-Safe**: Participates in Rustyfiles' cross-process reveal handshake (`Local\rustyfiles.glass.reveal.v1`) and detects Windows Snipping Tool / `Win+Shift+S` / PrintScreen / ShareX.

## Download & Install

Grab the latest release from [GitHub Releases](https://github.com/jokwa135/isleit/releases):

- **Windows (x64)**: Run `ISLEit-Setup-0.2.2-x64.exe` or download `isleit-0.2.2-win-x64.zip` (extract and run `isleit.exe`, or run `install.ps1` to install into `%LOCALAPPDATA%\Programs\ISLEit`, create a Start Menu shortcut, and sync the Rustyfiles add-on slot if present).

## Building & Testing

```powershell
cargo test --workspace
cargo build --release -p isleit
```

## License

MIT

## Support

ISLEit is free and open-source. If it helped you out, you can support development on [Buy Me a Coffee](https://buymeacoffee.com/jokwa135).
