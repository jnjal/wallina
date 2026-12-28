# Rust/UI components

Vendored verbatim from the official Rust/UI registry
(https://github.com/rust-ui/dioxus-ui, `app_crates/registry/src/ui/`,
MIT license) following its copy-paste model: button, input, select, card,
badge, switch, chips, progress, dialog, label, separator, plus the
`use_can_scroll_vertical` / `use_random` hooks select depends on.

Local adaptations (kept minimal):
- import paths `crate::components::hooks::` -> `crate::components::hooks::`
- `switch.rs`: added `on_checked` callback so settings can react
  (upstream Switch is uncontrolled only)
- `dialog.rs`: added controlled `open`/`on_close` to DialogContent so the
  inspector can be driven by app state (upstream is trigger-only)
- `select.rs`: replaced the inline-JS dropdown with Dioxus state (`open`
  signal + outside-click layer), so selects work inside the desktop webview
  without relying on injected <script> execution; logical `start-0`/`ms-auto`
  for RTL
- `chips.rs`: ChipItem gained `checked`/`on_click` for filter chips

Styling is Tailwind CSS v4 compiled from `assets/tailwind-input.css`
(the registry's default light/dark tokens) into `assets/tailwind.css`.
