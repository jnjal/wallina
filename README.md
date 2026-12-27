# Wallina

Desktop wallpaper app for [Wallhaven](https://wallhaven.cc), built with Rust + Dioxus and a Rust/UI (shadcn-style) component layer. Persian/English UI with full RTL.

**Install:** download the installer from [GitHub Releases](https://github.com/jnjal/wallina/releases) only. Windows is supported; Linux support is planned for a future release.

## Features

- Wallhaven search with categories, purity (SFW/Sketchy/NSFW), sorting, toplist range, minimum/exact resolution, aspect ratio, color, excluded tags, random seed, saved searches
- Optional Wallhaven API key (NSFW + your collections), protected at rest with Windows DPAPI
- Large preview/inspector with tags, colors, views/favorites
- Set wallpaper on all monitors or one specific monitor, with fit modes (fill/fit/stretch/center/tile/span)
- Download to `Pictures/Wallina` (configurable), batch download, downloaded section, local library folder
- Favorites, history, local collections, Wallhaven collections
- Auto-rotation from favorites/history/downloaded with hour window and pause-on-battery
- System tray, close-to-tray, silent autostart with Windows (`--tray`)
- 10 themes (5 light, 5 dark), accent sync with wallpaper colors, card size, font size, list/grid view
- Offline mode with last results, bounded image cache
- Update check that asks first and downloads only on your command
- Keyboard shortcuts: `1`–`5` sections, `R` refresh, `Esc` close preview

## Build

```sh
cargo build --release
# Windows installer (NSIS):
makensis /DVERSION=0.3.0 installer/wallina.nsi
```

Requires the WebView2 runtime on Windows (preinstalled on most Windows 10/11 systems).

Website: https://jnjal.github.io · Repository: https://github.com/jnjal/wallina
