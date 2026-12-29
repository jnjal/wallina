# Wallina — Blood edition

English-only, LTR-only rewrite of Wallina in [Blood](https://blood-lang.org)
0.0.26 with Blood's native `pkg/ui`, kept on the `blood-alt` branch.

The Rust/Dioxus implementation remains in the repository root as the legacy
mainline app. This directory is a separate Blood package; it does not replace
the Rust build, its installer, or its release channel.

Version label: **0.4.0-blood-alt**. The suffix is deliberate: this build is
not a mainline release and must not be published as one. There is no in-app
update check, no update download, and no self-update in this edition. Do not
tag it, attach it to a GitHub Release, or wire it into the mainline release
workflow.

## Design

BloodLust-inspired gothic theme: charcoal panels in an antique-bronze frame,
corner flourishes, double ornament rules with moon/diamond/star marks, a
blood-orb medallion, metallic burgundy buttons, a dark icon sidebar with a
blood-red active state, and a right-hand inspector with a red stained-glass
rose window. The wallpaper grid stays readable first. A light variant of the
same theme is available in Settings.

## Implemented

- Wallhaven search with query, exclude tags, categories, purity, sorting,
  order, top range, minimum resolution, resolutions, ratios, color, and
  random seed
- Saved searches (save and load)
- Grid/list views, card sizes, multi-select with batch download, load more
- Right inspector: preview, resolution, ratio, size, views, favorites,
  category/purity, created date, colors, tags, source
- Set wallpaper, download, favorite, add to collection, copy link, open on
  Wallhaven
- Favorites, history, downloaded (newest first)
- Wallhaven remote collections (needs API key) and local collections
  (create, open, add from inspector)
- Local library folder scan with thumbnails and set-wallpaper
- Settings: API key, download/library folders, theme, list mode, card/font
  size, cache limit and clear, offline mode, close-to-tray flag, start at
  login, auto-rotation (interval, hour window, source, pause on battery),
  target monitor and fit style
- Disk thumbnail/preview cache with size pruning
- Same `store.json` shape as the Rust version where practical, so favorites,
  history, collections, and settings carry over
- About page with website/GitHub/issues links

## Known limitations

Blood is early pre-alpha. In particular:

- No tray, silent start, or real close-to-tray: `pkg/ui` has no tray yet.
  With close-to-tray enabled, closing keeps the window open with a note;
  start-at-login opens the window normally.
- No DPAPI/keychain binding. An existing `dpapi:` API key is preserved in
  `store.json` but cannot be decrypted by this edition, so it must be
  re-entered; a newly entered key is stored in plain text in `store.json`.
  Treat that file as private.
- No per-monitor wallpaper. The monitor setting is retained for store
  compatibility, but wallpaper applies to all displays.
- Downloads are buffered (max 64 MiB) with no progress, resume, retry, or
  cancel. An existing non-empty destination file is treated as complete.
- Network/disk work runs synchronously after a short UI delay, so the window
  can pause during long requests. There is no request cancellation.
- Blood's HTTP client has no proxy option and does not honor
  `HTTP_PROXY`/`HTTPS_PROXY`; it needs a direct route to Wallhaven (for
  example a system-wide/TUN VPN rather than an HTTP proxy).
- Copy link uses the platform clipboard tool (`wl-copy`/`xclip`/`xsel`,
  PowerShell `Set-Clipboard`, or `osascript`); Blood exposes no clipboard API
  in `ui.app` 0.0.26.
- Linux wallpaper setting depends on desktop tools (GNOME-family
  `gsettings`, KDE `plasma-apply-wallpaperimage`/`qdbus`, XFCE
  `xfconf-query`, then `swww`/`feh`). macOS autostart is not wired.
- Headings use the system serif face; no gothic display font is bundled.
  Medallions, rose window, corners, and texture are drawn with `pkg/ui`
  canvas strokes/triangles rather than image assets.
- Saved-search, remote-collection, and local-collection button rows show the
  first few entries; local thumbnails are decoded for the first 80 images.
- No installer or packaging. Linux needs wgpu-native v29, Vulkan, Clang, and
  Wayland/XCB/xkbcommon/FreeType/HarfBuzz/Fontconfig libraries. Windows
  support in Blood 0.0.26 is experimental and this edition was not tested on
  Windows. Blood TLS/crypto is unaudited.

## Build

Install Blood 0.0.26 from the official source, and make wgpu-native v29
headers/libraries visible to Clang. Then:

```sh
cd blood
blood check
blood test
blood build --release -o wallina-blood
./wallina-blood
```

If wgpu-native is installed outside the compiler search path, point
`BLOOD_CC` at a small Clang wrapper that adds its include/library paths and
rpath before building.
