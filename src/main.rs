#![cfg_attr(all(not(debug_assertions), not(test)), windows_subsystem = "windows")]
//! Wallina — Dioxus + Rust/UI (shadcn-style) desktop app.
//! Wallhaven search/filters, favorites, history, downloaded view, local and
//! remote collections, local library, per-monitor set + fit modes,
//! auto-rotation, tray + silent autostart, light/dark Rust/UI theme,
//! fa/en + RTL, ask-first updates, NSIS installer (see installer/).

mod api;
mod components;
mod filters;
mod secret;
mod storage;
mod theme;
mod update;
mod wallpaper;

use api::Wallpaper;
use dioxus::prelude::*;
use std::collections::HashSet;
use storage::Store;
// Real Rust/UI registry components (vendored, see src/components/NOTICE.md)
use components::ui::badge::{Badge, BadgeVariant};
use components::ui::button::{Button, ButtonSize, ButtonVariant};
use components::ui::card::{Card, CardContent, CardHeader, CardTitle};
use components::ui::dialog::{Dialog, DialogContent};
use components::ui::input::{Input, InputType};
use components::ui::label::Label;
use components::ui::progress::Progress;
use components::ui::select::{Select, SelectContent, SelectGroup, SelectOption, SelectTrigger, SelectValue};
use components::ui::separator::Separator;
use components::ui::switch::Switch;

const CSS: &str = include_str!("../assets/style.css");
/// Compiled Tailwind v4 for the vendored Rust/UI components
/// (assets/tailwind-input.css -> assets/tailwind.css).
const TAILWIND_CSS: &str = include_str!("../assets/tailwind.css");
const FONT_B64: &str = include_str!("../assets/fonts/Vazirmatn.ttf.b64");
/// Real Wallina logo rasterized to 32px (tray) and 128px (window/taskbar)
/// as RGBA base64 so no runtime image decoder is needed.
const ICON32_B64: &str = include_str!("../assets/icon32.rgba.b64");
const ICON128_B64: &str = include_str!("../assets/icon128.rgba.b64");

fn icon_rgba(size: u32) -> Option<Vec<u8>> {
    use std::sync::OnceLock;
    static ICON32: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    static ICON128: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    match size {
        32 => ICON32.get_or_init(|| secret::b64_decode(ICON32_B64)).clone(),
        128 => ICON128.get_or_init(|| secret::b64_decode(ICON128_B64)).clone(),
        _ => None,
    }
}

/// App CSS with the embedded Vazirmatn font (works without a system font).
fn app_css() -> &'static str {
    static CSS_ALL: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    CSS_ALL.get_or_init(|| {
        let b64: String = FONT_B64.chars().filter(|c| !c.is_whitespace()).collect();
        format!(
            "@font-face{{font-family:'Vazirmatn';src:url(data:font/ttf;base64,{b64}) format('truetype');font-weight:100 900;font-display:swap;}}\n{TAILWIND_CSS}\n{CSS}"
        )
    })
}

fn main() {
    let silent = std::env::args().any(|a| a == "--tray");
    let store = Store::load();
    api::prune_cache(store.cache_limit_mb * 1024 * 1024);
    let mut window = dioxus::desktop::WindowBuilder::new()
        .with_title("Wallina")
        .with_inner_size(dioxus::desktop::tao::dpi::LogicalSize::new(1280.0, 820.0))
        .with_visible(!silent);
    if let Some(rgba) = icon_rgba(128) {
        if let Ok(icon) = dioxus::desktop::tao::window::Icon::from_rgba(rgba, 128, 128) {
            window = window.with_window_icon(Some(icon));
        }
    }
    let mut cfg = dioxus::desktop::Config::new()
        .with_window(window)
        // Dioxus adds a native Window/Edit menu by default; Wallina does not
        // use it. Keep the decorated title bar and its window controls.
        .with_menu(None::<dioxus::desktop::muda::Menu>);
    if store.close_to_tray {
        cfg = cfg.with_close_behaviour(dioxus::desktop::WindowCloseBehaviour::WindowHides);
    }
    dioxus::LaunchBuilder::desktop().with_cfg(cfg).launch(App);
}

#[cfg(any(windows, target_os = "linux"))]
mod tray {
    use std::sync::mpsc::{channel, Receiver, Sender};
    use std::sync::{Mutex, OnceLock};

    pub enum TrayEvent { Show, Quit }
    static TX: OnceLock<Mutex<Sender<TrayEvent>>> = OnceLock::new();
    static RX: OnceLock<Mutex<Receiver<TrayEvent>>> = OnceLock::new();

    pub fn poll() -> Option<TrayEvent> {
        RX.get().and_then(|rx| rx.lock().ok()).and_then(|rx| rx.try_recv().ok())
    }

    pub fn start() {
        let (tx, rx) = channel::<TrayEvent>();
        let _ = TX.set(Mutex::new(tx));
        let _ = RX.set(Mutex::new(rx));
        #[cfg(target_os = "linux")]
        {
            // muda menus must be built on the GTK main thread; Dioxus
            // desktop owns that loop, so schedule onto it.
            gtk::glib::idle_add_once(|| {
                let tray = build_tray();
                std::mem::forget(tray);
            });
        }
        #[cfg(windows)]
        std::thread::spawn(|| {
            let _tray = build_tray();
            forward_events();
        });
    }

    fn forward_events() {
        // show/quit ids are matched by label order in build_tray via TX;
        // here we just relay raw menu events as Show/Quit by id hash set
        // stored in IDS.
        let events = muda::MenuEvent::receiver();
        while let Ok(ev) = events.recv() {
            let ids = IDS.get().cloned().unwrap_or_default();
            let msg = if ev.id == ids.0 { Some(TrayEvent::Show) }
                else if ev.id == ids.1 { Some(TrayEvent::Quit) } else { None };
            if let Some(msg) = msg {
                if let Some(tx) = TX.get().and_then(|t| t.lock().ok()) {
                    let _ = tx.send(msg);
                }
            }
        }
    }

    static IDS: OnceLock<(muda::MenuId, muda::MenuId)> = OnceLock::new();

    fn build_tray() -> Option<tray_icon::TrayIcon> {
        use muda::{Menu, MenuItem};
        use tray_icon::{Icon, TrayIconBuilder};
        let menu = Menu::new();
        let show = MenuItem::new("Show Wallina", true, None);
        let quit = MenuItem::new("Quit", true, None);
        let _ = IDS.set((show.id().clone(), quit.id().clone()));
        let _ = menu.append_items(&[&show, &quit]);
        let mut builder = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("Wallina");
        if let Some(rgba) = crate::icon_rgba(32) {
            if let Ok(icon) = Icon::from_rgba(rgba, 32, 32) {
                builder = builder.with_icon(icon);
            }
        }
        #[cfg(target_os = "linux")]
        std::thread::spawn(forward_events);
        builder.build().ok()
    }
}

/// Scroll listener: asks Rust for the next page near the bottom and shows
/// a floating back-to-top button once the gallery is scrolled down.
const SCROLL_JS: &str = r#"
(function () {
  let attached = null, lastSent = 0;
  function attach() {
    const el = document.querySelector('.content');
    if (!el || el === attached) return;
    attached = el;
    let btn = document.querySelector('.back-to-top');
    if (!btn) {
      btn = document.createElement('button');
      btn.className = 'back-to-top';
      btn.textContent = '\u2191';
      btn.title = 'Back to top';
      btn.addEventListener('click', () => el.scrollTo({ top: 0, behavior: 'smooth' }));
      (document.querySelector('.app') || document.body).appendChild(btn);
    }
    el.addEventListener('scroll', () => {
      btn.classList.toggle('show', el.scrollTop > 600);
      const nearBottom = el.scrollTop + el.clientHeight > el.scrollHeight - 900;
      const now = Date.now();
      if (nearBottom && now - lastSent > 900) {
        lastSent = now;
        dioxus.send('more');
      }
    }, { passive: true });
  }
  attach();
  setInterval(attach, 1500);
})();
await new Promise(() => {});
"#;

/// Global keyboard shortcuts kept outside form fields so typing in inputs
/// never switches views or triggers a search.
const SHORTCUTS_JS: &str = r#"
(function () {
  function isEditable() {
    const el = document.activeElement;
    if (!el) return false;
    const tag = el.tagName;
    return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || el.isContentEditable;
  }
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') { dioxus.send('Esc'); return; }
    if (isEditable() || e.ctrlKey || e.altKey || e.metaKey) return;
    if (e.key === 'r' || e.key === 'R') { dioxus.send('R'); }
    else if (e.key >= '1' && e.key <= '5') { dioxus.send(e.key); }
  });
})();
await new Promise(() => {});
"#;

fn t<'a>(fa: bool, fa_s: &'a str, en_s: &'a str) -> &'a str { if fa { fa_s } else { en_s } }

fn open_url(url: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
    #[cfg(target_os = "macos")]
    { let _ = std::process::Command::new("open").arg(url).spawn(); }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    { let _ = std::process::Command::new("xdg-open").arg(url).spawn(); }
}

#[derive(Clone, Copy, PartialEq)]
enum View { Browse, Favorites, History, Downloads, Collections, Library, Settings, About }

enum DlMsg { Progress(u64, u64), Done(Result<(), String>) }
enum UpdateMsg { Progress(u64, u64), Done(Result<std::path::PathBuf, String>) }

#[component]
fn App() -> Element {
    // Start the tray once the UI (and GTK on Linux) is initialized.
    use_hook(|| {
        #[cfg(any(windows, target_os = "linux"))]
        tray::start();
    });
    let mut store = use_signal(Store::load);
    let mut view = use_signal(|| View::Browse);
    let mut results = use_signal(Vec::<Wallpaper>::new);
    let mut total = use_signal(|| 0u64);
    let mut last_page = use_signal(|| 1u32);
    let mut loading = use_signal(|| false);
    let mut toast = use_signal(String::new);
    let mut inspector = use_signal(|| Option::<Wallpaper>::None);
    let mut select_mode = use_signal(|| false);
    let mut selected = use_signal(HashSet::<String>::new);
    let mut update_info = use_signal(|| Option::<update::UpdateStatus>::None);
    let mut progress = use_signal(|| Option::<(u64, u64)>::None);

    let fa = store.read().language == "fa";
    let palette = theme::palette(store.read().theme);
    let vars = format!(
        "{}--font-size:{}px;--card-min:{}px;",
        palette.css_vars(),
        store.read().font_size + 1,
        [210, 260, 330][store.read().card_size.clamp(0, 2) as usize]
    );

    // Keep the document root (body, scrollbars, native controls) in sync with
    // the selected Rust/UI palette as well as the .app element.
    use_effect(move || {
        let s = store.read();
        let p = theme::palette(s.theme);
        let root_vars = format!(
            "{}--font-size:{}px;--card-min:{}px;",
            p.css_vars(),
            s.font_size + 1,
            [210, 260, 330][s.card_size.clamp(0, 2) as usize]
        );
        let dark = p.dark;
        drop(s);
        let js = format!(
            "(function(){{var r=document.documentElement;r.setAttribute('style','{root_vars}');r.classList.toggle('dark',{dark});r.style.colorScheme='{scheme}';}})();",
            scheme = if dark { "dark" } else { "light" }
        );
        let _ = dioxus::document::eval(&js);
    });

    // Initial search (or offline last results).
    use_future(move || async move {
        if store.read().offline && !store.read().last_results.is_empty() {
            results.set(store.read().last_results.clone());
            total.set(store.read().last_total);
            last_page.set(store.read().last_page.max(1));
        } else {
            do_search(store, results, total, last_page, loading, toast, false);
        }
    });

    // Background update check shortly after startup (never blocks launch;
    // only notifies — downloading still needs the user's command in About).
    use_future(move || async move {
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
        if let Ok(Ok(status)) = tokio::task::spawn_blocking(update::check).await {
            if let update::UpdateStatus::Available { version, .. } = &status {
                let fa = store.read().language == "fa";
                toast.set(format!("{} {version} — {}",
                    t(fa, "نسخه تازه هست:", "New version available:"),
                    t(fa, "از بخش درباره می‌تونی دانلودش کنی", "download it from About")));
                update_info.set(Some(status));
            }
        }
    });

    // Infinite scroll + back-to-top button (JS bridge on .content).
    use_future(move || async move {
        let mut eval = dioxus::document::eval(SCROLL_JS);
        while let Ok(msg) = eval.recv::<String>().await {
            if msg == "more"
                && view() == View::Browse
                && !loading()
                && store.read().filters.page < last_page()
            {
                do_search(store, results, total, last_page, loading, toast, true);
            }
        }
    });

    // Tray events + auto-rotation ticker.
    use_future(move || async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            #[cfg(any(windows, target_os = "linux"))]
            {
                match tray::poll() {
                    Some(tray::TrayEvent::Show) => {
                        dioxus::desktop::window().set_visible(true);
                    }
                    Some(tray::TrayEvent::Quit) => std::process::exit(0),
                    None => {}
                }
            }
            maybe_rotate(store, toast, progress);
        }
    });

    // Keyboard shortcuts (1–5 sections, R refresh, Esc close inspector).
    use_future(move || async move {
        let mut eval = dioxus::document::eval(SHORTCUTS_JS);
        while let Ok(msg) = eval.recv::<String>().await {
            match msg.as_str() {
                "Esc" => inspector.set(None),
                "R" => {
                    if view() != View::Browse { view.set(View::Browse); }
                    do_search(store, results, total, last_page, loading, toast, false);
                }
                "1" => view.set(View::Browse),
                "2" => view.set(View::Favorites),
                "3" => view.set(View::History),
                "4" => view.set(View::Downloads),
                "5" => view.set(View::Settings),
                _ => {}
            }
        }
    });

    // Auto-dismiss toasts after a few seconds.
    use_effect(move || {
        let msg = toast.read().clone();
        if !msg.is_empty() {
            spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(4)).await;
                if toast.peek().as_str() == msg { toast.set(String::new()); }
            });
        }
    });

    let nav: [(View, &str, &str); 8] = [
        (View::Browse, "جست‌وجو", "Browse"),
        (View::Favorites, "علاقه‌مندی‌ها", "Favorites"),
        (View::History, "تاریخچه", "History"),
        (View::Downloads, "دانلودشده‌ها", "Downloaded"),
        (View::Collections, "کالکشن‌ها", "Collections"),
        (View::Library, "کتابخانه محلی", "Local library"),
        (View::Settings, "تنظیمات", "Settings"),
        (View::About, "درباره", "About"),
    ];

    rsx! {
        style { dangerous_inner_html: app_css() }
        div {
            class: if palette.dark { "app dark" } else { "app" },
            dir: if fa { "rtl" } else { "ltr" },
            style: "{vars}",
            aside { class: "sidebar",
                div { class: "logo", "Wall", span { "ina" } }
                for (v, fa_label, en_label) in nav {
                    Button {
                        variant: if view() == v { ButtonVariant::Default } else { ButtonVariant::Ghost },
                        class: "w-full justify-start gap-2.5",
                        onclick: move |_| view.set(v),
                        {match v {
                            View::Browse => rsx! { icons::Search { class: "size-4" } },
                            View::Favorites => rsx! { icons::Heart { class: "size-4" } },
                            View::History => rsx! { icons::History { class: "size-4" } },
                            View::Downloads => rsx! { icons::Download { class: "size-4" } },
                            View::Collections => rsx! { icons::LayoutGrid { class: "size-4" } },
                            View::Library => rsx! { icons::FolderOpen { class: "size-4" } },
                            View::Settings => rsx! { icons::Settings { class: "size-4" } },
                            View::About => rsx! { icons::Info { class: "size-4" } },
                        }}
                        {t(fa, fa_label, en_label)}
                    }
                }
                div { class: "spacer" }
                div { class: "hint",
                    {t(fa, "میان‌برها: ۱ تا ۵ بخش‌ها، R تازه‌سازی، Esc بستن",
                          "Shortcuts: 1–5 sections, R refresh, Esc close")}
                }
                Button {
                    variant: ButtonVariant::Outline, size: ButtonSize::Sm, class: "w-full",
                    onclick: move |_| {
                        store.with_mut(|s| {
                            s.language = if s.language == "fa" { "en".into() } else { "fa".into() };
                            s.save_async();
                        });
                    },
                    {t(fa, "English", "فارسی")}
                }
            }
            main { class: "main",
                header { class: "topbar",
                    h1 {
                        {match view() {
                            View::Browse => t(fa, "جست‌وجوی والپیپر", "Browse wallpapers"),
                            View::Favorites => t(fa, "علاقه‌مندی‌ها", "Favorites"),
                            View::History => t(fa, "تاریخچه", "History"),
                            View::Downloads => t(fa, "دانلودشده‌ها", "Downloaded"),
                            View::Collections => t(fa, "کالکشن‌ها", "Collections"),
                            View::Library => t(fa, "کتابخانه محلی", "Local library"),
                            View::Settings => t(fa, "تنظیمات", "Settings"),
                            View::About => t(fa, "درباره والینا", "About Wallina"),
                        }}
                    }
                    if view() == View::Browse {
                        Badge { variant: BadgeVariant::Secondary, "{total()} " {t(fa, "نتیجه", "results")} }
                        Button {
                            variant: if store.read().list_mode { ButtonVariant::Default } else { ButtonVariant::Secondary },
                            size: ButtonSize::Sm,
                            onclick: move |_| store.with_mut(|s| { s.list_mode = !s.list_mode; s.save_async(); }),
                            icons::LayoutGrid { class: "size-4" }
                            {t(fa, "لیست / گرید", "List / grid")}
                        }
                        Button {
                            variant: ButtonVariant::Secondary, size: ButtonSize::Sm,
                            onclick: move |_| {
                                let on = !select_mode();
                                select_mode.set(on);
                                if !on { selected.set(HashSet::new()); }
                            },
                            {t(fa, "انتخاب چندتایی", "Multi-select")}
                        }
                        if select_mode() && !selected.read().is_empty() {
                            Button {
                                size: ButtonSize::Sm,
                                onclick: move |_| batch_download(store, results, selected, toast, progress),
                                {t(fa, "دانلود انتخاب‌شده‌ها", "Download selected")} " ({selected.read().len()})"
                            }
                        }
                    }
                }
                div { class: "content",
                    {match view() {
                        View::Browse => rsx! {
                            FiltersBar { store, results, total, last_page, loading, toast }
                            if !results.read().is_empty() {
                                WallpaperGrid {
                                    items: results(), store, inspector, toast, progress,
                                    select_mode: select_mode(), selected,
                                }
                            }
                            if loading() {
                                div { class: "empty", {t(fa, "در حال بارگذاری…", "Loading…")} }
                            } else if results.read().is_empty() {
                                div { class: "empty", {t(fa, "نتیجه‌ای نیست؛ فیلترها را عوض کن.", "No results; try different filters.")} }
                            } else if store.read().filters.page < last_page() {
                                div { class: "empty", style: "padding:26px 20px",
                                    {t(fa, "برای دیدن بیشتر اسکرول کن ↓", "Scroll for more ↓")}
                                }
                            }
                        },
                        View::Favorites => rsx! {
                            WallpaperGrid {
                                items: store.read().favorites.clone(), store, inspector, toast, progress,
                                select_mode: false, selected,
                            }
                        },
                        View::History => rsx! {
                            WallpaperGrid {
                                items: store.read().history.clone(), store, inspector, toast, progress,
                                select_mode: false, selected,
                            }
                        },
                        View::Downloads => rsx! {
                            DownloadsView { store, inspector, toast, progress, selected }
                        },
                        View::Collections => rsx! {
                            CollectionsView { store, inspector, toast, progress, selected, results, total, last_page, view }
                        },
                        View::Library => rsx! { LibraryView { store, toast } },
                        View::Settings => rsx! { SettingsView { store, toast } },
                        View::About => rsx! { AboutView { store, toast, update_info, progress } },
                    }}
                }
            }
            if let Some(w) = inspector() {
                Inspector { w, store, inspector, toast, progress }
            }
            if let Some((done, all)) = progress() {
                div { class: "toast",
                    div { style: "margin-bottom:8px;min-width:280px",
                        {t(fa, "در حال دانلود…", "Downloading…")} " "
                        if all > 0 { "{done * 100 / all.max(1)}%" }
                    }
                    Progress { value: done as f64, max: all.max(1) as f64 }
                }
            }
            if progress().is_none() && !toast.read().is_empty() {
                div { class: "toast", "{toast}" }
            }
        }
    }
}

fn save(store: &mut Signal<Store>) {
    store.read().save_async();
}

fn do_search(
    mut store: Signal<Store>,
    mut results: Signal<Vec<Wallpaper>>,
    mut total: Signal<u64>,
    mut last_page: Signal<u32>,
    mut loading: Signal<bool>,
    mut toast: Signal<String>,
    append: bool,
) {
    if loading() { return; }
    loading.set(true);
    let (mut filters, key, fa) = {
        let s = store.read();
        (s.filters.clone(), s.api_key.clone(), s.language == "fa")
    };
    if append {
        filters.page += 1;
    } else {
        filters.page = 1;
    }
    spawn(async move {
        let f2 = filters.clone();
        let res = tokio::task::spawn_blocking(move || api::search(&f2, &key, fa)).await;
        loading.set(false);
        match res {
            Ok(Ok(resp)) => {
                total.set(resp.meta.total);
                last_page.set(resp.meta.last_page.max(1));
                if append {
                    results.with_mut(|r| r.extend(resp.data.clone()));
                } else {
                    results.set(resp.data.clone());
                }
                store.with_mut(|s| {
                    s.filters.page = filters.page;
                    if let Some(seed) = resp.meta.seed.clone() {
                        if s.filters.sorting == "random" { s.filters.seed = seed; }
                    }
                    s.last_results = results.read().clone();
                    s.last_total = resp.meta.total;
                    s.last_page = resp.meta.last_page;
                    s.save_async();
                });
            }
            Ok(Err(e)) => toast.set(e),
            Err(e) => toast.set(e.to_string()),
        }
    });
}

fn set_wallpaper_action(
    mut store: Signal<Store>,
    w: Wallpaper,
    mut toast: Signal<String>,
    mut progress: Signal<Option<(u64, u64)>>,
) {
    let fa = store.read().language == "fa";
    let dir = store.read().download_dir();
    let monitor = store.read().target_monitor;
    let style = store.read().wallpaper_style;
    toast.set(t(fa, "در حال دانلود و ست‌کردن…", "Downloading and setting…").into());
    progress.set(Some((0, w.file_size)));
    spawn(async move {
        let w2 = w.clone();
        let res = tokio::task::spawn_blocking(move || {
            let path = wallpaper::download(&w2, &dir)?;
            let m = if monitor < 0 { None } else { Some(monitor as usize) };
            wallpaper::set_wallpaper_monitor(&path, fa, m, style)?;
            Ok::<_, String>(path)
        }).await;
        progress.set(None);
        match res {
            Ok(Ok(_)) => {
                store.with_mut(|s| {
                    s.push_history(&w);
                    s.push_downloaded(&w);
                    s.active_title = w.id.clone();
                    s.active_meta = w.resolution.clone();
                    s.save_async();
                });
                toast.set(t(fa, "والپیپر ست شد", "Wallpaper set").into());
            }
            Ok(Err(e)) => toast.set(e),
            Err(e) => toast.set(e.to_string()),
        }
    });
}

fn download_action(
    mut store: Signal<Store>,
    w: Wallpaper,
    mut toast: Signal<String>,
    mut progress: Signal<Option<(u64, u64)>>,
) {
    let fa = store.read().language == "fa";
    let dir = store.read().download_dir();
    progress.set(Some((0, w.file_size)));
    spawn(async move {
        let w2 = w.clone();
        let dest = dir.join(wallpaper::file_name(&w2));
        let url = w2.path.clone();
        let (tx, rx) = std::sync::mpsc::channel::<DlMsg>();
        std::thread::spawn(move || {
            let result = (|| -> Result<(), String> {
                use std::sync::atomic::AtomicBool;
                use std::sync::Arc;
                let initial = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
                if initial > 0 { return Ok(()); }
                let pause = Arc::new(AtomicBool::new(false));
                let cancel = Arc::new(AtomicBool::new(false));
                let tx_progress = tx.clone();
                let mut out: Option<Result<(), String>> = None;
                api::stream_download(&url, &dest, initial, pause, cancel, |ev| match ev {
                    api::DlEvent::Progress(done, total) => {
                        let _ = tx_progress.send(DlMsg::Progress(done, total));
                    }
                    api::DlEvent::Done => out = Some(Ok(())),
                    api::DlEvent::Failed(e) => out = Some(Err(e)),
                    api::DlEvent::Canceled => out = Some(Err("canceled".into())),
                    api::DlEvent::Paused(_) => out = Some(Err("paused".into())),
                });
                out.unwrap_or_else(|| Err("download failed".into()))
            })();
            let _ = tx.send(DlMsg::Done(result));
        });
        let mut final_res = None;
        while final_res.is_none() {
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    DlMsg::Progress(done, total) => progress.set(Some((done, total))),
                    DlMsg::Done(res) => final_res = Some(res),
                }
            }
            if final_res.is_none() {
                tokio::time::sleep(std::time::Duration::from_millis(120)).await;
            }
        }
        progress.set(None);
        match final_res.unwrap() {
            Ok(()) => {
                store.with_mut(|s| { s.push_downloaded(&w); s.save_async(); });
                toast.set(t(fa, "دانلود شد", "Downloaded").into());
            }
            Err(e) => toast.set(e),
        }
    });
}

fn batch_download(
    store: Signal<Store>,
    results: Signal<Vec<Wallpaper>>,
    selected: Signal<HashSet<String>>,
    toast: Signal<String>,
    progress: Signal<Option<(u64, u64)>>,
) {
    let ids = selected.read().clone();
    for w in results.read().iter().filter(|w| ids.contains(&w.id)).cloned().collect::<Vec<_>>() {
        download_action(store, w, toast, progress);
    }
}

fn maybe_rotate(mut store: Signal<Store>, toast: Signal<String>, progress: Signal<Option<(u64, u64)>>) {
    let (enabled, hours, last, source, from, to, pause_battery) = {
        let s = store.read();
        (s.auto_rotate, s.rotate_hours.max(1), s.last_rotate, s.rotation_source.clone(),
         s.rotate_from, s.rotate_to, s.pause_on_battery)
    };
    if !enabled { return; }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    if now.saturating_sub(last) < hours as u64 * 3600 { return; }
    let hour = wallpaper::local_hour();
    if hour < from || hour >= to.max(from + 1) { return; }
    if pause_battery && wallpaper::on_battery() { return; }
    let pool: Vec<Wallpaper> = {
        let s = store.read();
        match source.as_str() {
            "history" => s.history.clone(),
            "downloaded" => s.downloaded.clone(),
            _ => s.favorites.clone(),
        }
    };
    if pool.is_empty() { return; }
    let idx = store.read().rotate_index % pool.len();
    let w = pool[idx].clone();
    store.with_mut(|s| {
        s.last_rotate = now;
        s.rotate_index = idx + 1;
        s.save_async();
    });
    set_wallpaper_action(store, w, toast, progress);
}

#[component]
fn FiltersBar(
    mut store: Signal<Store>,
    results: Signal<Vec<Wallpaper>>,
    total: Signal<u64>,
    last_page: Signal<u32>,
    loading: Signal<bool>,
    toast: Signal<String>,
) -> Element {
    let fa = store.read().language == "fa";
    let f = store.read().filters.clone();
    let search = move |_: MouseEvent| do_search(store, results, total, last_page, loading, toast, false);
    let sort_label = filters::SORTINGS.iter()
        .find(|(v, _, _)| *v == f.sorting)
        .map(|(_, fa_l, en_l)| t(fa, fa_l, en_l).to_string())
        .unwrap_or_else(|| f.sorting.clone());
    let range_label = filters::TOP_RANGES.iter()
        .find(|(v, _, _)| *v == f.top_range)
        .map(|(_, fa_l, en_l)| t(fa, fa_l, en_l).to_string())
        .unwrap_or_else(|| f.top_range.clone());
    let atleast_label = if f.atleast.is_empty() {
        t(fa, "هر اندازه", "Any").to_string()
    } else {
        f.atleast.clone()
    };
    let ratio_label = if f.ratios.is_empty() {
        t(fa, "همه", "All").to_string()
    } else {
        f.ratios.clone()
    };
    let order_label = if f.order == "asc" {
        t(fa, "صعودی", "Ascending").to_string()
    } else {
        t(fa, "نزولی", "Descending").to_string()
    };
    rsx! {
        div { class: "filters",
            div { class: "field grow",
                onkeydown: move |e| {
                    if e.key().to_string() == "Enter" {
                        do_search(store, results, total, last_page, loading, toast, false);
                    }
                },
                Label { {t(fa, "جست‌وجو", "Search")} }
                Input {
                    value: f.query.clone(),
                    placeholder: t(fa, "مثلاً: nature mountain", "e.g. nature mountain"),
                    oninput: move |e: FormEvent| store.with_mut(|s| s.filters.query = e.value()),
                }
            }
            div { class: "field",
                Label { {t(fa, "حذف تگ", "Exclude tags")} }
                Input {
                    value: f.exclude_tags.clone(), placeholder: "dog, bird",
                    oninput: move |e: FormEvent| store.with_mut(|s| s.filters.exclude_tags = e.value()),
                }
            }
            div { class: "field",
                Label { {t(fa, "دسته‌ها", "Categories")} }
                div { class: "chips",
                    for (label, on, key) in [
                        (t(fa, "عمومی", "General"), f.general, "general"),
                        (t(fa, "انیمه", "Anime"), f.anime, "anime"),
                        (t(fa, "آدم‌ها", "People"), f.people, "people"),
                    ] {
                        Button {
                            variant: if on { ButtonVariant::Default } else { ButtonVariant::Outline },
                            size: ButtonSize::Sm,
                            onclick: move |_| store.with_mut(|s| match key {
                                "general" => s.filters.general = !s.filters.general,
                                "anime" => s.filters.anime = !s.filters.anime,
                                _ => s.filters.people = !s.filters.people,
                            }),
                            "{label}"
                        }
                    }
                }
            }
            div { class: "field",
                Label { {t(fa, "سطح محتوا", "Purity")} }
                div { class: "chips",
                    for (label, on, key) in [
                        ("SFW", f.sfw, "sfw"), ("Sketchy", f.sketchy, "sketchy"), ("NSFW", f.nsfw, "nsfw"),
                    ] {
                        Button {
                            variant: if on { ButtonVariant::Default } else { ButtonVariant::Outline },
                            size: ButtonSize::Sm,
                            onclick: move |_| store.with_mut(|s| match key {
                                "sfw" => s.filters.sfw = !s.filters.sfw,
                                "sketchy" => s.filters.sketchy = !s.filters.sketchy,
                                _ => s.filters.nsfw = !s.filters.nsfw,
                            }),
                            "{label}"
                        }
                    }
                }
            }
            div { class: "field",
                Label { {t(fa, "مرتب‌سازی", "Sorting")} }
                Select {
                    key: "{sort_label}",
                    class: "w-[150px]",
                    default_value: "{sort_label}",
                    on_change: move |v: Option<String>| {
                        if let Some(label) = v {
                            let raw = filters::SORTINGS.iter()
                                .find(|(_, fa_l, en_l)| label.as_str() == t(fa, fa_l, en_l))
                                .map(|(val, _, _)| (*val).to_string())
                                .unwrap_or(label);
                            store.with_mut(|s| { s.filters.sorting = raw; s.save_async(); });
                        }
                    },
                    SelectTrigger { SelectValue { placeholder: t(fa, "مرتب‌سازی", "Sorting") } }
                    SelectContent {
                        SelectGroup {
                            for (_, fa_l, en_l) in filters::SORTINGS {
                                SelectOption { value: t(fa, fa_l, en_l).to_string(), {t(fa, fa_l, en_l)} }
                            }
                        }
                    }
                }
            }
            div { class: "field",
                Label { {t(fa, "ترتیب", "Order")} }
                Select {
                    key: "{order_label}",
                    class: "w-[125px]",
                    default_value: "{order_label}",
                    on_change: move |v: Option<String>| {
                        if let Some(label) = v {
                            let raw = if label == t(fa, "صعودی", "Ascending") { "asc" } else { "desc" };
                            store.with_mut(|s| { s.filters.order = raw.to_string(); s.save_async(); });
                        }
                    },
                    SelectTrigger { SelectValue { placeholder: t(fa, "ترتیب", "Order") } }
                    SelectContent {
                        SelectGroup {
                            SelectOption { value: t(fa, "نزولی", "Descending").to_string(), {t(fa, "نزولی", "Descending")} }
                            SelectOption { value: t(fa, "صعودی", "Ascending").to_string(), {t(fa, "صعودی", "Ascending")} }
                        }
                    }
                }
            }
            if f.sorting == "toplist" {
                div { class: "field",
                    Label { {t(fa, "بازه برترین‌ها", "Top range")} }
                    Select {
                        key: "{range_label}",
                        default_value: "{range_label}",
                        on_change: move |v: Option<String>| {
                            if let Some(label) = v {
                                let raw = filters::TOP_RANGES.iter()
                                    .find(|(_, fa_l, en_l)| label.as_str() == t(fa, fa_l, en_l))
                                    .map(|(val, _, _)| (*val).to_string())
                                    .unwrap_or(label);
                                store.with_mut(|s| { s.filters.top_range = raw; s.save_async(); });
                            }
                        },
                        SelectTrigger { SelectValue { placeholder: t(fa, "بازه", "Range") } }
                        SelectContent {
                            SelectGroup {
                                for (_, fa_l, en_l) in filters::TOP_RANGES {
                                    SelectOption { value: t(fa, fa_l, en_l).to_string(), {t(fa, fa_l, en_l)} }
                                }
                            }
                        }
                    }
                }
            }
            div { class: "field",
                Label { {t(fa, "حداقل رزولوشن", "At least")} }
                Select {
                    key: "{atleast_label}",
                    class: "w-[135px]",
                    default_value: "{atleast_label}",
                    on_change: move |v: Option<String>| {
                        if let Some(label) = v {
                            let raw = if label == t(fa, "هر اندازه", "Any") { String::new() } else { label };
                            store.with_mut(|s| { s.filters.atleast = raw; s.save_async(); });
                        }
                    },
                    SelectTrigger { SelectValue { placeholder: t(fa, "هر اندازه", "Any") } }
                    SelectContent {
                        SelectGroup {
                            for r in filters::RESOLUTIONS {
                                SelectOption {
                                    value: if r.is_empty() { t(fa, "هر اندازه", "Any").to_string() } else { (*r).to_string() },
                                    {if r.is_empty() { t(fa, "هر اندازه", "Any") } else { *r }}
                                }
                            }
                        }
                    }
                }
            }
            div { class: "field",
                Label { {t(fa, "نسبت تصویر", "Ratio")} }
                Select {
                    key: "{ratio_label}",
                    class: "w-[120px]",
                    default_value: "{ratio_label}",
                    on_change: move |v: Option<String>| {
                        if let Some(label) = v {
                            let raw = if label == t(fa, "همه", "All") { String::new() } else { label };
                            store.with_mut(|s| { s.filters.ratios = raw; s.save_async(); });
                        }
                    },
                    SelectTrigger { SelectValue { placeholder: t(fa, "همه", "All") } }
                    SelectContent {
                        SelectGroup {
                            for r in filters::RATIOS {
                                SelectOption {
                                    value: if r.is_empty() { t(fa, "همه", "All").to_string() } else { (*r).to_string() },
                                    {if r.is_empty() { t(fa, "همه", "All") } else { *r }}
                                }
                            }
                        }
                    }
                }
            }
            div { class: "field",
                Label { {t(fa, "رنگ", "Color")} }
                div { class: "swatches",
                    for c in filters::COLORS {
                        Button {
                            variant: if f.color == *c { ButtonVariant::Default } else { ButtonVariant::Outline },
                            size: ButtonSize::IconSm,
                            class: "size-6 rounded-md border-2 p-0",
                            title: if c.is_empty() { t(fa, "هر رنگ", "Any color").to_string() } else { format!("#{c}") },
                            style: if c.is_empty() { "background:linear-gradient(45deg,#f00,#0f0,#00f)".to_string() }
                                   else { format!("background:#{c}") },
                            onclick: move |_| store.with_mut(|s| s.filters.color = c.to_string()),
                        }
                    }
                }
            }
            Button { disabled: loading(), onclick: search,
                if loading() { {t(fa, "صبر کن…", "Wait…")} } else { {t(fa, "جست‌وجو", "Search")} }
            }
            Button {
                variant: ButtonVariant::Secondary,
                onclick: move |_| {
                    let name = store.read().filters.query.clone();
                    if !name.trim().is_empty() {
                        store.with_mut(|s| {
                            let flt = s.filters.clone();
                            s.saved_searches.retain(|x| x.name != name);
                            s.saved_searches.push(storage::SavedSearch { name: name.clone(), filters: flt });
                            s.save_async();
                        });
                    }
                },
                {t(fa, "ذخیره جست‌وجو", "Save search")}
            }
            if !store.read().saved_searches.is_empty() {
                div { class: "field",
                    Label { {t(fa, "جست‌وجوهای ذخیره‌شده", "Saved searches")} }
                    div { class: "chips",
                        for saved in store.read().saved_searches.clone() {
                            Button {
                                variant: ButtonVariant::Outline, size: ButtonSize::Sm,
                                onclick: move |_| {
                                    store.with_mut(|s| s.filters = saved.filters.clone());
                                    do_search(store, results, total, last_page, loading, toast, false);
                                },
                                "{saved.name}"
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn WallpaperGrid(
    items: Vec<Wallpaper>,
    mut store: Signal<Store>,
    mut inspector: Signal<Option<Wallpaper>>,
    toast: Signal<String>,
    progress: Signal<Option<(u64, u64)>>,
    select_mode: bool,
    mut selected: Signal<HashSet<String>>,
) -> Element {
    let fa = store.read().language == "fa";
    if items.is_empty() {
        return rsx! { div { class: "empty", {t(fa, "اینجا هنوز چیزی نیست.", "Nothing here yet.")} } };
    }
    let list = store.read().list_mode;
    rsx! {
        div { class: if list { "list" } else { "grid" },
            for w in items {
                {
                    let w_click = w.clone();
                    let w_set = w.clone();
                    let w_dl = w.clone();
                    let w_fav = w.clone();
                    let is_fav = store.read().is_favorite(&w.id);
                    let is_sel = selected.read().contains(&w.id);
                    let id_sel = w.id.clone();
                    rsx! {
                        div {
                            key: "{w.id}",
                            class: if is_sel { "tile selected" } else { "tile" },
                            onclick: move |_| {
                                if select_mode {
                                    selected.with_mut(|s| {
                                        if !s.remove(&id_sel) { s.insert(id_sel.clone()); }
                                    });
                                } else {
                                    inspector.set(Some(w_click.clone()));
                                }
                            },
                            Thumb { id: w.id.clone(), url: w.thumbs.large.clone() }
                            div { class: "actions",
                                Button {
                                    variant: ButtonVariant::Secondary,
                                    size: ButtonSize::IconSm,
                                    class: "size-8 rounded-lg bg-black/60 text-white hover:bg-black/80 hover:text-white",
                                    title: t(fa, "ست‌کردن", "Set"),
                                    onclick: move |e: MouseEvent| { e.stop_propagation(); set_wallpaper_action(store, w_set.clone(), toast, progress); },
                                    icons::Monitor { class: "size-4" }
                                }
                                Button {
                                    variant: ButtonVariant::Secondary,
                                    size: ButtonSize::IconSm,
                                    class: "size-8 rounded-lg bg-black/60 text-white hover:bg-black/80 hover:text-white",
                                    title: t(fa, "دانلود", "Download"),
                                    onclick: move |e: MouseEvent| { e.stop_propagation(); download_action(store, w_dl.clone(), toast, progress); },
                                    icons::Download { class: "size-4" }
                                }
                                Button {
                                    variant: ButtonVariant::Secondary,
                                    size: ButtonSize::IconSm,
                                    class: "relative size-8 rounded-lg bg-black/60 text-white hover:bg-black/80 hover:text-white",
                                    title: t(fa, "علاقه‌مندی", "Favorite"),
                                    onclick: move |e: MouseEvent| {
                                        e.stop_propagation();
                                        store.with_mut(|s| { s.toggle_favorite(&w_fav); s.save_async(); });
                                    },
                                    icons::Heart { class: if is_fav { "size-4 fill-current text-rose-400" } else { "size-4" } }
                                }
                            }
                            div { class: "meta",
                                b { "{w.resolution}" }
                                span { class: "meta-item", icons::Eye { class: "size-3.5" } " {w.views}" }
                                span { class: "meta-item", icons::Heart { class: "size-3.5" } " {w.favorites}" }
                                Badge { variant: BadgeVariant::Secondary, "{w.purity}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn file_url(path: &std::path::Path) -> String {
    api::data_uri(path).unwrap_or_default()
}

/// Grid thumbnail backed by the bounded on-disk cache: shows the remote
/// thumb immediately, downloads it into the cache in the background, then
/// swaps to the local file so later visits need no network.
#[component]
fn Thumb(id: String, url: String) -> Element {
    let mut src = use_signal(|| {
        api::cached_path_if_present(&id, "thumbs")
            .map(|p| file_url(&p))
            .unwrap_or_else(|| url.clone())
    });
    let alt = id.clone();
    use_future(move || {
        let id = id.clone();
        let url = url.clone();
        async move {
            if api::cached_path_if_present(&id, "thumbs").is_none() {
                let res = tokio::task::spawn_blocking(move || {
                    api::cached_image(&url, &id, "thumbs")
                }).await;
                if let Ok(Ok(path)) = res {
                    src.set(file_url(&path));
                }
            }
        }
    });
    rsx! { img { src: "{src}", loading: "lazy", decoding: "async", alt: "{alt}" } }
}

#[component]
fn Inspector(
    w: Wallpaper,
    mut store: Signal<Store>,
    mut inspector: Signal<Option<Wallpaper>>,
    mut toast: Signal<String>,
    progress: Signal<Option<(u64, u64)>>,
) -> Element {
    let fa = store.read().language == "fa";
    let is_fav = store.read().is_favorite(&w.id);
    let w_set = w.clone();
    let w_dl = w.clone();
    let w_fav = w.clone();
    let w_col = w.clone();
    let size_mb = w.file_size as f64 / 1_048_576.0;
    // Lazy full image: show the thumbnail first; fetch/cache the full-size
    // image only now that the preview is open, then swap it in.
    let mut preview_src = use_signal(|| {
        api::cached_path_if_present(&w.id, "full")
            .map(|p| file_url(&p))
            .unwrap_or_else(|| w.thumbs.large.clone())
    });
    use_future({
        let id = w.id.clone();
        let url = w.path.clone();
        move || {
            let id = id.clone();
            let url = url.clone();
            async move {
                if api::cached_path_if_present(&id, "full").is_none() {
                    let url2 = url.clone();
                    let res = tokio::task::spawn_blocking(move || {
                        api::cached_image(&url2, &id, "full")
                    }).await;
                    match res {
                        Ok(Ok(path)) => preview_src.set(file_url(&path)),
                        _ => preview_src.set(url.clone()),
                    }
                }
            }
        }
    });
    rsx! {
        Dialog {
            DialogContent {
                open: true,
                on_close: move |_| inspector.set(None),
                class: "dialog-panel w-[980px] overflow-y-auto",
                img { class: "preview", src: "{preview_src}", loading: "lazy", decoding: "async", alt: "{w.id}" }
                div { class: "row",
                    Badge { variant: BadgeVariant::Secondary, "{w.resolution}" }
                    Badge { variant: BadgeVariant::Secondary, "{w.ratio}" }
                    Badge { variant: BadgeVariant::Secondary, "{size_mb:.1} MB" }
                    Badge { variant: BadgeVariant::Secondary, icons::Eye { class: "size-3.5" } " {w.views}" }
                    Badge { variant: BadgeVariant::Secondary, icons::Heart { class: "size-3.5" } " {w.favorites}" }
                    Badge { variant: BadgeVariant::Secondary, "{w.category} · {w.purity}" }
                    Badge { variant: BadgeVariant::Secondary, "{w.created_at}" }
                }
                if !w.colors.is_empty() {
                    div { class: "colors",
                        for c in w.colors.clone() {
                            i { style: "background:{c}", title: "{c}" }
                        }
                    }
                }
                if !w.tags.is_empty() {
                    div { class: "tags",
                        for tag in w.tags.clone() {
                            Badge { variant: BadgeVariant::Secondary, "{tag.name}" }
                        }
                    }
                }
                div { class: "row",
                    Button {
                        onclick: move |_| set_wallpaper_action(store, w_set.clone(), toast, progress),
                        icons::Monitor { class: "size-4" }
                        {t(fa, "ست‌کردن والپیپر", "Set wallpaper")}
                    }
                    Button {
                        variant: ButtonVariant::Secondary,
                        onclick: move |_| download_action(store, w_dl.clone(), toast, progress),
                        icons::Download { class: "size-4" }
                        {t(fa, "دانلود", "Download")}
                    }
                    Button {
                        variant: ButtonVariant::Secondary,
                        onclick: move |_| store.with_mut(|s| { s.toggle_favorite(&w_fav); s.save_async(); }),
                        icons::Heart { class: if is_fav { "size-4 fill-current" } else { "size-4" } }
                        if is_fav { {t(fa, "حذف از علاقه‌مندی", "Unfavorite")} }
                        else { {t(fa, "علاقه‌مندی", "Favorite")} }
                    }
                    Button {
                        variant: ButtonVariant::Secondary,
                        onclick: move |_| {
                            store.with_mut(|s| {
                                if s.collections.is_empty() {
                                    s.collections.push(storage::LocalCollection {
                                        name: t(fa, "کالکشن من", "My collection").into(),
                                        wallpapers: vec![],
                                    });
                                }
                                if !s.collections[0].wallpapers.iter().any(|x| x.id == w_col.id) {
                                    s.collections[0].wallpapers.insert(0, w_col.clone());
                                }
                                s.save_async();
                            });
                            toast.set(t(fa, "به کالکشن اضافه شد", "Added to collection").into());
                        },
                        icons::LayoutGrid { class: "size-4" } {t(fa, "افزودن به کالکشن", "Add to collection")}
                    }
                    Button {
                        variant: ButtonVariant::Ghost,
                        onclick: {
                            let url = w.url.clone();
                            move |_| { wallpaper::copy_text(&url); toast.set(t(fa, "لینک کپی شد", "Link copied").into()); }
                        },
                        {t(fa, "کپی لینک", "Copy link")}
                    }
                    Button {
                        variant: ButtonVariant::Ghost,
                        onclick: {
                            let url = w.url.clone();
                            move |_| open_url(&url)
                        },
                        {t(fa, "باز کردن در وال‌هیون", "Open on Wallhaven")}
                    }
                    Button { variant: ButtonVariant::Ghost, onclick: move |_| inspector.set(None), {t(fa, "بستن", "Close")} }
                }
            }
        }
    }
}

#[component]
fn DownloadsView(
    mut store: Signal<Store>,
    inspector: Signal<Option<Wallpaper>>,
    toast: Signal<String>,
    progress: Signal<Option<(u64, u64)>>,
    selected: Signal<HashSet<String>>,
) -> Element {
    let fa = store.read().language == "fa";
    let dir = store.read().download_dir();
    let dir_label = dir.display().to_string();
    rsx! {
        div { class: "row", style: "display:flex;gap:8px;margin-bottom:14px",
            Button {
                variant: ButtonVariant::Secondary, size: ButtonSize::Sm,
                onclick: move |_| wallpaper::open_folder(&dir),
                icons::FolderOpen { class: "size-4" }
                {t(fa, "باز کردن پوشه دانلود", "Open download folder")}
            }
            Badge { variant: BadgeVariant::Secondary, "{dir_label}" }
        }
        WallpaperGrid {
            items: store.read().downloaded.clone(), store, inspector, toast, progress,
            select_mode: false, selected,
        }
    }
}

#[component]
fn CollectionsView(
    mut store: Signal<Store>,
    inspector: Signal<Option<Wallpaper>>,
    mut toast: Signal<String>,
    progress: Signal<Option<(u64, u64)>>,
    selected: Signal<HashSet<String>>,
    mut results: Signal<Vec<Wallpaper>>,
    mut total: Signal<u64>,
    mut last_page: Signal<u32>,
    mut view: Signal<View>,
) -> Element {
    let fa = store.read().language == "fa";
    let mut remote = use_signal(Vec::<api::RemoteCollection>::new);
    rsx! {
        Card { class: "mb-4", CardContent {
            h3 { {t(fa, "کالکشن‌های وال‌هیون", "Wallhaven collections")} }
            p { class: "label", style: "margin:8px 0",
                {t(fa, "با کلید API، کالکشن‌های حسابت را می‌آورد.", "Fetches your account collections with the API key.")}
            }
            Button {
                variant: ButtonVariant::Secondary, size: ButtonSize::Sm,
                onclick: move |_| {
                    let key = store.read().api_key.clone();
                    spawn(async move {
                        let res = tokio::task::spawn_blocking(move || {
                            let user = api::account_username(&key)?;
                            api::remote_collections(&key, &user).map(|c| (user, c))
                        }).await;
                        match res {
                            Ok(Ok((user, cols))) => {
                                store.with_mut(|s| { s.username = user; s.save_async(); });
                                remote.set(cols);
                            }
                            Ok(Err(e)) => toast.set(e),
                            Err(e) => toast.set(e.to_string()),
                        }
                    });
                },
                {t(fa, "آوردن کالکشن‌ها", "Fetch collections")}
            }
            div { class: "chips", style: "margin-top:10px",
                for col in remote() {
                    Button {
                        variant: ButtonVariant::Outline, size: ButtonSize::Sm,
                        onclick: move |_| {
                            let key = store.read().api_key.clone();
                            let user = store.read().username.clone();
                            let id = col.id;
                            spawn(async move {
                                let res = tokio::task::spawn_blocking(move || {
                                    api::remote_collection_wallpapers(&key, &user, id)
                                }).await;
                                match res {
                                    Ok(Ok(resp)) => {
                                        total.set(resp.meta.total);
                                        last_page.set(resp.meta.last_page.max(1));
                                        results.set(resp.data);
                                        view.set(View::Browse);
                                    }
                                    Ok(Err(e)) => toast.set(e),
                                    Err(e) => toast.set(e.to_string()),
                                }
                            });
                        },
                        "{col.label} ({col.count})"
                    }
                }
            }
            }
        }
        for col in store.read().collections.clone() {
            div { style: "margin-bottom:22px",
                h3 { style: "margin-bottom:10px", "{col.name} ({col.wallpapers.len()})" }
                WallpaperGrid {
                    items: col.wallpapers.clone(), store, inspector, toast, progress,
                    select_mode: false, selected,
                }
            }
        }
        if store.read().collections.is_empty() {
            div { class: "empty",
                {t(fa, "کالکشن محلی نداری؛ از صفحه پیش‌نمایش یک والپیپر به کالکشن اضافه کن.",
                      "No local collections yet; add a wallpaper from its preview.")}
            }
        }
    }
}

#[component]
fn LibraryView(mut store: Signal<Store>, mut toast: Signal<String>) -> Element {
    let fa = store.read().language == "fa";
    let dir = store.read().library_dir.clone();
    let images = if dir.trim().is_empty() {
        Vec::new()
    } else {
        wallpaper::scan_images(std::path::Path::new(&dir))
    };
    let entries: Vec<(String, String, String)> = images
        .into_iter()
        .map(|path| {
            let p = std::path::Path::new(&path);
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or(&path).to_string();
            let src = api::data_uri(p).unwrap_or_default();
            (path, name, src)
        })
        .collect();
    rsx! {
        div { class: "settings",
            Card { class: "col-span-full", CardHeader { CardTitle { {t(fa, "کتابخانه محلی", "Local library")} } } CardContent {
                div { class: "field", style: "display:flex;flex-direction:column;gap:6px",
                    Label { {t(fa, "پوشه کتابخانه محلی", "Local library folder")} }
                    Input {
                        value: "{dir}",
                        placeholder: "C:\\Pictures\\Wallpapers",
                        oninput: move |e: FormEvent| store.with_mut(|s| { s.library_dir = e.value(); s.save_async(); }),
                    }
                }
            }
            }
            if entries.is_empty() {
                div { class: "empty", style: "grid-column:1/-1",
                    {t(fa, "عکسی در این پوشه پیدا نشد؛ یک پوشه شامل JPG/PNG/WebP/BMP/GIF انتخاب کن.", "No images found in this folder; choose a folder with JPG/PNG/WebP/BMP/GIF files.")}
                }
            } else {
                div { class: "grid", style: "grid-column:1/-1",
                    for (path, name, src) in entries {
                        {
                            let p_set = path;
                            rsx! {
                                div { class: "tile",
                                    key: "{p_set}",
                                    img { loading: "lazy", decoding: "async", src: "{src}", alt: "{name}" }
                                    div { class: "actions",
                                        Button {
                                            variant: ButtonVariant::Secondary,
                                            size: ButtonSize::IconSm,
                                            class: "size-8 rounded-lg bg-black/60 text-white hover:bg-black/80 hover:text-white",
                                            title: t(fa, "ست‌کردن", "Set"),
                                            onclick: move |_| {
                                                let monitor = store.read().target_monitor;
                                                let style = store.read().wallpaper_style;
                                                let m = if monitor < 0 { None } else { Some(monitor as usize) };
                                                match wallpaper::set_wallpaper_monitor(
                                                    std::path::Path::new(&p_set), fa, m, style) {
                                                    Ok(()) => toast.set(t(fa, "والپیپر ست شد", "Wallpaper set").into()),
                                                    Err(e) => toast.set(e),
                                                }
                                            },
                                            icons::Monitor { class: "size-4" }
                                        }
                                    }
                                    div { class: "meta", b { "{name}" } }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn SettingsView(mut store: Signal<Store>, mut toast: Signal<String>) -> Element {
    let fa = store.read().language == "fa";
    let s = store.read().clone();
    let (mw, mh, monitors) = wallpaper::monitor_info();
    let monitor_label = if s.target_monitor < 0 {
        t(fa, "همه مانیتورها", "All monitors").to_string()
    } else {
        format!("{} {}", t(fa, "مانیتور", "Monitor"), s.target_monitor + 1)
    };
    let fits: [(i32, &str, &str); 6] = [
        (0, "پر کردن", "Fill"), (1, "جا دادن", "Fit"), (2, "کشیدن", "Stretch"),
        (3, "وسط", "Center"), (4, "کاشی", "Tile"), (5, "سراسری", "Span"),
    ];
    let fit_label = fits.iter()
        .find(|(i, _, _)| *i == s.wallpaper_style)
        .map(|(_, fa_l, en_l)| t(fa, fa_l, en_l).to_string())
        .unwrap_or_else(|| t(fa, "پر کردن", "Fill").to_string());
    let cards: [(i32, &str, &str); 3] = [
        (0, "کوچک", "Small"), (1, "متوسط", "Medium"), (2, "بزرگ", "Large"),
    ];
    let card_label = cards.iter()
        .find(|(i, _, _)| *i == s.card_size)
        .map(|(_, fa_l, en_l)| t(fa, fa_l, en_l).to_string())
        .unwrap_or_else(|| t(fa, "متوسط", "Medium").to_string());
    let sources: [(&str, &str, &str); 3] = [
        ("favorites", "علاقه‌مندی‌ها", "Favorites"),
        ("history", "تاریخچه", "History"),
        ("downloaded", "دانلودشده‌ها", "Downloaded"),
    ];
    let source_label = sources.iter()
        .find(|(v, _, _)| *v == s.rotation_source)
        .map(|(_, fa_l, en_l)| t(fa, fa_l, en_l).to_string())
        .unwrap_or_else(|| t(fa, "علاقه‌مندی‌ها", "Favorites").to_string());
    rsx! {
        div { class: "settings",
            Card { CardHeader { CardTitle { {t(fa, "حساب وال‌هیون", "Wallhaven account")} } } CardContent {
                div { class: "field", style: "display:flex;flex-direction:column;gap:6px",
                    Label { {t(fa, "کلید API (اختیاری؛ برای NSFW و کالکشن‌ها)", "API key (optional; NSFW & collections)")} }
                    Input {
                        r#type: InputType::Password,
                        value: "{s.api_key}",
                        oninput: move |e: FormEvent| store.with_mut(|st| { st.api_key = e.value(); st.save_async(); }),
                    }
                }
                if !s.username.is_empty() {
                    p { class: "label", style: "margin-top:8px", "@{s.username}" }
                }
                Separator { class: "my-4" }
                div { class: "field", style: "display:flex;flex-direction:column;gap:6px",
                    Label { {t(fa, "پوشه دانلود (خالی = Pictures/Wallina)", "Download folder (empty = Pictures/Wallina)")} }
                    Input {
                        value: "{s.download_dir}",
                        oninput: move |e: FormEvent| store.with_mut(|st| { st.download_dir = e.value(); st.save_async(); }),
                    }
                }
            }
            }
            Card { CardHeader { CardTitle { {t(fa, "نمایشگر و حالت والپیپر", "Display & fit mode")} } } CardContent {
                p { class: "label", {format!("{mw}×{mh} · {monitors} {}", t(fa, "مانیتور", "monitor(s)"))} }
                div { class: "setting-row",
                    Label { {t(fa, "مانیتور هدف", "Target monitor")} }
                    Select {
                        key: "{monitor_label}",
                        class: "w-[170px]",
                        default_value: "{monitor_label}",
                        on_change: move |v: Option<String>| {
                            if let Some(label) = v {
                                let index = if label == t(fa, "همه مانیتورها", "All monitors") {
                                    -1
                                } else {
                                    label.split_whitespace().last()
                                        .and_then(|n| n.parse::<i32>().ok())
                                        .map(|n| n - 1)
                                        .unwrap_or(-1)
                                };
                                store.with_mut(|st| { st.target_monitor = index; st.save_async(); });
                            }
                        },
                        SelectTrigger { SelectValue { placeholder: t(fa, "مانیتور هدف", "Target monitor") } }
                        SelectContent {
                            SelectGroup {
                                SelectOption { value: t(fa, "همه مانیتورها", "All monitors").to_string(), {t(fa, "همه مانیتورها", "All monitors")} }
                                for i in 0..monitors {
                                    SelectOption {
                                        value: format!("{} {}", t(fa, "مانیتور", "Monitor"), i + 1),
                                        {format!("{} {}", t(fa, "مانیتور", "Monitor"), i + 1)}
                                    }
                                }
                            }
                        }
                    }
                }
                div { class: "setting-row",
                    Label { {t(fa, "حالت جاگیری", "Fit mode")} }
                    Select {
                        key: "{fit_label}",
                        class: "w-[140px]",
                        default_value: "{fit_label}",
                        on_change: move |v: Option<String>| {
                            if let Some(label) = v {
                                let raw = fits.iter()
                                    .find(|(_, fa_l, en_l)| label.as_str() == t(fa, fa_l, en_l))
                                    .map(|(i, _, _)| *i)
                                    .unwrap_or(0);
                                store.with_mut(|st| { st.wallpaper_style = raw; st.save_async(); });
                            }
                        },
                        SelectTrigger { SelectValue { placeholder: t(fa, "حالت جاگیری", "Fit mode") } }
                        SelectContent {
                            SelectGroup {
                                for (_, fa_l, en_l) in fits {
                                    SelectOption { value: t(fa, fa_l, en_l).to_string(), {t(fa, fa_l, en_l)} }
                                }
                            }
                        }
                    }
                }
                div { class: "setting-row",
                    Label { {t(fa, "نمایش لیستی", "List view")} }
                    Switch { checked: s.list_mode, on_checked: move |on: bool| store.with_mut(|st| { st.list_mode = on; st.save_async(); }) }
                }
                div { class: "setting-row",
                    Label { {t(fa, "اندازه کارت", "Card size")} }
                    Select {
                        key: "{card_label}",
                        class: "w-[120px]",
                        default_value: "{card_label}",
                        on_change: move |v: Option<String>| {
                            if let Some(label) = v {
                                let raw = cards.iter()
                                    .find(|(_, fa_l, en_l)| label.as_str() == t(fa, fa_l, en_l))
                                    .map(|(i, _, _)| *i)
                                    .unwrap_or(1);
                                store.with_mut(|st| { st.card_size = raw; st.save_async(); });
                            }
                        },
                        SelectTrigger { SelectValue { placeholder: t(fa, "اندازه کارت", "Card size") } }
                        SelectContent {
                            SelectGroup {
                                for (_, fa_l, en_l) in cards {
                                    SelectOption { value: t(fa, fa_l, en_l).to_string(), {t(fa, fa_l, en_l)} }
                                }
                            }
                        }
                    }
                }
                div { class: "setting-row",
                    Label { {t(fa, "اندازه فونت", "Font size")} }
                    Input {
                        r#type: InputType::Number,
                        class: "w-[90px]",
                        value: "{s.font_size}",
                        oninput: move |e: FormEvent| {
                            if let Ok(v) = e.value().parse::<u32>() {
                                if (10..=20).contains(&v) {
                                    store.with_mut(|st| { st.font_size = v; st.save_async(); });
                                }
                            }
                        },
                    }
                }
            }
            }
            Card { CardHeader { CardTitle { {t(fa, "چرخش خودکار", "Auto-rotation")} } } CardContent {
                div { class: "setting-row",
                    Label { {t(fa, "فعال", "Enabled")} }
                    Switch { checked: s.auto_rotate, on_checked: move |on: bool| store.with_mut(|st| { st.auto_rotate = on; st.save_async(); }) }
                }
                div { class: "setting-row",
                    Label { {t(fa, "هر چند ساعت", "Every (hours)")} }
                    Input {
                        r#type: InputType::Number,
                        class: "w-[90px]",
                        value: "{s.rotate_hours}",
                        oninput: move |e: FormEvent| {
                            if let Ok(v) = e.value().parse::<u32>() {
                                if (1..=168).contains(&v) {
                                    store.with_mut(|st| { st.rotate_hours = v; st.save_async(); });
                                }
                            }
                        },
                    }
                }
                div { class: "setting-row",
                    Label { {t(fa, "منبع", "Source")} }
                    Select {
                        key: "{source_label}",
                        class: "w-[150px]",
                        default_value: "{source_label}",
                        on_change: move |v: Option<String>| {
                            if let Some(label) = v {
                                let raw = sources.iter()
                                    .find(|(_, fa_l, en_l)| label.as_str() == t(fa, fa_l, en_l))
                                    .map(|(val, _, _)| (*val).to_string())
                                    .unwrap_or_else(|| "favorites".to_string());
                                store.with_mut(|st| { st.rotation_source = raw; st.save_async(); });
                            }
                        },
                        SelectTrigger { SelectValue { placeholder: t(fa, "منبع", "Source") } }
                        SelectContent {
                            SelectGroup {
                                for (_, fa_l, en_l) in sources {
                                    SelectOption { value: t(fa, fa_l, en_l).to_string(), {t(fa, fa_l, en_l)} }
                                }
                            }
                        }
                    }
                }
                div { class: "setting-row",
                    Label { {t(fa, "از ساعت / تا ساعت", "From hour / to hour")} }
                    span { style: "display:flex;gap:6px",
                        Input {
                            r#type: InputType::Number,
                            class: "w-[70px]",
                            value: "{s.rotate_from}",
                            oninput: move |e: FormEvent| {
                                if let Ok(v) = e.value().parse::<u32>() {
                                    if v <= 23 {
                                        store.with_mut(|st| { st.rotate_from = v; st.save_async(); });
                                    }
                                }
                            },
                        }
                        Input {
                            r#type: InputType::Number,
                            class: "w-[70px]",
                            value: "{s.rotate_to}",
                            oninput: move |e: FormEvent| {
                                if let Ok(v) = e.value().parse::<u32>() {
                                    if (1..=24).contains(&v) {
                                        store.with_mut(|st| { st.rotate_to = v; st.save_async(); });
                                    }
                                }
                            },
                        }
                    }
                }
                div { class: "setting-row",
                    Label { {t(fa, "مکث روی باتری", "Pause on battery")} }
                    Switch { checked: s.pause_on_battery, on_checked: move |on: bool| store.with_mut(|st| { st.pause_on_battery = on; st.save_async(); }) }
                }
            }
            }
            Card { CardHeader { CardTitle { {t(fa, "سیستم", "System")} } } CardContent {
                div { class: "setting-row",
                    Label { {t(fa, "بستن به سینی سیستم", "Close to tray")} }
                    Switch { checked: s.close_to_tray, on_checked: move |on: bool| store.with_mut(|st| { st.close_to_tray = on; st.save_async(); }) }
                }
                div { class: "setting-row",
                    Label { {t(fa, "شروع خودکار بی‌صدا هنگام ورود به سیستم", "Silent autostart at login")} }
                    Switch {
                        checked: s.autostart,
                        on_checked: move |on: bool| {
                            match wallpaper::set_autostart(on) {
                                Ok(()) => store.with_mut(|st| { st.autostart = on; st.save_async(); }),
                                Err(err) => toast.set(err),
                            }
                        },
                    }
                }
                div { class: "setting-row",
                    Label { {t(fa, "حالت آفلاین (نتایج آخر)", "Offline mode (last results)")} }
                    Switch { checked: s.offline, on_checked: move |on: bool| store.with_mut(|st| { st.offline = on; st.save_async(); }) }
                }
                div { class: "setting-row",
                    Label { {t(fa, "سقف کش (مگابایت)", "Cache limit (MB)")} }
                    Input {
                        r#type: InputType::Number,
                        class: "w-[110px]",
                        value: "{s.cache_limit_mb}",
                        oninput: move |e: FormEvent| {
                            if let Ok(v) = e.value().parse::<u64>() {
                                if (64..=16384).contains(&v) {
                                    store.with_mut(|st| { st.cache_limit_mb = v; st.save_async(); });
                                }
                            }
                        },
                    }
                }
            }
            }
            Card { class: "col-span-full", CardHeader { CardTitle { {t(fa, "تم", "Theme")} } } CardContent {
                div { class: "themes",
                    for (i, th) in theme::THEMES.iter().enumerate() {
                        Button {
                            variant: if s.theme == i { ButtonVariant::Default } else { ButtonVariant::Outline },
                            class: "h-auto w-full flex-col items-start gap-2 p-3",
                            onclick: move |_| store.with_mut(|st| {
                                st.theme = i;
                                st.save_async();
                            }),
                            span { class: "block size-6 rounded-lg border", style: "background:{th.accent}" }
                            {if fa { th.name_fa } else { th.name_en }}
                        }
                    }
                }
            }
            }
        }
    }
}

#[component]
fn AboutView(
    store: Signal<Store>,
    mut toast: Signal<String>,
    mut update_info: Signal<Option<update::UpdateStatus>>,
    mut progress: Signal<Option<(u64, u64)>>,
) -> Element {
    let fa = store.read().language == "fa";
    let version = update::current_version();
    rsx! {
        div { class: "settings",
            Card { CardHeader { CardTitle { "Wallina" } } CardContent {
                p { class: "label", style: "line-height:1.9",
                    {t(fa, "نسخه", "Version")} " {version}"
                    br {}
                    {t(fa, "اپ دسکتاپ والپیپر از وال‌هیون؛ ساخته‌شده با Rust و Dioxus.",
                          "Desktop wallpaper app for Wallhaven; built with Rust and Dioxus.")}
                }
                div { class: "row", style: "display:flex;gap:8px;margin-top:14px;flex-wrap:wrap",
                    Button {
                        variant: ButtonVariant::Secondary, size: ButtonSize::Sm,
                        onclick: move |_| open_url("https://jnjal.github.io"),
                        icons::Globe { class: "size-4" }
                        {t(fa, "سایت", "Website")}
                    }
                    Button {
                        variant: ButtonVariant::Secondary, size: ButtonSize::Sm,
                        onclick: move |_| open_url("https://github.com/jnjal/wallina"),
                        "GitHub"
                    }
                    Button {
                        variant: ButtonVariant::Secondary, size: ButtonSize::Sm,
                        onclick: move |_| open_url("https://github.com/jnjal/wallina/releases"),
                        {t(fa, "یادداشت‌های انتشار", "Release notes")}
                    }
                    Button {
                        variant: ButtonVariant::Secondary, size: ButtonSize::Sm,
                        onclick: move |_| open_url("https://github.com/jnjal/wallina/issues/new"),
                        {t(fa, "گزارش باگ / پیشنهاد", "Report bug / suggestion")}
                    }
                }
            }
            }
            Card { CardHeader { CardTitle { {t(fa, "به‌روزرسانی", "Update")} } } CardContent {
                p { class: "label", style: "line-height:1.9",
                    {t(fa, "اول بررسی می‌کند و می‌پرسد؛ دانلود فقط با دستور خودت.",
                          "Checks and asks first; downloads only on your command.")}
                }
                div { style: "margin-top:12px;display:flex;gap:8px;flex-wrap:wrap",
                    Button {
                        size: ButtonSize::Sm,
                        onclick: move |_| {
                            toast.set(t(fa, "در حال بررسی…", "Checking…").into());
                            spawn(async move {
                                let res = tokio::task::spawn_blocking(update::check).await;
                                match res {
                                    Ok(Ok(status)) => {
                                        match &status {
                                            update::UpdateStatus::UpToDate =>
                                                toast.set(t(fa, "به‌روزی", "Up to date").into()),
                                            update::UpdateStatus::Available { version, .. } =>
                                                toast.set(format!("{} {version}",
                                                    t(fa, "نسخه تازه هست:", "New version:"))),
                                            update::UpdateStatus::NoInstaller { version } =>
                                                toast.set(format!("{version}: {}",
                                                    t(fa, "اینستالری در ریلیز نیست", "no installer in release"))),
                                        }
                                        update_info.set(Some(status));
                                    }
                                    Ok(Err(e)) => toast.set(e),
                                    Err(e) => toast.set(e.to_string()),
                                }
                            });
                        },
                        {t(fa, "بررسی به‌روزرسانی", "Check for updates")}
                    }
                    if let Some(update::UpdateStatus::Available { version, installer_url, installer_name }) = update_info() {
                        Button {
                            size: ButtonSize::Sm,
                            onclick: move |_| {
                                let url = installer_url.clone();
                                let name = installer_name.clone();
                                progress.set(Some((0, 0)));
                                spawn(async move {
                                    let (tx, rx) = std::sync::mpsc::channel::<UpdateMsg>();
                                    std::thread::spawn(move || {
                                        let tx_progress = tx.clone();
                                        let res = update::download_installer(&url, &name, move |done, total| {
                                            let _ = tx_progress.send(UpdateMsg::Progress(done, total));
                                        });
                                        let _ = tx.send(UpdateMsg::Done(res));
                                    });
                                    let mut final_res = None;
                                    while final_res.is_none() {
                                        while let Ok(msg) = rx.try_recv() {
                                            match msg {
                                                UpdateMsg::Progress(done, total) => progress.set(Some((done, total))),
                                                UpdateMsg::Done(res) => final_res = Some(res),
                                            }
                                        }
                                        if final_res.is_none() {
                                            tokio::time::sleep(std::time::Duration::from_millis(120)).await;
                                        }
                                    }
                                    progress.set(None);
                                    match final_res.unwrap() {
                                        Ok(path) => match update::launch_installer(&path) {
                                            Ok(_) => toast.set(t(fa, "اینستالر باز شد", "Installer launched").into()),
                                            Err(e) => toast.set(e),
                                        },
                                        Err(e) => toast.set(e),
                                    }
                                });
                            },
                            {t(fa, "دانلود و نصب", "Download & install")} " {version}"
                        }
                    }
                }
            }
        }
    }
}
}
