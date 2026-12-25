#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod api;
mod filters;
mod i18n;
mod storage;
mod theme;
mod update;
mod wallpaper;

use api::{SearchResponse, Wallpaper};
use filters::{COLORS, RATIOS, RESOLUTIONS, SORTINGS, TOP_RANGES};
use slint::{Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, Sender};

slint::include_modules!();

enum Msg {
    Search(Result<SearchResponse, String>, bool),
    Thumb(String, Result<Vec<u8>, String>),
    Preview(String, Result<Vec<u8>, String>),
    Monitor(u32, u32, u32),
    Done(String),
    UpdateCheck(Result<update::UpdateStatus, String>),
    UpdateDone(Result<bool, String>, String),
}

struct State {
    store: storage::Store,
    results: Vec<Wallpaper>,
    last_page: u32,
    total: u64,
    status: String,
    loading: bool,
    thumbs: HashMap<String, Image>,
    requested: HashSet<String>,
    selected: Option<Wallpaper>,
    preview_image: Option<Image>,
    selected_ids: HashSet<String>,
    monitor: (u32, u32, u32),
    update_status: String,
    pending_update: Option<(String, String, String)>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
}

impl State {
    fn new() -> Self {
        let (tx, rx) = channel();
        // Ideas 1/8/10: prune cache + detect monitor off the UI thread
        // so cold start stays fast.
        {
            let tx = tx.clone();
            std::thread::spawn(move || {
                api::prune_cache(600);
                let (w, h, n) = wallpaper::monitor_info();
                let _ = tx.send(Msg::Monitor(w, h, n));
            });
        }
        let store = storage::Store::load();
        let status = i18n::strings(&store.language).status_start.to_string();
        Self {
            store,
            results: vec![],
            last_page: 1,
            total: 0,
            status,
            loading: false,
            thumbs: HashMap::new(),
            requested: HashSet::new(),
            selected: None,
            preview_image: None,
            selected_ids: HashSet::new(),
            monitor: (0, 0, 1),
            update_status: String::new(),
            pending_update: None,
            tx,
            rx,
        }
    }
    fn s(&self) -> i18n::Strings {
        i18n::strings(&self.store.language)
    }
    fn fa(&self) -> bool {
        self.store.language != "en"
    }
    fn items(&self, view: i32) -> Vec<Wallpaper> {
        match view {
            1 => self.store.favorites.clone(),
            2 => self.store.history.clone(),
            _ => self.results.clone(),
        }
    }
    fn search(&mut self) {
        self.search_append(false);
    }
    fn search_append(&mut self, append: bool) {
        self.loading = true;
        self.status = if append {
            self.s().loading_more.to_string()
        } else {
            self.s().status_searching.to_string()
        };
        self.store.save();
        let f = self.store.filters.clone();
        let key = self.store.api_key.clone();
        let fa = self.fa();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Search(api::search(&f, &key, fa), append));
        });
    }
    /// Idea 2: infinite scroll — fetch and append the next page.
    fn load_more(&mut self) {
        if self.loading || self.store.filters.page >= self.last_page {
            return;
        }
        self.store.filters.page += 1;
        self.search_append(true);
    }
    fn request_thumb(&mut self, w: &Wallpaper) {
        if self.thumbs.contains_key(&w.id) || self.requested.contains(&w.id) {
            return;
        }
        self.requested.insert(w.id.clone());
        let id = w.id.clone();
        let url = w.thumbs.large.clone();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let bytes = api::download_cached(&url, &id, "thumb");
            let _ = tx.send(Msg::Thumb(id, bytes));
        });
    }
    fn act(&mut self, w: Wallpaper, set: bool) {
        self.store.push_history(&w);
        if set && self.store.theme_sync {
            if let Some(hex) = w.colors.first() {
                if let Some((index, c)) = theme::nearest_for_color(hex, self.store.theme) {
                    self.store.theme = index;
                    self.store.custom_accent = format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2);
                }
            }
        }
        self.store.save();
        let monitor = if self.store.target_monitor < 0 {
            None
        } else {
            Some(self.store.target_monitor as usize)
        };
        let dir = self.store.download_dir();
        let tx = self.tx.clone();
        let s = self.s();
        let fa = self.fa();
        self.status = if set { s.status_setting } else { s.status_downloading }.to_string();
        std::thread::spawn(move || {
            let msg = match wallpaper::download(&w, &dir) {
                Ok(p) if set => match wallpaper::set_wallpaper_monitor(&p, fa, monitor) {
                    Ok(()) => format!("{}: {}", s.status_set, p.display()),
                    Err(e) => format!("{}: {e}", s.status_downloaded_not_set),
                },
                Ok(p) => format!("{}: {}", s.status_downloaded, p.display()),
                Err(e) => format!("{}: {e}", s.status_error),
            };
            let _ = tx.send(Msg::Done(msg));
        });
    }
    fn batch_download(&mut self, items: Vec<Wallpaper>) {
        if items.is_empty() {
            return;
        }
        for w in &items {
            self.store.push_history(w);
        }
        self.store.save();
        let dir = self.store.download_dir();
        let tx = self.tx.clone();
        let s = self.s();
        self.status = format!("{} ({} )…", s.batch_download, items.len());
        std::thread::spawn(move || {
            let mut ok = 0usize;
            let mut failed = 0usize;
            for w in &items {
                match wallpaper::download(w, &dir) {
                    Ok(_) => ok += 1,
                    Err(_) => failed += 1,
                }
            }
            let _ = tx.send(Msg::Done(format!(
                "{}: {} ✓ / {} ✗ — {}",
                s.batch_download,
                ok,
                failed,
                dir.display()
            )));
        });
        self.selected_ids.clear();
    }
    fn request_preview(&mut self, w: &Wallpaper) {
        self.preview_image = None;
        let id = w.id.clone();
        let url = w.path.clone();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let bytes = api::download_cached(&url, &id, "full");
            let _ = tx.send(Msg::Preview(id, bytes));
        });
    }
    fn check_update(&mut self) {
        self.pending_update = None;
        self.update_status = self.s().checking_update.to_string();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Msg::UpdateCheck(update::check()));
        });
    }
    fn install_update(&mut self) {
        if let Some((version, installer_url, installer_name)) = self.pending_update.take() {
            self.update_status = format!(
                "{}: {version} — {}",
                self.s().update_available,
                self.s().downloading_update
            );
            let tx = self.tx.clone();
            std::thread::spawn(move || {
                let result = update::download_installer(&installer_url, &installer_name)
                    .and_then(|p| update::launch_installer(&p).map(|launched| (launched, p)));
                match result {
                    Ok((launched, p)) => {
                        let _ = tx.send(Msg::UpdateDone(Ok(launched), p.display().to_string()));
                    }
                    Err(e) => {
                        let _ = tx.send(Msg::UpdateDone(Err(e), String::new()));
                    }
                }
            });
        }
    }
    fn poll(&mut self) -> bool {
        // Idea 4: auto-rotate from favorites on the configured interval.
        if self.store.auto_rotate && !self.store.favorites.is_empty() && self.store.rotate_hours > 0 {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let interval = self.store.rotate_hours as u64 * 3600;
            if now.saturating_sub(self.store.last_rotate) >= interval {
                let idx = self.store.rotate_index % self.store.favorites.len();
                let w = self.store.favorites[idx].clone();
                self.store.rotate_index = idx + 1;
                self.store.last_rotate = now;
                self.store.save();
                self.act(w, true);
                return true;
            }
        }
        let mut changed = false;
        while let Ok(m) = self.rx.try_recv() {
            changed = true;
            match m {
                Msg::Search(Ok(r), append) => {
                    self.loading = false;
                    self.last_page = r.meta.last_page.max(1);
                    self.total = r.meta.total;
                    if let Some(seed) = r.meta.seed {
                        if self.store.filters.sorting == "random" && self.store.filters.seed.is_empty() {
                            self.store.filters.seed = seed;
                        }
                    }
                    let s = self.s();
                    self.status = format!(
                        "{} {} — {} {} {} {}",
                        self.total, s.results, s.page, self.store.filters.page, s.of, self.last_page
                    );
                    if append {
                        let known: HashSet<String> =
                            self.results.iter().map(|w| w.id.clone()).collect();
                        self.results
                            .extend(r.data.into_iter().filter(|w| !known.contains(&w.id)));
                    } else {
                        self.results = r.data;
                    }
                }
                Msg::Search(Err(e), append) => {
                    if append && self.store.filters.page > 1 {
                        self.store.filters.page -= 1;
                    }
                    self.loading = false;
                    self.status = e;
                }
                Msg::Thumb(id, Ok(bytes)) => {
                    if let Ok(img) = image::load_from_memory(&bytes) {
                        let img = img.to_rgba8();
                        let mut buf = SharedPixelBuffer::<Rgba8Pixel>::new(img.width(), img.height());
                        buf.make_mut_bytes().copy_from_slice(img.as_raw());
                        self.thumbs.insert(id, Image::from_rgba8(buf));
                    }
                }
                Msg::Thumb(_, Err(_)) => {}
                Msg::Preview(id, Ok(bytes)) => {
                    if self.selected.as_ref().map(|w| &w.id) == Some(&id) {
                        if let Ok(img) = image::load_from_memory(&bytes) {
                            let img = img.to_rgba8();
                            let mut buf =
                                SharedPixelBuffer::<Rgba8Pixel>::new(img.width(), img.height());
                            buf.make_mut_bytes().copy_from_slice(img.as_raw());
                            self.preview_image = Some(Image::from_rgba8(buf));
                        }
                    }
                }
                Msg::Preview(_, Err(_)) => {}
                Msg::Monitor(w, h, n) => self.monitor = (w, h, n),
                Msg::Done(s) => self.status = s,
                Msg::UpdateCheck(Ok(update::UpdateStatus::UpToDate)) => {
                    self.update_status = self.s().up_to_date.to_string();
                }
                Msg::UpdateCheck(Ok(update::UpdateStatus::NoInstaller { version })) => {
                    self.update_status = format!("{} {version}. {}", self.s().update_available, self.s().update_no_installer);
                }
                Msg::UpdateCheck(Ok(update::UpdateStatus::Available { version, installer_url, installer_name })) => {
                    // Ask first: never download without the user's go-ahead.
                    self.update_status = format!(
                        "{}: {version} — {}",
                        self.s().update_available,
                        self.s().update_ask
                    );
                    self.pending_update = Some((version, installer_url, installer_name));
                }
                Msg::UpdateCheck(Err(e)) => {
                    self.update_status = format!("{}: {e}", self.s().update_error);
                }
                Msg::UpdateDone(Ok(true), _) => {
                    self.update_status = self.s().update_launched.to_string();
                }
                Msg::UpdateDone(Ok(false), path) => {
                    self.update_status = format!("{}: {path}", self.s().update_downloaded);
                }
                Msg::UpdateDone(Err(e), _) => {
                    self.update_status = format!("{}: {e}", self.s().update_error);
                }
            }
        }
        changed
    }
}

fn color(c: (u8, u8, u8)) -> slint::Color {
    slint::Color::from_rgb_u8(c.0, c.1, c.2)
}

fn mix_rgb(a: (u8, u8, u8), b: (u8, u8, u8), t: f32) -> (u8, u8, u8) {
    let m = |x: u8, y: u8| -> u8 {
        (x as f32 * (1.0 - t) + y as f32 * t).round().clamp(0.0, 255.0) as u8
    };
    (m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

fn apply_theme(ui: &AppWindow, index: usize, custom_accent: &str) {
    let mut p = theme::palette(index);
    // Idea 5: exact accent from the chosen wallpaper when synced.
    let hex = custom_accent.trim().trim_start_matches('#');
    if hex.len() == 6 {
        if let Ok(v) = u32::from_str_radix(hex, 16) {
            p.accent = ((v >> 16) as u8, (v >> 8) as u8, v as u8);
        }
    }
    let accent2 = mix_rgb(p.accent, (255, 79, 216), 0.38);
    let bg_accent = mix_rgb(p.bg, p.accent, 0.07);
    let bg_cyan = mix_rgb(p.bg, (34, 211, 238), 0.04);
    let accent_cyan = mix_rgb(p.accent, (34, 211, 238), 0.60);
    let t = ui.global::<Theme>();
    t.set_bg(color(p.bg));
    t.set_panel(color(p.panel));
    t.set_card(color(p.card));
    t.set_input(color(p.input));
    t.set_text(color(p.text));
    t.set_muted(color(p.muted));
    t.set_border(color(p.border));
    t.set_accent(color(p.accent));
    t.set_accent_text(color(p.accent_text));
    // Glass / gradient helper colors derived from the active palette.
    t.set_accent_alt(color(accent2));
    t.set_accent_soft(color(p.accent).transparentize(0.55));
    t.set_accent_alt_soft(color(accent2).transparentize(0.75));
    t.set_accent_glow(color(p.accent).transparentize(0.78));
    t.set_accent_alt_glow(color(accent_cyan).transparentize(0.82));
    t.set_bg_accent_tint(color(bg_accent));
    t.set_bg_cyan_tint(color(bg_cyan));
    t.set_card_light(color(p.card).transparentize(0.15));
    t.set_card_deep(color(p.card).transparentize(0.45));
    t.set_panel_light(color(p.panel).transparentize(0.04));
    t.set_panel_deep(color(p.panel).transparentize(0.30));
    ui.set_theme_index(index as i32);
}

fn options(list: Vec<String>) -> ModelRc<slint::SharedString> {
    ModelRc::new(VecModel::from(
        list.into_iter().map(slint::SharedString::from).collect::<Vec<_>>(),
    ))
}

fn apply_language(ui: &AppWindow, language: &str) {
    let s = i18n::strings(language);
    let fa = s.rtl;
    let l = ui.global::<L>();
    l.set_rtl(s.rtl);
    l.set_search_hint(s.search_hint.into());
    l.set_search(s.search.into());
    l.set_browse(s.browse.into());
    l.set_favorites(s.favorites.into());
    l.set_history(s.history.into());
    l.set_settings(s.settings.into());
    l.set_about(s.about.into());
    l.set_categories(s.categories.into());
    l.set_general(s.general.into());
    l.set_anime(s.anime.into());
    l.set_people(s.people.into());
    l.set_purity(s.purity.into());
    l.set_nsfw_note(s.nsfw_note.into());
    l.set_sorting(s.sorting.into());
    l.set_desc(s.desc.into());
    l.set_asc(s.asc.into());
    l.set_top_range(s.top_range.into());
    l.set_seed(s.seed.into());
    l.set_seed_hint(s.seed_hint.into());
    l.set_new_seed(s.new_seed.into());
    l.set_resolution_ratio(s.resolution_ratio.into());
    l.set_min_resolution(s.min_resolution.into());
    l.set_exact_resolution(s.exact_resolution.into());
    l.set_ratio(s.ratio.into());
    l.set_more_ratios(s.more_ratios.into());
    l.set_color(s.color.into());
    l.set_custom_color(s.custom_color.into());
    l.set_tags(s.tags.into());
    l.set_exclude_tags(s.exclude_tags.into());
    l.set_search_syntax(s.search_syntax.into());
    l.set_apply_filters(s.apply_filters.into());
    l.set_clear_filters(s.clear_filters.into());
    l.set_api_key(s.api_key.into());
    l.set_download_dir(s.download_dir.into());
    l.set_download_dir_hint(s.download_dir_hint.into());
    l.set_save_settings(s.save_settings.into());
    l.set_api_key_note(s.api_key_note.into());
    l.set_language(s.language.into());
    l.set_theme(s.theme.into());
    l.set_light_themes(s.light_themes.into());
    l.set_dark_themes(s.dark_themes.into());
    l.set_prev(s.prev.into());
    l.set_next(s.next.into());
    l.set_loading(s.loading.into());
    l.set_empty(s.empty.into());
    l.set_set_wallpaper(s.set_wallpaper.into());
    l.set_download(s.download.into());
    l.set_add_fav(s.add_fav.into());
    l.set_remove_fav(s.remove_fav.into());
    l.set_open_wallhaven(s.open_wallhaven.into());
    l.set_close(s.close.into());
    l.set_about_text(s.about_text.into());
    l.set_creator(s.creator.into());
    l.set_version(s.version.into());
    l.set_check_update(s.check_update.into());
    l.set_discover(s.discover.into());
    l.set_trending(s.trending.into());
    l.set_downloads(s.downloads.into());
    l.set_filters(s.filters.into());
    l.set_featured(s.featured.into());
    l.set_featured_sub(s.featured_sub.into());
    l.set_explore(s.explore.into());
    l.set_library(s.library.into());
    l.set_tagline(s.tagline.into());
    l.set_discover_sub(s.discover_sub.into());
    l.set_set_short(s.set_short.into());
    l.set_auto_rotate(s.auto_rotate.into());
    l.set_rotate_hours(s.rotate_hours.into());
    l.set_theme_sync(s.theme_sync.into());
    l.set_batch_download(s.batch_download.into());
    l.set_select_all(s.select_all.into());
    l.set_clear_selection(s.clear_selection.into());
    l.set_monitor(s.monitor.into());
    l.set_all_monitors(s.all_monitors.into());
    l.set_monitor_detected(s.monitor_detected.into());
    l.set_apply_monitor_filter(s.apply_monitor_filter.into());
    l.set_loading_more(s.loading_more.into());
    l.set_shortcuts_hint(s.shortcuts_hint.into());
    l.set_website(s.website.into());
    l.set_github_repo(s.github_repo.into());
    l.set_star(s.star.into());
    l.set_release_notes(s.release_notes.into());
    l.set_report_bug(s.report_bug.into());
    l.set_install_update(s.install_update.into());
    l.set_later(s.later.into());

    ui.set_sorting_options(options(
        SORTINGS.iter().map(|(_, f, e)| if fa { *f } else { *e }.to_string()).collect(),
    ));
    ui.set_top_options(options(
        TOP_RANGES.iter().map(|(_, f, e)| if fa { *f } else { *e }.to_string()).collect(),
    ));
    ui.set_atleast_options(options(
        RESOLUTIONS
            .iter()
            .map(|r| if r.is_empty() { s.all.to_string() } else { r.to_string() })
            .collect(),
    ));
    ui.set_ratio_options(options(
        RATIOS
            .iter()
            .map(|r| if r.is_empty() { s.all.to_string() } else { r.to_string() })
            .collect(),
    ));
    ui.set_color_options(options(
        COLORS.iter().map(|(_, f, e)| if fa { *f } else { *e }.to_string()).collect(),
    ));
}

fn sync_filters_to_ui(ui: &AppWindow, st: &State) {
    let f = &st.store.filters;
    ui.set_query(f.query.clone().into());
    ui.set_exclude_tags(f.exclude_tags.clone().into());
    ui.set_general(f.general);
    ui.set_anime(f.anime);
    ui.set_people(f.people);
    ui.set_sfw(f.sfw);
    ui.set_sketchy(f.sketchy);
    ui.set_nsfw(f.nsfw);
    ui.set_sorting_index(SORTINGS.iter().position(|(v, _, _)| *v == f.sorting).unwrap_or(0) as i32);
    ui.set_order_desc(f.order != "asc");
    ui.set_top_index(TOP_RANGES.iter().position(|(v, _, _)| *v == f.top_range).unwrap_or(4) as i32);
    ui.set_seed(f.seed.clone().into());
    ui.set_atleast_index(RESOLUTIONS.iter().position(|r| *r == f.atleast).unwrap_or(0) as i32);
    ui.set_resolutions(f.resolutions.clone().into());
    ui.set_ratio_index(RATIOS.iter().position(|r| *r == f.ratios).unwrap_or(0) as i32);
    ui.set_ratios(f.ratios.clone().into());
    ui.set_color_index(COLORS.iter().position(|(h, _, _)| *h == f.color).unwrap_or(0) as i32);
    ui.set_color_hex(f.color.clone().into());
    ui.set_api_key(st.store.api_key.clone().into());
    ui.set_download_dir(st.store.download_dir.clone().into());
    ui.set_rotate_hours(st.store.rotate_hours.to_string().into());
}

fn read_filters_from_ui(ui: &AppWindow, st: &mut State) {
    let f = &mut st.store.filters;
    f.query = ui.get_query().to_string();
    f.exclude_tags = ui.get_exclude_tags().to_string();
    f.general = ui.get_general();
    f.anime = ui.get_anime();
    f.people = ui.get_people();
    f.sfw = ui.get_sfw();
    f.sketchy = ui.get_sketchy();
    f.nsfw = ui.get_nsfw();
    f.sorting = SORTINGS
        .get(ui.get_sorting_index().max(0) as usize)
        .map(|(v, _, _)| v.to_string())
        .unwrap_or_else(|| "date_added".into());
    f.order = if ui.get_order_desc() { "desc" } else { "asc" }.into();
    f.top_range = TOP_RANGES
        .get(ui.get_top_index().max(0) as usize)
        .map(|(v, _, _)| v.to_string())
        .unwrap_or_else(|| "1M".into());
    f.seed = ui.get_seed().to_string();
    f.atleast = RESOLUTIONS
        .get(ui.get_atleast_index().max(0) as usize)
        .map(|r| r.to_string())
        .unwrap_or_default();
    f.resolutions = ui.get_resolutions().to_string();
    f.ratios = ui.get_ratios().to_string();
    let hex = ui.get_color_hex().to_string();
    f.color = if hex.trim().is_empty() {
        COLORS
            .get(ui.get_color_index().max(0) as usize)
            .map(|(h, _, _)| h.to_string())
            .unwrap_or_default()
    } else {
        hex.trim().trim_start_matches('#').to_string()
    };
    st.store.api_key = ui.get_api_key().to_string();
    st.store.download_dir = ui.get_download_dir().to_string();
    if let Ok(h) = ui.get_rotate_hours().trim().parse::<u32>() {
        st.store.rotate_hours = h.clamp(1, 720);
    }
}

fn refresh(ui: &AppWindow, st: &mut State) {
    let view = ui.get_view();
    let items = st.items(view);
    // Idea 10: request at most 24 new thumbnails per refresh tick.
    let mut budget = 24;
    for w in &items {
        if budget == 0 {
            break;
        }
        if !st.thumbs.contains_key(&w.id) && !st.requested.contains(&w.id) {
            st.request_thumb(w);
            budget -= 1;
        }
    }
    let cards: Vec<CardData> = items
        .iter()
        .map(|w| CardData {
            id: w.id.clone().into(),
            title: w.resolution.clone().into(),
            meta: format!("{} • {} • {}", w.category, w.purity, w.ratio).into(),
            image: st.thumbs.get(&w.id).cloned().unwrap_or_default(),
            has_image: st.thumbs.contains_key(&w.id),
            fav: st.store.is_favorite(&w.id),
            selected: st.selected_ids.contains(&w.id),
        })
        .collect();
    ui.set_cards_count(cards.len() as i32);
    ui.set_cards(ModelRc::new(VecModel::from(cards)));
    ui.set_status(st.status.clone().into());
    ui.set_loading(st.loading);
    ui.set_page(st.store.filters.page as i32);
    ui.set_last_page(st.last_page as i32);
    let s = st.s();
    ui.set_page_label(
        format!("{} {} {} {}", s.page, st.store.filters.page, s.of, st.last_page).into(),
    );
    ui.set_update_status(st.update_status.clone().into());
    ui.set_update_available(st.pending_update.is_some());
    ui.set_selected_count(st.selected_ids.len() as i32);
    ui.set_auto_rotate(st.store.auto_rotate);
    ui.set_theme_sync(st.store.theme_sync);
    ui.set_target_monitor(st.store.target_monitor);
    ui.set_monitor_count(st.monitor.2 as i32);
    let s2 = st.s();
    ui.set_monitor_label(if st.monitor.0 > 0 {
        format!(
            "{}: {}x{} • {} {}",
            s2.monitor_detected, st.monitor.0, st.monitor.1, st.monitor.2, s2.monitor
        )
        .into()
    } else {
        format!("{}: —", s2.monitor_detected).into()
    });
    if let Some(w) = items.first() {
        ui.set_featured_title(w.resolution.clone().into());
        ui.set_featured_meta(format!("{} • {} • {}", w.category, w.purity, w.ratio).into());
        ui.set_featured_has_image(st.thumbs.contains_key(&w.id));
        if let Some(img) = st.thumbs.get(&w.id) {
            ui.set_featured_image(img.clone());
        }
    } else {
        ui.set_featured_has_image(false);
    }
    if let Some(w) = &st.selected {
        ui.set_preview_open(true);
        ui.set_preview_title(format!("Wallhaven {}", w.id).into());
        // Idea 3: full wallpaper information in the preview.
        ui.set_preview_meta(
            format!(
                "{} • {} • {} • {}\n{} {} • {} {} • {} {:.1} MB • {} {}\n{} {} • {} {}\n{}: {}\n{}",
                w.resolution, w.ratio, w.category, w.purity,
                s.views, w.views, s.fav_count, w.favorites, s.size,
                w.file_size as f64 / 1048576.0, s.file_type, w.file_type,
                s.created, w.created_at, s.source,
                if w.source.is_empty() { "—" } else { &w.source },
                s.colors, w.colors.join(" "),
                w.url
            )
            .into(),
        );
        ui.set_preview_fav(st.store.is_favorite(&w.id));
        if let Some(img) = &st.preview_image {
            ui.set_preview_has_image(true);
            ui.set_preview_image(img.clone());
        } else {
            ui.set_preview_has_image(st.thumbs.contains_key(&w.id));
            if let Some(img) = st.thumbs.get(&w.id) {
                ui.set_preview_image(img.clone());
            }
        }
    } else {
        ui.set_preview_open(false);
    }
}

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        let t = b;
        b = a % b;
        a = t;
    }
    a.max(1)
}

fn open_url(url: &str) {
    #[cfg(windows)]
    let _ = std::process::Command::new("cmd").args(["/C", "start", "", url]).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(not(windows), not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

fn main() -> Result<(), slint::PlatformError> {
    let ui = AppWindow::new()?;
    let state = Rc::new(RefCell::new(State::new()));
    {
        let st = state.borrow();
        apply_theme(&ui, st.store.theme, &st.store.custom_accent.clone());
        apply_language(&ui, &st.store.language);
        sync_filters_to_ui(&ui, &st);
    }
    refresh(&ui, &mut state.borrow_mut());

    macro_rules! on {
        ($method:ident, |$arg:ident|, $body:expr) => {{
            let weak = ui.as_weak();
            let state = state.clone();
            ui.$method(move |$arg| {
                let ui = weak.unwrap();
                let mut st = state.borrow_mut();
                #[allow(clippy::redundant_closure_call)]
                ($body)(&ui, &mut st, $arg);
                refresh(&ui, &mut st);
            });
        }};
        ($method:ident, $body:expr) => {{
            let weak = ui.as_weak();
            let state = state.clone();
            ui.$method(move || {
                let ui = weak.unwrap();
                let mut st = state.borrow_mut();
                #[allow(clippy::redundant_closure_call)]
                ($body)(&ui, &mut st);
                refresh(&ui, &mut st);
            });
        }};
    }

    on!(on_search, |ui: &AppWindow, st: &mut State| {
        read_filters_from_ui(ui, st);
        st.store.filters.page = 1;
        ui.set_view(0);
        st.search();
    });
    on!(on_apply_filters, |ui: &AppWindow, st: &mut State| {
        read_filters_from_ui(ui, st);
        st.store.filters.page = 1;
        ui.set_view(0);
        st.search();
    });
    on!(on_clear_filters, |ui: &AppWindow, st: &mut State| {
        st.store.filters = Default::default();
        st.store.save();
        sync_filters_to_ui(ui, st);
    });
    on!(on_nav, |view|, |ui: &AppWindow, _st: &mut State, view: i32| {
        ui.set_view(view);
    });
    on!(on_trending, |ui: &AppWindow, st: &mut State| {
        ui.set_sorting_index(5); // toplist
        read_filters_from_ui(ui, st);
        st.store.filters.page = 1;
        ui.set_view(0);
        st.search();
    });
    on!(on_chip, |i|, |ui: &AppWindow, st: &mut State, i: i32| {
        match i {
            0 => { ui.set_general(true); ui.set_anime(true); ui.set_people(true); }
            1 => { ui.set_general(true); ui.set_anime(false); ui.set_people(false); }
            2 => { ui.set_general(false); ui.set_anime(true); ui.set_people(false); }
            3 => { ui.set_general(false); ui.set_anime(false); ui.set_people(true); }
            4 => { let v = !ui.get_sfw(); ui.set_sfw(v); }
            5 => { let v = !ui.get_sketchy(); ui.set_sketchy(v); }
            _ => {}
        }
        read_filters_from_ui(ui, st);
        st.store.filters.page = 1;
        ui.set_view(0);
        st.search();
    });
    on!(on_prev_page, |ui: &AppWindow, st: &mut State| {
        if st.store.filters.page > 1 {
            read_filters_from_ui(ui, st);
            st.store.filters.page -= 1;
            ui.set_view(0);
            st.search();
        }
    });
    on!(on_next_page, |ui: &AppWindow, st: &mut State| {
        if st.store.filters.page < st.last_page {
            read_filters_from_ui(ui, st);
            st.store.filters.page += 1;
            ui.set_view(0);
            st.search();
        }
    });
    on!(on_card_clicked, |i|, |ui: &AppWindow, st: &mut State, i: i32| {
        if let Some(w) = st.items(ui.get_view()).get(i.max(0) as usize).cloned() {
            st.request_thumb(&w);
            st.request_preview(&w);
            st.selected = Some(w);
        }
    });
    on!(on_card_set, |i|, |ui: &AppWindow, st: &mut State, i: i32| {
        if let Some(w) = st.items(ui.get_view()).get(i.max(0) as usize).cloned() {
            st.act(w, true);
        }
    });
    on!(on_card_download, |i|, |ui: &AppWindow, st: &mut State, i: i32| {
        if let Some(w) = st.items(ui.get_view()).get(i.max(0) as usize).cloned() {
            st.act(w, false);
        }
    });
    on!(on_card_fav, |i|, |ui: &AppWindow, st: &mut State, i: i32| {
        if let Some(w) = st.items(ui.get_view()).get(i.max(0) as usize).cloned() {
            st.store.toggle_favorite(&w);
            st.store.save();
        }
    });
    on!(on_save_settings, |ui: &AppWindow, st: &mut State| {
        read_filters_from_ui(ui, st);
        st.store.save();
        st.status = st.s().status_saved.to_string();
    });
    on!(on_set_language, |lang|, |ui: &AppWindow, st: &mut State, lang: slint::SharedString| {
        st.store.language = lang.to_string();
        st.store.save();
        apply_language(ui, &st.store.language.clone());
    });
    on!(on_set_theme, |i|, |ui: &AppWindow, st: &mut State, i: i32| {
        st.store.theme = i.clamp(0, 9) as usize;
        st.store.save();
        apply_theme(ui, st.store.theme, &st.store.custom_accent.clone());
    });
    on!(on_check_update, |_ui: &AppWindow, st: &mut State| {
        st.check_update();
    });
    on!(on_install_update, |_ui: &AppWindow, st: &mut State| {
        st.install_update();
    });
    on!(on_dismiss_update, |_ui: &AppWindow, st: &mut State| {
        st.pending_update = None;
        st.update_status = String::new();
    });
    on!(on_open_link, |url|, |_ui: &AppWindow, _st: &mut State, url: slint::SharedString| {
        open_url(&url);
    });
    on!(on_preview_close, |_ui: &AppWindow, st: &mut State| {
        st.selected = None;
    });
    on!(on_preview_set, |_ui: &AppWindow, st: &mut State| {
        if let Some(w) = st.selected.clone() {
            st.act(w, true);
        }
    });
    on!(on_preview_download, |_ui: &AppWindow, st: &mut State| {
        if let Some(w) = st.selected.clone() {
            st.act(w, false);
        }
    });
    on!(on_preview_toggle_fav, |_ui: &AppWindow, st: &mut State| {
        if let Some(w) = st.selected.clone() {
            st.store.toggle_favorite(&w);
            st.store.save();
        }
    });
    on!(on_preview_open_wallhaven, |_ui: &AppWindow, st: &mut State| {
        if let Some(w) = &st.selected {
            open_url(&w.url.clone());
        }
    });
    on!(on_color_selected, |i|, |ui: &AppWindow, _st: &mut State, i: i32| {
        let hex = COLORS.get(i.max(0) as usize).map(|(h, _, _)| *h).unwrap_or("");
        ui.set_color_hex(hex.into());
    });
    on!(on_ratio_selected, |i|, |ui: &AppWindow, _st: &mut State, i: i32| {
        let r = RATIOS.get(i.max(0) as usize).copied().unwrap_or("");
        ui.set_ratios(r.into());
    });

    on!(on_load_more, |ui: &AppWindow, st: &mut State| {
        if ui.get_view() == 0 {
            st.load_more();
        }
    });
    on!(on_card_select, |i|, |ui: &AppWindow, st: &mut State, i: i32| {
        if let Some(w) = st.items(ui.get_view()).get(i.max(0) as usize).cloned() {
            if !st.selected_ids.remove(&w.id) {
                st.selected_ids.insert(w.id);
            }
        }
    });
    on!(on_select_all, |ui: &AppWindow, st: &mut State| {
        for w in st.items(ui.get_view()) {
            st.selected_ids.insert(w.id);
        }
    });
    on!(on_clear_selection, |_ui: &AppWindow, st: &mut State| {
        st.selected_ids.clear();
    });
    on!(on_batch_download, |ui: &AppWindow, st: &mut State| {
        let items: Vec<Wallpaper> = st
            .items(ui.get_view())
            .into_iter()
            .filter(|w| st.selected_ids.contains(&w.id))
            .collect();
        st.batch_download(items);
    });
    on!(on_set_auto_rotate, |v|, |_ui: &AppWindow, st: &mut State, v: bool| {
        st.store.auto_rotate = v;
        if v && st.store.last_rotate == 0 {
            // First rotation shortly after enabling, then on interval.
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            st.store.last_rotate =
                now.saturating_sub(st.store.rotate_hours as u64 * 3600).saturating_add(60);
        }
        st.store.save();
    });
    on!(on_set_theme_sync, |v|, |_ui: &AppWindow, st: &mut State, v: bool| {
        st.store.theme_sync = v;
        if !v {
            st.store.custom_accent.clear();
        }
        st.store.save();
    });
    on!(on_set_target_monitor, |i|, |_ui: &AppWindow, st: &mut State, i: i32| {
        st.store.target_monitor = i;
        st.store.save();
    });
    on!(on_apply_monitor_filter, |ui: &AppWindow, st: &mut State| {
        // Idea 8: suggest atleast + ratio from the primary monitor.
        let (w, h, _) = st.monitor;
        if w > 0 && h > 0 {
            read_filters_from_ui(ui, st);
            st.store.filters.atleast = format!("{w}x{h}");
            let g = gcd(w, h);
            st.store.filters.ratios = format!("{}x{}", w / g, h / g);
            st.store.filters.page = 1;
            sync_filters_to_ui(ui, st);
            ui.set_view(0);
            st.search();
        }
    });

    let timer = slint::Timer::default();
    {
        let weak = ui.as_weak();
        let state = state.clone();
        timer.start(
            slint::TimerMode::Repeated,
            std::time::Duration::from_millis(120),
            move || {
                let mut st = state.borrow_mut();
                if st.poll() {
                    if let Some(ui) = weak.upgrade() {
                        // Keep the seed field in sync after a random search.
                        ui.set_seed(st.store.filters.seed.clone().into());
                        refresh(&ui, &mut st);
                    }
                }
            },
        );
    }

    ui.run()
}
