# Wallina

<p align="center"><img src="assets/icon.png" alt="Wallina logo" width="128"></p>

**A fast, lightweight desktop app for discovering wallpapers on [Wallhaven](https://wallhaven.cc) — browse, preview, download, and set them on your desktop without a browser.**

[فارسی](README.fa.md)

![Rust](https://img.shields.io/badge/Rust-2021-orange?logo=rust)
![Slint](https://img.shields.io/badge/UI-Slint-blueviolet)
![Platform](https://img.shields.io/badge/platform-Windows-blue)
![License](https://img.shields.io/badge/license-MIT-green)
![Version](https://img.shields.io/badge/version-0.2.6-brightgreen)

Wallina is a single native binary built with **Rust + Slint** — no Electron, no WebView, no Node, no account required. It talks directly to the Wallhaven API, caches images locally, and wraps everything in a **deep-blue glass studio workspace**: an ambient wallpaper backdrop, translucent navy panels, amber accents, a right-side inspector, and dedicated tabs for Preferences, Performance and Displays. Windows is the current target; Linux support is planned for a future release.
<!-- Add a screenshot here: docs/screenshot.png -->

## Why Wallina?

- **Native and light** — starts quickly, uses a fraction of the memory of a browser or Electron app, and ships as one executable.
- **Built for wallpaper hunting** — powerful Wallhaven search, large previews, batch selection, and instant apply.
- **Reliable downloads** — resumable, retryable, with live progress and a real download manager.
- **Yours to customize** — 10 themes (default: Black Amber), auto day/night theme, adjustable fit, fonts and card sizes, English and Persian with proper RTL.
- **Studio workspace** — glass panels over your wallpaper, top tabs, an inspector with zoom and metadata, a command palette, and RTL-mirrored layout.
- **Respects your setup** — multi-monitor support, smart rotation schedules, system tray, and an updater that asks first.

## Feature tour

### Studio workspace

- **Deep-blue glass layout** — translucent navy panels over the ambient wallpaper backdrop, amber highlights, rounded cards, and a clean right-side inspector (mirrored on the left in Persian RTL)
- **Top tabs** — Discover, Favorites, Downloads, Collections, Preferences, Performance and Displays
- **Centered status pill** — always shows the wallpaper currently on your desktop and the active fit mode; click it to jump to Displays
- **Command palette** (`Ctrl+P`) — search views, filters and quick actions from the keyboard
- **About** — open it from the command palette, the Preferences rail, or the `i` button in the top bar

### 🔎 Search and discovery

- Full Wallhaven query syntax: free text, tags, `+tag`, `-tag`, `@user`, `id:123`, `type:png`, `like:wallpaper-id`
- Categories: **General / Anime / People**
- Purity: **SFW / Sketchy / NSFW** (NSFW requires a Wallhaven API key)
- Sorting: newest, relevance, random, views, favorites, toplist, hot — with ascending/descending order
- Filters: toplist range, random seed, minimum or exact resolution, aspect ratio, color, and excluded tags
- Infinite scroll with automatic pagination
- **Grid or list view** — grid is the default; switch from the toolbar anytime, then adjust card size and the choice is saved
- Tag suggestions from your current results and favorites
- **Saved searches** — store the current filters under a name and reapply them in one click
- **Offline mode** — keeps the last results on disk and falls back to them when the network is unavailable

### 🖼️ Inspector, preview and wallpapers

- Right-side **inspector** with a zoomable preview (`−` / `+`), image details (resolution, category, purity, views, favorites, file size) and clickable tags
- **Fit modes** — Fill, Fit, Stretch, Center, Tile and Span; choose the one you want before applying
- **Similar wallpapers** and **more from this color** actions
- **Copy image link** and **open the Wallhaven page**
- One-click **Set as wallpaper** or **Download** from the inspector, a library tile, or the top **Apply** button
- Multi-monitor aware: detects your monitors, shows a monitor map in Displays, and lets you target a specific monitor on Windows
- Linux support is planned for a future release
### 📥 Download manager

- Dedicated downloads view with live progress bars and status for every item
- **Downloaded wallpapers** section with local thumbnails for files saved in your download folder (including earlier downloads) shown as cover cards, plus one-click **Set** and open-folder actions
- Up to **two concurrent downloads**, with the rest queued
- **Pause, resume, cancel, retry** and **open destination folder**
- **Automatic resume** of partial files using HTTP Range requests
- **Retries with backoff** for timeouts, rate limits (429), and temporary server errors
- Detects truncated downloads instead of saving broken files
- Browser-like request headers and Wallhaven referer to avoid hotlink/bot rejections
- Clean, validated file names and extensions (`jpg`, `png`, `webp`, etc.)
- Batch download multiple selected wallpapers at once
- Configurable download folder (defaults to `Pictures/Wallina`)

### 📚 Library and collections

- **Favorites** with one-click toggle
- **History** of wallpapers you have downloaded or applied
- **Local collections** — save the current result set as a named collection
- **Local library scanner** — point to a folder of JPG/PNG/WebP images and set them quickly
- **Wallhaven account check** — verify your API key and see the authenticated username
- Browse your **Wallhaven remote collections** right inside the app

### 📊 Performance and displays

- **Performance view** — live counters for active downloads, completed downloads, failures, favorites, history, uptime, download activity bars and session control cards
- **Displays view** — a visual monitor map to pick the target monitor, an **Apply monitor filter** action, and illustrated fit-mode cards
- **Top Apply button** — applies the selected inspector wallpaper with the current fit and monitor settings

### 🎨 Appearance

- **10 built-in themes** — five light (Violet, Blue, Green, Orange, Pink) and five deep-blue glass dark themes (Violet, Blue, Green, Amber, Rose); the default is **Black Amber** with an amber accent and dark text on the accent
- **Auto theme** — switches between your chosen light and dark theme by time of day
- **Theme sync** — optionally match the accent color to the palette of the selected wallpaper
- **Preferences rail** — Appearance, Rotation, Library, Account and Advanced categories with a settings search field
- **Adjustable font size** and **card size**
- **Studio glass interface** — rounded translucent cards, amber highlights, consistent spacing, and layout that mirrors correctly for RTL
- **Bilingual UI** — English and Persian (فارسی) with correct RTL layout and the Vazirmatn font

### ⚙️ Automation

- **Auto-rotate** wallpapers on a schedule from favorites, history, or current results
- **Rotation profiles** — save and switch between schedules/sources
- **Active hours** — only rotate between chosen hours
- **Pause on battery** — skip rotation while on battery power
- System tray menu: open, next wallpaper, check for updates, start with Windows, quit
- Optional **close to tray** behavior and **start with Windows** (launches silently in the background, tray only)

### ⌨️ Keyboard and command palette

| Shortcut | Action |
| --- | --- |
| `Ctrl+K` | Focus search |
| `Ctrl+F` | Toggle filters drawer |
| `Ctrl+P` | Open command palette |
| `?` or `F1` | Open shortcut help |
| `Ctrl+1` … `Ctrl+7` | Switch views: Discover, Favorites, Downloads, Collections, Preferences, Performance, Displays |
| `↑` `↓` `←` `→` | Move focus between wallpapers |
| `Enter` | Preview focused wallpaper |
| `D` / `F` / `S` | Download / Favorite / Set |
| `Esc` | Close overlay, dialog, or drawer |

### 🔐 Privacy, updates, and stability

- Your API key is stored locally and encrypted at rest with **Windows DPAPI** on Windows
- No telemetry, no analytics, no third-party servers — only Wallhaven and GitHub Releases for updates
- **Safe updater**: checking for updates never closes or resets the app; a new release is downloaded only after you confirm, with live progress, and launched through the standard Windows elevation prompt
- Your current page, last results, and layout are restored after restarting
- Crash logging with an “Open logs folder” button in Preferences
- Atomic config writes and a debounced background save so the UI never blocks on disk
- Bounded disk cache with a configurable size limit

## Install

**Current version: 0.2.6**

Download **`Wallina-0.2.6-setup.exe`** from the [latest GitHub Release](https://github.com/jnjal/wallina/releases/latest) and run it. It installs to Program Files with desktop and Start menu shortcuts and an uninstaller.

All versions are on the [Releases page](https://github.com/jnjal/wallina/releases).

### Requirements

- Windows 10/11 (64-bit)
- Linux support is planned for a future release
- Internet connection for search and downloads

## Getting started

1. Install and open Wallina.
2. Optionally add a Wallhaven API key in **Preferences** (needed for NSFW and some account features).
3. Search or use the category chips to discover wallpapers.
4. Click a wallpaper to inspect it in the side panel, then **Set** or **Download**.
5. Open **Preferences** to set your download folder, theme, rotation schedule, and tray behavior.

## API key

NSFW content and full results need a Wallhaven API key. Get one from [wallhaven.cc/settings/account](https://wallhaven.cc/settings/account) and paste it into **Preferences → Account**. The key is stored only in your local config directory and is sent nowhere except Wallhaven itself.

## How wallpaper setting works

- **Windows:** `SystemParametersInfoW` for all monitors; `IDesktopWallpaper` COM interface for a specific monitor
- **Linux:** support is planned for a future release
- **Fit modes:** Fill, Fit, Stretch, Center, Tile and Span are applied to the desktop before the wallpaper is set
Downloads default to `Pictures/Wallina` (configurable). Favorites, history, downloaded-wallpaper metadata, filters, saved searches, collections, rotation profiles, wallpaper fit, the active wallpaper label, Preferences category, layout preferences, and the encrypted API key live in your user config directory. Thumbnails and previews live in the cache directory.

## Troubleshooting

- **A wallpaper fails to download** — open the Downloads view and press **Retry**; partial files resume automatically. Temporary network errors and rate limits are retried with backoff.
- **NSFW results are empty** — add a valid Wallhaven API key in Preferences.
- **App closed to tray instead of quitting** — use the tray menu **Quit**, or disable *Close to tray* in Preferences.
- **Something looks wrong** — open the logs folder from Preferences and check the latest log lines.
## For developers

```bash
git clone https://github.com/jnjal/wallina.git
cd wallina
cargo test
cargo build --release
```

The Windows installer is an NSIS script at `installer/wallina.nsi`:

```bat
makensis /DVERSION=0.2.6 installer\wallina.nsi
```

It produces `Wallina-0.2.6-setup.exe` in the repository root.

Releases are built and tested on GitHub Actions (`.github/workflows/build-windows.yml`). Manually dispatch the workflow with a `version` input; it updates the Cargo version, runs `cargo test --release` and `cargo build --release`, builds the NSIS installer, and publishes a GitHub Release with a `v<version>` tag.

### Project layout

- `src/` — Rust backend: Wallhaven API, filters, storage, updater, Windows/Linux wallpaper helpers, i18n
- `ui/app.slint` — declarative Slint studio UI: glass panels, tabs, inspector, Preferences, Performance, Displays, command palette, and themes
- `assets/` — icon and Vazirmatn font (base64 sources materialized at build time)
- `installer/` — NSIS installer script
- `.github/workflows/` — Windows build, test, and release pipeline

## License

MIT
