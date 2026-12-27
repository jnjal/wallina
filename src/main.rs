//! Wallina 0.3.0 — Dioxus + Rust/UI (shadcn-style) rewrite.
//! All 0.2.6 features preserved: Wallhaven search/filters, favorites,
//! history, downloaded section, collections, local library, per-monitor
//! set + fit modes, auto-rotation, tray + silent autostart, 10 themes,
//! fa/en + RTL, ask-first updates, NSIS installer (see installer/).

mod api;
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

const CSS: &str = include_str!("../assets/style.css");

fn main() {
    let silent = std::env::args().any(|a| a == "--tray");
    let store = Store::load();
    api::prune_cache(store.cache_limit_mb * 1024 * 1024);
    #[cfg(windows)]
    tray::start();
    let mut cfg = dioxus::desktop::Config::new().with_window(
        dioxus::desktop::WindowBuilder::new()
            .with_title("Wallina")
            .with_inner_size(dioxus::desktop::tao::dpi::LogicalSize::new(1280.0, 820.0))
            .with_visible(!silent),
    );
    if store.close_to_tray {
        cfg = cfg.with_close_behaviour(dioxus::desktop::WindowCloseBehaviour::LastWindowHides);
    }
    dioxus::LaunchBuilder::desktop().with_cfg(cfg).launch(App);
}

#[cfg(windows)]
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
        std::thread::spawn(|| {
            use muda::{Menu, MenuEvent, MenuItem};
            use tray_icon::{Icon, TrayIconBuilder};
            let menu = Menu::new();
            let show = MenuItem::new("Show Wallina", true, None);
            let quit = MenuItem::new("Quit", true, None);
            let show_id = show.id().clone();
            let quit_id = quit.id().clone();
            let _ = menu.append_items(&[&show, &quit]);
            // Simple amber-on-navy 32x32 icon generated in code.
            let mut rgba = vec![0u8; 32 * 32 * 4];
            for y in 0..32 {
                for x in 0..32 {
                    let i = (y * 32 + x) * 4;
                    let mountain = y > 26 - (x.min(31 - x) / 2);
                    let (r, g, b) = if mountain { (255, 200, 61) } else { (13, 23, 42) };
                    rgba[i] = r; rgba[i + 1] = g; rgba[i + 2] = b; rgba[i + 3] = 255;
                }
            }
            let icon = Icon::from_rgba(rgba, 32, 32).ok();
            let mut builder = TrayIconBuilder::new()
                .with_menu(Box::new(menu))
                .with_tooltip("Wallina");
            if let Some(icon) = icon { builder = builder.with_icon(icon); }
            let _tray = builder.build();
            let events = MenuEvent::receiver();
            while let Ok(ev) = events.recv() {
                let msg = if ev.id == show_id {
                    Some(TrayEvent::Show)
                } else if ev.id == quit_id {
                    Some(TrayEvent::Quit)
                } else {
                    None
                };
                if let Some(msg) = msg {
                    if let Some(tx) = TX.get().and_then(|t| t.lock().ok()) {
                        let _ = tx.send(msg);
                    }
                }
            }
        });
    }
}

fn t<'a>(fa: bool, fa_s: &'a str, en_s: &'a str) -> &'a str { if fa { fa_s } else { en_s } }

fn open_url(url: &str) {
    #[cfg(windows)]
    { let _ = std::process::Command::new("cmd").args(["/C", "start", "", url]).spawn(); }
    #[cfg(target_os = "macos")]
    { let _ = std::process::Command::new("open").arg(url).spawn(); }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    { let _ = std::process::Command::new("xdg-open").arg(url).spawn(); }
}

#[derive(Clone, Copy, PartialEq)]
enum View { Browse, Favorites, History, Downloads, Collections, Library, Settings, About }

#[component]
fn App() -> Element {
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
        palette.css_vars(&store.read().custom_accent),
        store.read().font_size + 1,
        [210, 260, 330][store.read().card_size.clamp(0, 2) as usize]
    );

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

    // Tray events + auto-rotation ticker.
    use_future(move || async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            #[cfg(windows)]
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

    let nav: [(View, &str, &str); 8] = [
        (View::Browse, "🔍 جست‌وجو", "🔍 Browse"),
        (View::Favorites, "❤️ علاقه‌مندی‌ها", "❤️ Favorites"),
        (View::History, "🕘 تاریخچه", "🕘 History"),
        (View::Downloads, "⬇️ دانلودشده‌ها", "⬇️ Downloaded"),
        (View::Collections, "🗂️ کالکشن‌ها", "🗂️ Collections"),
        (View::Library, "📁 کتابخانه محلی", "📁 Local library"),
        (View::Settings, "⚙️ تنظیمات", "⚙️ Settings"),
        (View::About, "ℹ️ درباره", "ℹ️ About"),
    ];

    rsx! {
        style { dangerous_inner_html: CSS }
        div {
            class: "app",
            dir: if fa { "rtl" } else { "ltr" },
            style: "{vars}",
            tabindex: "0",
            onkeydown: move |e| {
                match e.key().to_string().as_str() {
                    "Escape" => inspector.set(None),
                    "r" | "R" => do_search(store, results, total, last_page, loading, toast, false),
                    "1" => view.set(View::Browse),
                    "2" => view.set(View::Favorites),
                    "3" => view.set(View::History),
                    "4" => view.set(View::Downloads),
                    "5" => view.set(View::Settings),
                    _ => {}
                }
            },
            aside { class: "sidebar",
                div { class: "logo", "Wall", span { "ina" } }
                for (v, fa_label, en_label) in nav {
                    button {
                        class: if view() == v { "nav-item active" } else { "nav-item" },
                        onclick: move |_| view.set(v),
                        {t(fa, fa_label, en_label)}
                    }
                }
                div { class: "spacer" }
                div { class: "hint",
                    {t(fa, "میان‌برها: ۱ تا ۵ بخش‌ها، R تازه‌سازی، Esc بستن",
                          "Shortcuts: 1–5 sections, R refresh, Esc close")}
                }
                button {
                    class: "btn secondary sm",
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
                        span { class: "badge", "{total()} " {t(fa, "نتیجه", "results")} }
                        button {
                            class: "btn secondary sm",
                            onclick: move |_| {
                                let on = !select_mode();
                                select_mode.set(on);
                                if !on { selected.set(HashSet::new()); }
                            },
                            {t(fa, "انتخاب چندتایی", "Multi-select")}
                        }
                        if select_mode() && !selected.read().is_empty() {
                            button {
                                class: "btn sm",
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
                            WallpaperGrid {
                                items: results(), store, inspector, toast, progress,
                                select_mode: select_mode(), selected,
                            }
                            if loading() {
                                div { class: "empty", {t(fa, "در حال بارگذاری…", "Loading…")} }
                            } else if results.read().is_empty() {
                                div { class: "empty", {t(fa, "نتیجه‌ای نیست؛ فیلترها را عوض کن.", "No results; try different filters.")} }
                            } else if store.read().filters.page < last_page() {
                                div { class: "center-row",
                                    button {
                                        class: "btn secondary",
                                        onclick: move |_| do_search(store, results, total, last_page, loading, toast, true),
                                        {t(fa, "بارگذاری بیشتر", "Load more")}
                                    }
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
                    div { class: "progress",
                        div { style: {format!("width:{}%", if all > 0 { done * 100 / all.max(1) } else { 0 })} }
                    }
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
                    if s.theme_sync {
                        if let Some(c) = w.colors.first() {
                            if let Some((idx, accent)) = theme::nearest_for_color(c, s.theme) {
                                s.theme = idx;
                                s.custom_accent = accent;
                            }
                        }
                    }
                    s.save_async();
                });
                toast.set(t(fa, "والپیپر ست شد ✓", "Wallpaper set ✓").into());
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
        let res = tokio::task::spawn_blocking(move || {
            use std::sync::atomic::AtomicBool;
            use std::sync::Arc;
            if dest.exists() { return Ok::<_, String>(dest); }
            let pause = Arc::new(AtomicBool::new(false));
            let cancel = Arc::new(AtomicBool::new(false));
            let initial = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
            let mut out: Option<Result<(), String>> = None;
            api::stream_download(&url, &dest, initial, pause, cancel, |ev| match ev {
                api::DlEvent::Done => out = Some(Ok(())),
                api::DlEvent::Failed(e) => out = Some(Err(e)),
                api::DlEvent::Canceled => out = Some(Err("canceled".into())),
                _ => {}
            });
            out.unwrap_or_else(|| Err("download failed".into())).map(|_| dest)
        }).await;
        progress.set(None);
        match res {
            Ok(Ok(_)) => {
                store.with_mut(|s| { s.push_downloaded(&w); s.save_async(); });
                toast.set(t(fa, "دانلود شد ✓", "Downloaded ✓").into());
            }
            Ok(Err(e)) => toast.set(e),
            Err(e) => toast.set(e.to_string()),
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
    let search = move |_| do_search(store, results, total, last_page, loading, toast, false);
    rsx! {
        div { class: "filters",
            div { class: "field grow",
                span { class: "label", {t(fa, "جست‌وجو", "Search")} }
                input {
                    class: "input",
                    value: "{f.query}",
                    placeholder: t(fa, "مثلاً: nature mountain", "e.g. nature mountain"),
                    oninput: move |e| store.with_mut(|s| s.filters.query = e.value()),
                    onkeydown: move |e| {
                        if e.key().to_string() == "Enter" {
                            do_search(store, results, total, last_page, loading, toast, false);
                        }
                    },
                }
            }
            div { class: "field",
                span { class: "label", {t(fa, "حذف تگ", "Exclude tags")} }
                input {
                    class: "input", value: "{f.exclude_tags}", placeholder: "dog, bird",
                    oninput: move |e| store.with_mut(|s| s.filters.exclude_tags = e.value()),
                }
            }
            div { class: "field",
                span { class: "label", {t(fa, "دسته‌ها", "Categories")} }
                div { class: "chips",
                    for (label, on, key) in [
                        (t(fa, "عمومی", "General"), f.general, "general"),
                        (t(fa, "انیمه", "Anime"), f.anime, "anime"),
                        (t(fa, "آدم‌ها", "People"), f.people, "people"),
                    ] {
                        button {
                            class: if on { "chip on" } else { "chip" },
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
                span { class: "label", "Purity" }
                div { class: "chips",
                    for (label, on, key) in [
                        ("SFW", f.sfw, "sfw"), ("Sketchy", f.sketchy, "sketchy"), ("NSFW", f.nsfw, "nsfw"),
                    ] {
                        button {
                            class: if on { "chip on" } else { "chip" },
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
                span { class: "label", {t(fa, "مرتب‌سازی", "Sorting")} }
                select {
                    class: "select", value: "{f.sorting}",
                    onchange: move |e| store.with_mut(|s| s.filters.sorting = e.value()),
                    for (val, fa_l, en_l) in filters::SORTINGS {
                        option { value: "{val}", {t(fa, fa_l, en_l)} }
                    }
                }
            }
            if f.sorting == "toplist" {
                div { class: "field",
                    span { class: "label", {t(fa, "بازه برترین‌ها", "Top range")} }
                    select {
                        class: "select", value: "{f.top_range}",
                        onchange: move |e| store.with_mut(|s| s.filters.top_range = e.value()),
                        for (val, fa_l, en_l) in filters::TOP_RANGES {
                            option { value: "{val}", {t(fa, fa_l, en_l)} }
                        }
                    }
                }
            }
            div { class: "field",
                span { class: "label", {t(fa, "حداقل رزولوشن", "At least")} }
                select {
                    class: "select", value: "{f.atleast}",
                    onchange: move |e| store.with_mut(|s| s.filters.atleast = e.value()),
                    for r in filters::RESOLUTIONS {
                        option { value: "{r}", {if r.is_empty() { t(fa, "هر اندازه", "Any") } else { r }} }
                    }
                }
            }
            div { class: "field",
                span { class: "label", {t(fa, "نسبت تصویر", "Ratio")} }
                select {
                    class: "select", value: "{f.ratios}",
                    onchange: move |e| store.with_mut(|s| s.filters.ratios = e.value()),
                    for r in filters::RATIOS {
                        option { value: "{r}", {if r.is_empty() { t(fa, "همه", "All") } else { r }} }
                    }
                }
            }
            div { class: "field",
                span { class: "label", {t(fa, "رنگ", "Color")} }
                div { class: "swatches",
                    for c in filters::COLORS {
                        button {
                            class: if f.color == *c { "swatch on" } else { "swatch" },
                            style: if c.is_empty() { "background:linear-gradient(45deg,#f00,#0f0,#00f)".to_string() }
                                   else { format!("background:#{c}") },
                            title: "{c}",
                            onclick: move |_| store.with_mut(|s| s.filters.color = c.to_string()),
                        }
                    }
                }
            }
            button { class: "btn", disabled: loading(), onclick: search,
                if loading() { {t(fa, "صبر کن…", "Wait…")} } else { {t(fa, "جست‌وجو", "Search")} }
            }
            button {
                class: "btn secondary",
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
                    span { class: "label", {t(fa, "جست‌وجوهای ذخیره‌شده", "Saved searches")} }
                    div { class: "chips",
                        for saved in store.read().saved_searches.clone() {
                            button {
                                class: "chip",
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
                            img { src: "{w.thumbs.large}", loading: "lazy", alt: "{w.id}" }
                            div { class: "actions",
                                button {
                                    class: "icon-btn", title: t(fa, "ست‌کردن", "Set"),
                                    onclick: move |e| { e.stop_propagation(); set_wallpaper_action(store, w_set.clone(), toast, progress); },
                                    "🖥️"
                                }
                                button {
                                    class: "icon-btn", title: t(fa, "دانلود", "Download"),
                                    onclick: move |e| { e.stop_propagation(); download_action(store, w_dl.clone(), toast, progress); },
                                    "⬇️"
                                }
                                button {
                                    class: if is_fav { "icon-btn fav" } else { "icon-btn" },
                                    title: t(fa, "علاقه‌مندی", "Favorite"),
                                    onclick: move |e| {
                                        e.stop_propagation();
                                        store.with_mut(|s| { s.toggle_favorite(&w_fav); s.save_async(); });
                                    },
                                    if is_fav { "❤️" } else { "🤍" }
                                }
                            }
                            div { class: "meta",
                                b { "{w.resolution}" }
                                span { "👁 {w.views}" }
                                span { "❤️ {w.favorites}" }
                                span { class: "badge", "{w.purity}" }
                            }
                        }
                    }
                }
            }
        }
    }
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
    rsx! {
        div { class: "overlay", onclick: move |_| inspector.set(None),
            div { class: "dialog", onclick: move |e| e.stop_propagation(),
                img { class: "preview", src: "{w.path}", alt: "{w.id}" }
                div { class: "row",
                    span { class: "badge accent", "{w.resolution}" }
                    span { class: "badge", "{w.ratio}" }
                    span { class: "badge", "{size_mb:.1} MB" }
                    span { class: "badge", "👁 {w.views}" }
                    span { class: "badge", "❤️ {w.favorites}" }
                    span { class: "badge", "{w.category} · {w.purity}" }
                    span { class: "badge", "{w.created_at}" }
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
                            span { class: "badge", "{tag.name}" }
                        }
                    }
                }
                div { class: "row",
                    button {
                        class: "btn",
                        onclick: move |_| set_wallpaper_action(store, w_set.clone(), toast, progress),
                        {t(fa, "🖥️ ست‌کردن والپیپر", "🖥️ Set wallpaper")}
                    }
                    button {
                        class: "btn secondary",
                        onclick: move |_| download_action(store, w_dl.clone(), toast, progress),
                        {t(fa, "⬇️ دانلود", "⬇️ Download")}
                    }
                    button {
                        class: "btn secondary",
                        onclick: move |_| store.with_mut(|s| { s.toggle_favorite(&w_fav); s.save_async(); }),
                        if is_fav { {t(fa, "❤️ حذف از علاقه‌مندی", "❤️ Unfavorite")} }
                        else { {t(fa, "🤍 علاقه‌مندی", "🤍 Favorite")} }
                    }
                    button {
                        class: "btn secondary",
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
                            toast.set(t(fa, "به کالکشن اضافه شد ✓", "Added to collection ✓").into());
                        },
                        {t(fa, "🗂️ افزودن به کالکشن", "🗂️ Add to collection")}
                    }
                    button {
                        class: "btn ghost",
                        onclick: {
                            let url = w.url.clone();
                            move |_| { wallpaper::copy_text(&url); toast.set(t(fa, "لینک کپی شد ✓", "Link copied ✓").into()); }
                        },
                        {t(fa, "کپی لینک", "Copy link")}
                    }
                    button {
                        class: "btn ghost",
                        onclick: {
                            let url = w.url.clone();
                            move |_| open_url(&url)
                        },
                        {t(fa, "باز کردن در وال‌هیون", "Open on Wallhaven")}
                    }
                    button { class: "btn ghost", onclick: move |_| inspector.set(None), {t(fa, "بستن", "Close")} }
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
    rsx! {
        div { class: "row", style: "display:flex;gap:8px;margin-bottom:14px",
            button {
                class: "btn secondary sm",
                onclick: move |_| wallpaper::open_folder(&dir),
                {t(fa, "📂 باز کردن پوشه دانلود", "📂 Open download folder")}
            }
            span { class: "badge", "{dir.display()}" }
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
        div { class: "card", style: "margin-bottom:16px",
            h3 { {t(fa, "کالکشن‌های وال‌هیون", "Wallhaven collections")} }
            p { class: "label", style: "margin:8px 0",
                {t(fa, "با کلید API، کالکشن‌های حسابت را می‌آورد.", "Fetches your account collections with the API key.")}
            }
            button {
                class: "btn secondary sm",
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
                    button {
                        class: "chip",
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
    rsx! {
        div { class: "filters",
            div { class: "field grow",
                span { class: "label", {t(fa, "پوشه کتابخانه محلی", "Local library folder")} }
                input {
                    class: "input", value: "{dir}",
                    placeholder: "C:\\Pictures\\Wallpapers",
                    oninput: move |e| store.with_mut(|s| { s.library_dir = e.value(); s.save_async(); }),
                }
            }
        }
        if images.is_empty() {
            div { class: "empty", {t(fa, "عکسی در این پوشه پیدا نشد.", "No images found in this folder.")} }
        } else {
            div { class: "grid",
                for path in images {
                    {
                        let p_set = path.clone();
                        rsx! {
                            div { class: "tile",
                                img { src: "file:///{path.replace('\\\\', \"/\")}", loading: "lazy" }
                                div { class: "actions",
                                    button {
                                        class: "icon-btn",
                                        onclick: move |_| {
                                            let monitor = store.read().target_monitor;
                                            let style = store.read().wallpaper_style;
                                            let m = if monitor < 0 { None } else { Some(monitor as usize) };
                                            match wallpaper::set_wallpaper_monitor(
                                                std::path::Path::new(&p_set), fa, m, style) {
                                                Ok(()) => toast.set(t(fa, "والپیپر ست شد ✓", "Wallpaper set ✓").into()),
                                                Err(e) => toast.set(e),
                                            }
                                        },
                                        "🖥️"
                                    }
                                }
                                div { class: "meta", b { "{path.rsplit(['/', '\\\\']).next().unwrap_or(\"\")}" } }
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
    rsx! {
        div { class: "settings",
            div { class: "card",
                h3 { {t(fa, "حساب وال‌هیون", "Wallhaven account")} }
                div { class: "field", style: "display:flex;flex-direction:column;gap:6px",
                    span { class: "label", {t(fa, "کلید API (اختیاری؛ برای NSFW و کالکشن‌ها)", "API key (optional; NSFW & collections)")} }
                    input {
                        class: "input", r#type: "password", value: "{s.api_key}",
                        oninput: move |e| store.with_mut(|st| { st.api_key = e.value(); st.save_async(); }),
                    }
                }
                if !s.username.is_empty() {
                    p { class: "label", style: "margin-top:8px", "@{s.username}" }
                }
                div { class: "separator" }
                div { class: "field", style: "display:flex;flex-direction:column;gap:6px",
                    span { class: "label", {t(fa, "پوشه دانلود (خالی = Pictures/Wallina)", "Download folder (empty = Pictures/Wallina)")} }
                    input {
                        class: "input", value: "{s.download_dir}",
                        oninput: move |e| store.with_mut(|st| { st.download_dir = e.value(); st.save_async(); }),
                    }
                }
            }
            div { class: "card",
                h3 { {t(fa, "نمایشگر و حالت والپیپر", "Display & fit mode")} }
                p { class: "label", "{mw}×{mh} · {monitors} {t(fa, \"مانیتور\", \"monitor(s)\")}" }
                div { class: "setting-row",
                    span { class: "label", {t(fa, "مانیتور هدف", "Target monitor")} }
                    select {
                        class: "select", value: "{s.target_monitor}",
                        onchange: move |e| store.with_mut(|st| {
                            st.target_monitor = e.value().parse().unwrap_or(-1);
                            st.save_async();
                        }),
                        option { value: "-1", {t(fa, "همه مانیتورها", "All monitors")} }
                        for i in 0..monitors {
                            option { value: "{i}", "{t(fa, \"مانیتور\", \"Monitor\")} {i + 1}" }
                        }
                    }
                }
                div { class: "setting-row",
                    span { class: "label", {t(fa, "حالت جاگیری", "Fit mode")} }
                    select {
                        class: "select", value: "{s.wallpaper_style}",
                        onchange: move |e| store.with_mut(|st| {
                            st.wallpaper_style = e.value().parse().unwrap_or(0);
                            st.save_async();
                        }),
                        for (i, fa_l, en_l) in [
                            (0, "پر کردن", "Fill"), (1, "جا دادن", "Fit"), (2, "کشیدن", "Stretch"),
                            (3, "وسط", "Center"), (4, "کاشی", "Tile"), (5, "سراسری", "Span"),
                        ] {
                            option { value: "{i}", {t(fa, fa_l, en_l)} }
                        }
                    }
                }
                div { class: "setting-row",
                    span { class: "label", {t(fa, "نمایش لیستی", "List view")} }
                    label { class: "switch",
                        input {
                            r#type: "checkbox", checked: s.list_mode,
                            onchange: move |e| store.with_mut(|st| { st.list_mode = e.checked(); st.save_async(); }),
                        }
                        span { class: "track" }
                    }
                }
                div { class: "setting-row",
                    span { class: "label", {t(fa, "اندازه کارت", "Card size")} }
                    select {
                        class: "select", value: "{s.card_size}",
                        onchange: move |e| store.with_mut(|st| {
                            st.card_size = e.value().parse().unwrap_or(1);
                            st.save_async();
                        }),
                        option { value: "0", {t(fa, "کوچک", "Small")} }
                        option { value: "1", {t(fa, "متوسط", "Medium")} }
                        option { value: "2", {t(fa, "بزرگ", "Large")} }
                    }
                }
                div { class: "setting-row",
                    span { class: "label", {t(fa, "اندازه فونت", "Font size")} }
                    input {
                        class: "input", r#type: "number", min: "10", max: "20", value: "{s.font_size}",
                        style: "width:90px",
                        onchange: move |e| store.with_mut(|st| {
                            st.font_size = e.value().parse().unwrap_or(13);
                            st.save_async();
                        }),
                    }
                }
            }
            div { class: "card",
                h3 { {t(fa, "چرخش خودکار", "Auto-rotation")} }
                div { class: "setting-row",
                    span { class: "label", {t(fa, "فعال", "Enabled")} }
                    label { class: "switch",
                        input {
                            r#type: "checkbox", checked: s.auto_rotate,
                            onchange: move |e| store.with_mut(|st| { st.auto_rotate = e.checked(); st.save_async(); }),
                        }
                        span { class: "track" }
                    }
                }
                div { class: "setting-row",
                    span { class: "label", {t(fa, "هر چند ساعت", "Every (hours)")} }
                    input {
                        class: "input", r#type: "number", min: "1", max: "168", value: "{s.rotate_hours}",
                        style: "width:90px",
                        onchange: move |e| store.with_mut(|st| {
                            st.rotate_hours = e.value().parse().unwrap_or(6);
                            st.save_async();
                        }),
                    }
                }
                div { class: "setting-row",
                    span { class: "label", {t(fa, "منبع", "Source")} }
                    select {
                        class: "select", value: "{s.rotation_source}",
                        onchange: move |e| store.with_mut(|st| { st.rotation_source = e.value(); st.save_async(); }),
                        option { value: "favorites", {t(fa, "علاقه‌مندی‌ها", "Favorites")} }
                        option { value: "history", {t(fa, "تاریخچه", "History")} }
                        option { value: "downloaded", {t(fa, "دانلودشده‌ها", "Downloaded")} }
                    }
                }
                div { class: "setting-row",
                    span { class: "label", {t(fa, "از ساعت / تا ساعت", "From hour / to hour")} }
                    span { style: "display:flex;gap:6px",
                        input {
                            class: "input", r#type: "number", min: "0", max: "23", value: "{s.rotate_from}",
                            style: "width:70px",
                            onchange: move |e| store.with_mut(|st| {
                                st.rotate_from = e.value().parse().unwrap_or(0);
                                st.save_async();
                            }),
                        }
                        input {
                            class: "input", r#type: "number", min: "1", max: "24", value: "{s.rotate_to}",
                            style: "width:70px",
                            onchange: move |e| store.with_mut(|st| {
                                st.rotate_to = e.value().parse().unwrap_or(24);
                                st.save_async();
                            }),
                        }
                    }
                }
                div { class: "setting-row",
                    span { class: "label", {t(fa, "مکث روی باتری", "Pause on battery")} }
                    label { class: "switch",
                        input {
                            r#type: "checkbox", checked: s.pause_on_battery,
                            onchange: move |e| store.with_mut(|st| { st.pause_on_battery = e.checked(); st.save_async(); }),
                        }
                        span { class: "track" }
                    }
                }
            }
            div { class: "card",
                h3 { {t(fa, "سیستم", "System")} }
                div { class: "setting-row",
                    span { class: "label", {t(fa, "بستن به سینی سیستم", "Close to tray")} }
                    label { class: "switch",
                        input {
                            r#type: "checkbox", checked: s.close_to_tray,
                            onchange: move |e| store.with_mut(|st| { st.close_to_tray = e.checked(); st.save_async(); }),
                        }
                        span { class: "track" }
                    }
                }
                div { class: "setting-row",
                    span { class: "label", {t(fa, "شروع خودکار بی‌صدا با ویندوز", "Silent autostart with Windows")} }
                    label { class: "switch",
                        input {
                            r#type: "checkbox", checked: s.autostart,
                            onchange: move |e| {
                                let on = e.checked();
                                match wallpaper::set_autostart(on) {
                                    Ok(()) => store.with_mut(|st| { st.autostart = on; st.save_async(); }),
                                    Err(err) => toast.set(err),
                                }
                            },
                        }
                        span { class: "track" }
                    }
                }
                div { class: "setting-row",
                    span { class: "label", {t(fa, "حالت آفلاین (نتایج آخر)", "Offline mode (last results)")} }
                    label { class: "switch",
                        input {
                            r#type: "checkbox", checked: s.offline,
                            onchange: move |e| store.with_mut(|st| { st.offline = e.checked(); st.save_async(); }),
                        }
                        span { class: "track" }
                    }
                }
                div { class: "setting-row",
                    span { class: "label", {t(fa, "سقف کش (مگابایت)", "Cache limit (MB)")} }
                    input {
                        class: "input", r#type: "number", min: "64", max: "16384", value: "{s.cache_limit_mb}",
                        style: "width:110px",
                        onchange: move |e| store.with_mut(|st| {
                            st.cache_limit_mb = e.value().parse().unwrap_or(512);
                            st.save_async();
                        }),
                    }
                }
                div { class: "setting-row",
                    span { class: "label", {t(fa, "هماهنگی رنگ تم با والپیپر", "Sync accent with wallpaper")} }
                    label { class: "switch",
                        input {
                            r#type: "checkbox", checked: s.theme_sync,
                            onchange: move |e| store.with_mut(|st| {
                                st.theme_sync = e.checked();
                                if !st.theme_sync { st.custom_accent.clear(); }
                                st.save_async();
                            }),
                        }
                        span { class: "track" }
                    }
                }
            }
            div { class: "card", style: "grid-column:1/-1",
                h3 { {t(fa, "تم", "Theme")} }
                div { class: "themes",
                    for (i, th) in theme::THEMES.iter().enumerate() {
                        button {
                            class: if s.theme == i { "theme-card on" } else { "theme-card" },
                            onclick: move |_| store.with_mut(|st| {
                                st.theme = i;
                                st.custom_accent.clear();
                                st.save_async();
                            }),
                            i { style: "background:{th.accent}" }
                            {if fa { th.name_fa } else { th.name_en }}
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
            div { class: "card",
                h3 { "Wallina" }
                p { class: "label", style: "line-height:1.9",
                    {t(fa, "نسخه", "Version")} " {version}"
                    br {}
                    {t(fa, "اپ دسکتاپ والپیپر از وال‌هیون؛ ساخته‌شده با Rust و Dioxus.",
                          "Desktop wallpaper app for Wallhaven; built with Rust and Dioxus.")}
                }
                div { class: "row", style: "display:flex;gap:8px;margin-top:14px;flex-wrap:wrap",
                    button {
                        class: "btn secondary sm",
                        onclick: move |_| open_url("https://jnjal.github.io"),
                        {t(fa, "🌐 سایت", "🌐 Website")}
                    }
                    button {
                        class: "btn secondary sm",
                        onclick: move |_| open_url("https://github.com/jnjal/wallina"),
                        "GitHub"
                    }
                    button {
                        class: "btn secondary sm",
                        onclick: move |_| open_url("https://github.com/jnjal/wallina/releases"),
                        {t(fa, "یادداشت‌های انتشار", "Release notes")}
                    }
                    button {
                        class: "btn secondary sm",
                        onclick: move |_| open_url("https://github.com/jnjal/wallina/issues/new"),
                        {t(fa, "گزارش باگ / پیشنهاد", "Report bug / suggestion")}
                    }
                }
            }
            div { class: "card",
                h3 { {t(fa, "به‌روزرسانی", "Update")} }
                p { class: "label", style: "line-height:1.9",
                    {t(fa, "اول بررسی می‌کند و می‌پرسد؛ دانلود فقط با دستور خودت.",
                          "Checks and asks first; downloads only on your command.")}
                }
                div { style: "margin-top:12px;display:flex;gap:8px;flex-wrap:wrap",
                    button {
                        class: "btn sm",
                        onclick: move |_| {
                            toast.set(t(fa, "در حال بررسی…", "Checking…").into());
                            spawn(async move {
                                let res = tokio::task::spawn_blocking(update::check).await;
                                match res {
                                    Ok(Ok(status)) => {
                                        match &status {
                                            update::UpdateStatus::UpToDate =>
                                                toast.set(t(fa, "به‌روزی ✓", "Up to date ✓").into()),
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
                        button {
                            class: "btn sm",
                            onclick: move |_| {
                                let url = installer_url.clone();
                                let name = installer_name.clone();
                                progress.set(Some((0, 0)));
                                spawn(async move {
                                    let res = tokio::task::spawn_blocking(move || {
                                        update::download_installer(&url, &name, |_, _| {})
                                    }).await;
                                    progress.set(None);
                                    match res {
                                        Ok(Ok(path)) => match update::launch_installer(&path) {
                                            Ok(_) => toast.set(t(fa, "اینستالر باز شد ✓", "Installer launched ✓").into()),
                                            Err(e) => toast.set(e),
                                        },
                                        Ok(Err(e)) => toast.set(e),
                                        Err(e) => toast.set(e.to_string()),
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
