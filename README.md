# Wallina

<p align="center"><img src="assets/icon.png" alt="Wallina logo" width="128"></p>

**A lightweight Rust desktop app for browsing [Wallhaven](https://wallhaven.cc), downloading wallpapers, and setting them on your desktop.**

[فارسی](README.fa.md)

![Rust](https://img.shields.io/badge/Rust-2021-orange?logo=rust)
![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20Linux-blue)
![License](https://img.shields.io/badge/license-MIT-green)

Wallina is a single native binary built with **Rust + Slint** — no Electron, no WebView, no Node. It searches the Wallhaven API, shows a fast thumbnail grid, and lets you preview, download, favorite, and apply wallpapers in one click. Windows is the primary target; Linux is supported too.

<!-- Add a screenshot here: docs/screenshot.png -->

## Features

- **Full Wallhaven search** — free text, tags, `+tag`, `-tag`, `@user`, `id:123`, `type:png`, `like:wallpaper-id`
- **Categories** — General / Anime / People
- **Purity filters** — SFW / Sketchy / NSFW (NSFW requires a Wallhaven API key)
- **Complete filtering** — sorting (newest, relevance, random, views, favorites, toplist, hot), ascending/descending order, toplist time range, random seed, minimum and exact resolution, aspect ratio, color, excluded tags, infinite scroll
- **Preview & apply** — large preview, local download, one-click set as desktop wallpaper
- **Library** — local favorites and history, saved filters and settings
- **Bilingual UI** — English and Persian (فارسی) with proper RTL layout and the Vazirmatn font
- **10 color themes** — five light (White Violet, White Blue, White Green, White Orange, White Pink) and five dark (Black Violet, Black Blue, Black Green, Black Amber, Black Rose)
- **Fast & cached** — thumbnails and previews are cached on disk, so repeat views are instant
- **Auto-rotate** — optionally change the wallpaper from your favorites every N hours
- **Theme sync** — optionally match the accent color to the chosen wallpaper
- **Batch download** — select multiple wallpapers and download them at once
- **Keyboard shortcuts** — Ctrl+K search, Ctrl+F filters, Ctrl+1..5 navigation, arrows + Enter, D/F/S actions
- **Monitor aware** — detects your primary monitor resolution and suggests a matching filter; on Windows you can set a wallpaper per monitor
- **Auto-update** — check for updates in Settings/About; a newer release downloads the installer from GitHub Releases and launches it

## Install

**Current version: 0.2.0**

Download the installer **`Wallina-0.2.0-setup.exe`** from the [latest GitHub Release](https://github.com/jnjal/wallina/releases/latest) and run it. It installs to Program Files with desktop and Start menu shortcuts and an uninstaller.

All versions are on the [Releases page](https://github.com/jnjal/wallina/releases).

## API key

NSFW content and full results need a Wallhaven API key. Get one from [wallhaven.cc/settings/account](https://wallhaven.cc/settings/account) and paste it into the app's Settings. The key is stored only in your local config file and is sent nowhere except Wallhaven itself.

## How wallpaper setting works

- **Windows:** `SystemParametersInfoW`
- **Linux:** tries `gsettings` (GNOME), `swww`, `feh`, `swaybg`, then `plasma-apply-wallpaperimage` (KDE)

Downloads default to `Pictures/Wallina` (configurable in Settings). Favorites, history, filters, language, theme, and your API key live in your user config directory.

## Creator

**Alireza (jnjal)** — [GitHub](https://github.com/jnjal) · [jnjal.job@gmail.com](mailto:jnjal.job@gmail.com) · [Telegram @cl_lot](https://t.me/cl_lot)

## For developers

```bash
git clone https://github.com/jnjal/wallina.git
cd wallina
cargo test
cargo build --release
```

The Windows installer is an NSIS script at `installer/wallina.nsi`:

```bat
makensis /DVERSION=0.2.0 installer\wallina.nsi
```

It produces `Wallina-0.2.0-setup.exe` in the repository root.

## License

MIT
