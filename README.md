# Wallina

<p align="center"><img src="assets/icon.png" alt="Wallina logo" width="128"></p>

**A fast, lightweight desktop app for discovering wallpapers on [Wallhaven](https://wallhaven.cc) — browse, preview, download, and set them on your desktop without a browser.**

[فارسی](README.fa.md)

![Rust](https://img.shields.io/badge/Rust-2024-orange?logo=rust)
![Dioxus](https://img.shields.io/badge/UI-Dioxus%200.7%20%2B%20Rust%2FUI-blueviolet)
![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20Linux%20(source)-blue)
![License](https://img.shields.io/badge/license-MIT-green)
![Version](https://img.shields.io/badge/version-0.3.2-brightgreen)

Wallina is a native desktop app built with **Rust + Dioxus 0.7**, using **Rust/UI** components from [rust-ui.com](https://rust-ui.com/) (vendored under `src/components/`, MIT — see `src/components/NOTICE.md`). The UI layer uses Tailwind CSS v4 and the default Rust/UI light/dark palette (dark by default). It talks directly to the Wallhaven API, caches thumbnails and previews on disk, and keeps favorites, history, downloads, saved searches, collections and settings in a local JSON store.

No Electron, no Node runtime, no account required.

## Why Wallina?

- **Native and light** — a compiled Rust desktop binary, not a bundled browser.
- **Built with Rust/UI** — buttons, inputs, selects, switches, cards, badges, dialogs, progress and labels come from the vendored Rust/UI component library.
- **Built for wallpaper hunting** — Wallhaven search with filters, infinite scroll, an inspector dialog, multi-select, and one-click wallpaper setting.
- **Reliable downloads** — streamed downloads with progress, resume via HTTP Range and automatic retries with backoff.
- **Yours to customize** — light/dark theme, fit modes, card size, font size, grid/list layout, bilingual English/Persian UI with RTL mirroring and an embedded Vazirmatn font.
- **Respects your setup** — multi-monitor targeting, scheduled rotation with active hours and battery pause, system tray, silent autostart, and an updater that asks before downloading.

## Feature tour

### Workspace

- **Sidebar navigation** — Browse, Favorites, History, Downloaded, Collections, Local library, Settings and About.
- **RTL-aware layout** — the whole shell is mirrored when Persian is selected.
- **Inspector dialog** — opens when you click a wallpaper tile.
- **Infinite scroll** — the next page loads automatically near the bottom, with a floating **back-to-top** button.
- **Toast and progress overlay** — shows download/update progress and short status messages.
- **About** — version, website/GitHub/releases/issues links and the ask-first updater.

### Search and discovery

- Wallhaven query text, plus **excluded tags** (sent as `-tag` terms) and the full Wallhaven query syntax supported by the API (`tag`, `+tag`, `-tag`, `@user`, `id:123`, `type:png`, `like:wallpaper-id`, etc.).
- **Categories:** General / Anime / People.
- **Purity:** SFW / Sketchy / NSFW (NSFW requires a Wallhaven API key).
- **Sorting:** Newest, Relevance, Random, Most views, Most favorites, Toplist, Hot; with **Descending / Ascending** order.
- **Toplist range** when sorting by Toplist.
- **Minimum resolution**, **aspect ratio** and **color** filters.
- **Infinite scroll** with automatic pagination while browsing search results.
- **Grid or list view** — toggle from the toolbar or Settings; **card size** and **font size** are adjustable and saved.
- **Multi-select mode** — select several wallpapers and download them together in one batch.
- **Saved searches** — saves the current filters under the search query (when the query is non-empty) and re-applies them with one click.
- **Offline mode** — when enabled, startup restores the last saved result set instead of querying the network.

### Inspector and wallpapers

- Lazy full-size **preview**: the cached/full image is fetched in the background after the dialog opens, starting with the thumbnail.
- Image details as badges: resolution, ratio, file size, views, favorites, category/purity and creation date.
- Color swatches and tag badges.
- Actions: **Set wallpaper**, **Download**, **Favorite / Unfavorite**, **Add to collection** (creates a local collection named “My collection” on first use), **Copy link**, **Open on Wallhaven**, **Close**.
- **Fit modes** in Settings: Fill, Fit, Stretch, Center, Tile and Span.
- **Multi-monitor aware:** Settings detects the primary resolution and monitor count; on Windows you can target all monitors or a specific monitor using `IDesktopWallpaper`. On Linux the fit mode and desktop environment helpers are used.

### Downloads

- **Download folder** configurable in Settings (defaults to `Pictures/Wallina`).
- Single wallpaper download from a tile or the inspector; **multi-select batch download** of several selected wallpapers.
- **Live overall progress** with a percentage and progress bar while a download is running.
- **Resume:** retrying a download for a partially written file continues from its existing size with an HTTP `Range` request. A completed download is reused.
- **Automatic retries with backoff** for network errors, timeouts, HTTP 408/429 and 5xx responses, unexpected HTML responses, and truncated streams (checked against `Content-Length`).
- Browser-like request headers and a Wallhaven `Referer` for download requests.
- Safe file names/extension derived from the wallpaper metadata (`wallhaven-<id>.<ext>`).
- **Downloaded view** lists metadata for wallpapers downloaded through Wallina (with cached thumbnails), each with the same set/download/favorite/open actions; **Open download folder** opens the destination folder.

### Favorites, history and collections

- **Favorites** — toggle from a tile or the inspector; listed in the Favorites view.
- **History** — wallpapers applied as desktop wallpaper, newest first (up to 200 entries).
- **Downloaded** — metadata of wallpapers downloaded through Wallina, newest first (up to 200 entries).
- **Local collection** — add wallpapers from the inspector; displayed in the Collections view.
- **Remote Wallhaven collections** — fetch your account collections with an API key and load a collection's wallpapers into Browse.
- **Local library** — enter a folder path in Library; top-level JPG/JPEG/PNG/WebP/BMP/GIF files are listed as preview cards and can be set as wallpaper.

### Settings

Cards for:

- **Wallhaven account:** API key (password field, optional; needed for NSFW and collections) and the detected username.
- **Display & fit:** detected primary resolution and monitor count, target monitor, fit mode, list view switch, card size, font size.
- **Auto-rotation:** enabled switch, interval in hours, source (Favorites / History / Downloaded), active hours from/to, pause on battery.
- **System:** close to tray, silent autostart at login, offline mode, cache limit in MB (default 512).
- **Theme:** Rust/UI Light or Dark (default Dark). Older 10-theme settings are migrated to the closest light/dark choice.

### Appearance

- **Rust/UI theme** — shadcn-style design tokens emitted from `src/theme.rs` so both the app shell and vendored components share one palette.
- **Vendored Rust/UI components** — Button, Input, Label, Select, Switch, Card, Badge, Dialog, Progress and Separator are used throughout the interface (`src/components/ui/`, compiled Tailwind CSS in `assets/tailwind.css`).
- **Bilingual UI** — English and Persian (فارسی) with proper `dir`/`rtl` layout.
- **Embedded Vazirmatn font** — Persian text renders correctly even without a system font.

### Automation and system integration

- **Auto-rotate** wallpapers on a schedule from Favorites, History or Downloaded wallpapers.
- **Active hours** — rotation only happens between the chosen hours.
- **Pause on battery** — skip rotation when the system reports battery power.
- **System tray** (Windows and Linux) — Show Wallina / Quit.
- **Close to tray** — optional; closing the window hides it instead of quitting.
- **Silent autostart** — `--tray` starts hidden; startup entry is written to the Windows Run key or an XDG autostart `.desktop` file on Linux.

### Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| `1` … `5` | Switch sections: Browse, Favorites, History, Downloaded, Settings |
| `R` | Refresh search |
| `Enter` (in the search field) | Run search |
| `Esc` | Close the inspector dialog |

Shortcuts are ignored while typing in an input, except `Esc`.

### Privacy, updates and stability

- API key is stored locally and protected with **Windows DPAPI** on Windows.
- No telemetry, analytics or third-party servers — only Wallhaven API requests and GitHub Releases update checks.
- **Ask-first updater:** on startup Wallina checks GitHub Releases in the background and only shows a notification. In **About**, checking updates reports the result; if a newer release has a Windows setup `.exe`, **Download & install** downloads it with progress and launches it via the Windows elevation prompt (`runas`). No silent install.
- **Atomic config writes** and a debounced background save so the UI never blocks on disk.
- **Bounded disk cache** for thumbnails and full previews, with a configurable size limit; cached files are pruned at startup.
- Saved state: favorites, history, downloaded metadata, filters, last results/total/page, saved searches, collections, rotation settings, fit mode, target monitor, theme, layout prefs, library folder and the encrypted API key.
- **GitHub Actions CI** runs `cargo test --release` on Windows.

## Install

**Current version: 0.3.2**

### Windows

Download **`Wallina-0.3.2-setup.exe`** from the [latest GitHub Release](https://github.com/jnjal/wallina/releases/latest) and run it. The NSIS installer installs to Program Files with desktop and Start menu shortcuts and an uninstaller.

### Linux (build from source)

The GitHub release workflow publishes only the Windows installer. Linux builds are supported from source using the script in `packaging/linux/build-deb.sh`, which builds `wallina_0.3.2_amd64.deb` (requires `cargo`, `dpkg-deb`, and GTK3/WebKitGTK 4.1 development libraries):

```bash
git clone https://github.com/jnjal/wallina.git
cd wallina
./packaging/linux/build-deb.sh
sudo apt install ./wallina_0.3.2_amd64.deb
```

All published versions are on the [Releases page](https://github.com/jnjal/wallina/releases).

### Requirements

- Windows 10/11 (64-bit) for the published installer
- Rust toolchain (and Linux desktop build dependencies) to build from source
- Internet connection for search and downloads

## Getting started

1. Install and open Wallina (or run `wallina --tray` to start hidden).
2. Optionally add a Wallhaven API key in **Settings** (needed for NSFW and account collections).
3. Search or use the category, purity, sorting and color filters.
4. Click a wallpaper to open the inspector, then **Set wallpaper** or **Download**.
5. Open **Settings** to configure the download folder, fit mode, rotation schedule, autostart and theme.

## API key

Get a key from [wallhaven.cc/settings/account](https://wallhaven.cc/settings/account) and paste it into **Settings → Wallhaven account**. It is kept in the local config store (DPAPI-protected on Windows) and sent only to Wallhaven.

## How wallpaper setting works

- **Windows:** `SystemParametersInfoW` for all monitors; the `IDesktopWallpaper` COM interface for a specific monitor.
- **Linux:** GNOME (`gsettings`), KDE Plasma (`plasma-apply-wallpaperimage` / `qdbus`), XFCE (`xfconf-query`), with `feh`/`swaybg` fallbacks.
- **Fit modes** — Fill, Fit, Stretch, Center, Tile and Span.

Downloads default to `Pictures/Wallina` (configurable). The store (`store.json`) and image cache live in the user's config/cache directories. The store keeps the same on-disk shape as the Slint-era app so existing favorites, history, downloads, filters and settings survive upgrading to 0.3.2.

## Troubleshooting

- **A wallpaper download fails** — click **Download** again; a partial file in the download folder is resumed with HTTP `Range`. Temporary network errors and rate limits are retried automatically with backoff.
- **NSFW results are empty** — add a valid Wallhaven API key in Settings.
- **App closed to tray instead of quitting** — use the tray menu **Quit**, or turn off *Close to tray* in Settings.
- **Auto-rotation does not run** — check the enabled switch, the source list is not empty, the current time is inside the active hours, and *Pause on battery* is off if running on battery.
- **Window does not appear on launch** — Wallina may have been started with `--tray` (silent autostart) or closed to tray; use the tray icon's **Show Wallina**.

## For developers

```bash
git clone https://github.com/jnjal/wallina.git
cd wallina
cargo test
cargo test --release
cargo build --release
```

`src/` contains the Rust backend (Wallhaven API, filters, storage, updater, Windows/Linux wallpaper helpers) and `src/main.rs` contains the Dioxus + Rust/UI interface.

### Windows installer

The installer script is `installer/wallina.nsi`:

```bat
makensis /DVERSION=0.3.2 /DEXE=..\target\release\wallina.exe installer\wallina.nsi
```

It writes `Wallina-0.3.2-setup.exe` into the `installer/` folder.

### CI and releases

- `.github/workflows/ci.yml` runs `cargo test --release` on every push and pull request (Windows).
- `.github/workflows/build-windows.yml` is dispatched manually with a `version` input: it stamps the Cargo version, runs `cargo test --release` and `cargo build --release`, builds the NSIS installer and publishes a GitHub Release tagged `v<version>` with `Wallina-<version>-setup.exe`. Linux packaging is not part of this workflow.

### Project layout

- `src/` — Rust modules: API, filters, storage, updater, secret helper, theme, wallpaper helpers
- `src/main.rs` — Dioxus + Rust/UI application UI and actions
- `src/components/` — vendored Rust/UI registry components (`ui/`, `hooks/`) and `NOTICE.md`
- `src/theme.rs` — Rust/UI light/dark palettes and design-token emission
- `assets/` — `style.css` shell styles, `tailwind-input.css` + compiled `tailwind.css`, icon, embedded Vazirmatn font
- `packaging/linux/` — `.deb` packaging script and desktop entry
- `installer/` — NSIS installer script
- `.github/workflows/` — CI test and Windows build/release pipelines

To regenerate the component CSS after changing classes in Rust sources:

```bash
npm install --no-save tailwindcss @tailwindcss/cli tw-animate-css
npx @tailwindcss/cli -i assets/tailwind-input.css -o assets/tailwind.css
```

## Contributing

Contributions are welcome:

1. Fork the repository and create a branch for your change.
2. Make your change, then run `cargo test` and make sure everything passes.
3. Open a pull request against `main` describing what you changed and why.

Found a bug or have an idea? Open an issue in the [Issues](https://github.com/jnjal/wallina/issues) tab instead of sending a pull request first.

## License

MIT
