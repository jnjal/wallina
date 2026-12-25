# Wallina

<p align="center"><img src="assets/icon.png" alt="Wallina logo" width="128"></p>

**A lightweight Rust desktop app for browsing [Wallhaven](https://wallhaven.cc), downloading wallpapers, and setting them on your desktop.**

[فارسی](README.fa.md)

![Rust](https://img.shields.io/badge/Rust-2021-orange?logo=rust)
![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20Linux-blue)
![License](https://img.shields.io/badge/license-MIT-green)

Wallina is a single native binary built with **Rust + Slint** — no Electron, no WebView, no Node. It searches the Wallhaven API, shows wallpapers as a compact list or a fast thumbnail grid, and lets you preview, download, favorite, and apply wallpapers in one click. Windows is the primary target; Linux is supported too.

<!-- Add a screenshot here: docs/screenshot.png -->

## Features

- **Full Wallhaven search** — free text, tags, `+tag`, `-tag`, `@user`, `id:123`, `type:png`, `like:wallpaper-id`
- **Categories & purity** — General / Anime / People and SFW / Sketchy / NSFW (NSFW requires a Wallhaven API key)
- **Complete filtering** — sorting (newest, relevance, random, views, favorites, toplist, hot), ascending/descending order, toplist time range, random seed, minimum and exact resolution, aspect ratio, color, excluded tags, infinite scroll
- **List & grid layouts** — choose list or grid mode (list is the default), adjustable card size and UI font size; the choice is remembered
- **Preview & apply** — large preview with zoom, clickable tags, similar wallpapers, more-from-color, copy link, open source page, download, and one-click desktop wallpaper
- **Download manager** — real-time progress, up to two concurrent downloads, pause/resume/cancel, retry failed items, open destination folder; partial files resume automatically after interruptions and retries handle rate limits/transient errors
- **Library** — favorites, history, saved searches, local collections, and a local image library scanner
- **Wallhaven account** — verify your API key and browse your Wallhaven collections
- **Bilingual UI** — English and Persian (فارسی) with proper RTL layout and the Vazirmatn font
- **10 color themes + auto theme** — five light and five dark themes, plus automatic day/night switching and optional accent sync with the chosen wallpaper
- **Fast & cached** — thumbnails and previews are cached on disk with a configurable cache size limit; an offline mode falls back to the last results
- **Smart rotation** — rotate wallpapers from favorites, history, or current results; saved rotation profiles, active-hour ranges, and optional pause on battery
- **System tray** — hide to tray on close, tray menu for open/rotate/check updates/quit, and optional start with Windows
- **Keyboard & command palette** — Ctrl+K search, Ctrl+F filters, Ctrl+P command palette, `?`/F1 help, Ctrl+1..5 navigation, arrows + Enter, D/F/S actions, Esc to close overlays
- **Monitor aware** — detects your primary monitor resolution and suggests a matching filter; on Windows you can set a wallpaper per monitor
- **Safe updates** — checking for updates never closes or resets the app; a newer release is downloaded only after you confirm, with a live progress bar, and then launched through the Windows elevation prompt. The current page and results are restored after restarting
- **Privacy** — your Wallhaven API key is encrypted at rest with Windows DPAPI (plain storage elsewhere for portability)

## Install

**Current version: 0.2.2**

Download the installer **`Wallina-0.2.2-setup.exe`** from the [latest GitHub Release](https://github.com/jnjal/wallina/releases/latest) and run it. It installs to Program Files with desktop and Start menu shortcuts and an uninstaller.

All versions are on the [Releases page](https://github.com/jnjal/wallina/releases).

## API key

NSFW content and full results need a Wallhaven API key. Get one from [wallhaven.cc/settings/account](https://wallhaven.cc/settings/account) and paste it into the app's Settings. The key is stored locally in your config directory (DPAPI-protected on Windows) and is sent nowhere except Wallhaven itself.

## How wallpaper setting works

- **Windows:** `SystemParametersInfoW` for all monitors; `IDesktopWallpaper` COM interface for a specific monitor
- **Linux:** tries `gsettings` (GNOME), `swww`, `feh`, `swaybg`, then `plasma-apply-wallpaperimage` (KDE)

Downloads default to `Pictures/Wallina` (configurable in Settings). Favorites, history, filters, saved searches, collections, rotation profiles, language, theme, layout, and the API key live in your user config directory. Logs can be opened from Settings.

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
makensis /DVERSION=0.2.2 installer\wallina.nsi
```

It produces `Wallina-0.2.2-setup.exe` in the repository root.

Releases are built and tested on GitHub Actions (`.github/workflows/build-windows.yml`). Manually dispatch the workflow with a `version` input; it updates the Cargo version, runs `cargo test --release` and `cargo build --release`, builds the NSIS installer, and publishes a GitHub Release with a `v<version>` tag.

## License

MIT
