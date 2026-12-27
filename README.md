# QuickShot Studio
<img width="1130" height="740" alt="image" src="https://github.com/user-attachments/assets/29bffec7-1690-486e-9708-cc201f968970" />


**A lightweight screenshot and annotation studio for Linux, written in pure Rust with GTK 4 and libadwaita.**

QuickShot Studio aims for the comfort and completeness of KDE Spectacle, in a small native application with a modern libadwaita interface. No Electron, no web views, no ads, no tracking.

[License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)
[Rust](https://img.shields.io/badge/Rust-2021-orange.svg)
[GTK](https://img.shields.io/badge/GTK-4.16-green.svg)
[libadwaita](https://img.shields.io/badge/libadwaita-1.6-purple.svg)

---

## Features

- **Fast native capture** built on GTK 4.16 and libadwaita 1.6
- **Annotation studio** for marking up screenshots before saving or sharing
- **Modern interface** following the GNOME Human Interface Guidelines, at home on any Wayland or X11 desktop
- **Lightweight by design**: a single small Rust binary, instant startup
- **Persistent settings** stored as clean JSON in your user config directory
- **No ads, no tracking, no account, no paywall**

## Why QuickShot Studio?

Most screenshot tools are either heavy, dated, or tied to one desktop environment. QuickShot Studio is a product, not an experiment: a focused tool that opens instantly, captures cleanly, lets you annotate, and gets out of your way.

## Requirements

- Linux with GTK 4.16 or newer
- libadwaita 1.6 or newer
- gdk-pixbuf and PangoCairo
- Rust toolchain (edition 2021) to build from source

### Install build dependencies

**OpenMandriva / Fedora:**

```bash
sudo dnf install gtk4-devel libadwaita-devel gdk-pixbuf2-devel pango-devel cairo-devel
```

**Debian / Ubuntu:**

```bash
sudo apt install libgtk-4-dev libadwaita-1-dev libgdk-pixbuf-2.0-dev libpango1.0-dev libcairo2-dev
```

**Arch Linux:**

```bash
sudo pacman -S gtk4 libadwaita gdk-pixbuf2 pango cairo
```

## Build from Source

```bash
git clone <repository-url>
cd quickshot
cargo build --release
./target/release/quickshot
```

The release profile is tuned for a small, fast binary: `opt-level = 3`, thin LTO, a single codegen unit, and stripped symbols.

## Install

```bash
cargo install --path .
```

Or copy the built binary anywhere on your `PATH`:

```bash
install -Dm755 target/release/quickshot ~/.local/bin/quickshot
```

## Configuration

Settings are stored as JSON under your user configuration directory:

```
~/.config/quickshot/
```

Delete that folder to return to factory defaults.

## Tech Stack

| Component | Technology |
| --- | --- |
| Language | Rust (edition 2021) |
| UI toolkit | GTK 4.16 (`gtk4` 0.11) |
| Design system | libadwaita 1.6 (`libadwaita` 0.9) |
| Image handling | gdk-pixbuf 0.22 |
| Text rendering | PangoCairo 0.22 |
| Serialization | Serde + serde_json |
| Error handling | anyhow |

## Roadmap

- [ ] Spectacle-parity capture modes and shortcuts
- [ ] More annotation tools
- [ ] Packaging for OpenMandriva (RPM) and Flatpak

## Contributing

Bug reports and feature ideas are welcome. Please include your distribution, desktop environment, Wayland or X11 session, and the exact steps to reproduce the problem.

## License

MIT License. See [LICENSE](LICENSE) for details.

## Author

**Shay Kadosh**

Built on OpenMandriva ROME. Native Linux software, engineered to be small, fast, and clean.
