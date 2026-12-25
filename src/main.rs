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
    Search(Result<SearchResponse, String>),
    Thumb(String, Result<Vec<u8>, String>),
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
    update_status: String,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
}

impl State {
    fn new() -> Self {
        let (tx, rx) = channel();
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
            update_status: String::new(),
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
        self.loading = true;
        self.status = self.s().status_searching.to_string();
        self.store.save();
        let f = self.store.filters.clone();
        let key = self.store.api_key.clone();
        let fa = self.fa();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Search(api::search(&f, &key, fa)));
        });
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
            let _ = tx.send(Msg::Thumb(id, api::download_bytes(&url)));
        });
    }
    fn act(&mut self, w: Wallpaper, set: bool) {
        self.store.push_history(&w);
        self.store.save();
        let dir = self.store.download_dir();
        let tx = self.tx.clone();
        let s = self.s();
        let fa = self.fa();
        self.status = if set { s.status_setting } else { s.status_downloading }.to_string();
        std::thread::spawn(move || {
            let msg = match wallpaper::download(&w, &dir) {
                Ok(p) if set => match wallpaper::set_wallpaper(&p, fa) {
                    Ok(()) => format!("{}: {}", s.status_set, p.display()),
                    Err(e) => format!("{}: {e}", s.status_downloaded_not_set),
                },
                Ok(p) => format!("{}: {}", s.status_downloaded, p.display()),
                Err(e) => format!("{}: {e}", s.status_error),
            };
            let _ = tx.send(Msg::Done(msg));
        });
    }
    fn check_update(&mut self) {
        self.update_status = self.s().checking_update.to_string();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Msg::UpdateCheck(update::check()));
        });
    }
    fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Ok(m) = self.rx.try_recv() {
            changed = true;
            match m {
                Msg::Search(Ok(r)) => {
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
                    self.results = r.data;
                }
                Msg::Search(Err(e)) => {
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
                Msg::Done(s) => self.status = s,
                Msg::UpdateCheck(Ok(update::UpdateStatus::UpToDate)) => {
                    self.update_status = self.s().up_to_date.to_string();
                }
                Msg::UpdateCheck(Ok(update::UpdateStatus::NoInstaller { version })) => {
                    self.update_status = format!("{} {version}. {}", self.s().update_available, self.s().update_no_installer);
                }
                Msg::UpdateCheck(Ok(update::UpdateStatus::Available { version, installer_url, installer_name })) => {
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

fn apply_theme(ui: &AppWindow, index: usize) {
    let p = theme::palette(index);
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
}

fn refresh(ui: &AppWindow, st: &mut State) {
    let view = ui.get_view();
    let items = st.items(view);
    for w in &items {
        st.request_thumb(w);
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
        ui.set_preview_meta(
            format!(
                "{} • {} • {} • {}\n{} {} • {} {} • {} {:.1} MB",
                w.resolution, w.ratio, w.category, w.purity,
                s.views, w.views, s.fav_count, w.favorites, s.size,
                w.file_size as f64 / 1048576.0
            )
            .into(),
        );
        ui.set_preview_fav(st.store.is_favorite(&w.id));
        ui.set_preview_has_image(st.thumbs.contains_key(&w.id));
        if let Some(img) = st.thumbs.get(&w.id) {
            ui.set_preview_image(img.clone());
        }
    } else {
        ui.set_preview_open(false);
    }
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
        apply_theme(&ui, st.store.theme);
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
        apply_theme(ui, st.store.theme);
    });
    on!(on_check_update, |_ui: &AppWindow, st: &mut State| {
        st.check_update();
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
