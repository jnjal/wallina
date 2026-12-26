#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod api;
mod filters;
mod i18n;
mod log;
mod secret;
mod storage;
mod theme;
mod update;
mod wallpaper;

use api::{DlEvent, RemoteCollection, SearchResponse, Wallpaper};
use filters::{COLORS, RATIOS, RESOLUTIONS, SORTINGS, TOP_RANGES};
use slint::{Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

slint::include_modules!();

const DL_QUEUED: u8 = 0;
const DL_RUNNING: u8 = 1;
const DL_PAUSED: u8 = 2;
const DL_DONE: u8 = 3;
const DL_FAILED: u8 = 4;
const DL_CANCELED: u8 = 5;

enum Msg {
    Search(Result<SearchResponse, String>, bool),
    Thumb(String, Result<(u32, u32, Vec<u8>), String>),
    Preview(String, Result<(u32, u32, Vec<u8>), String>),
    Monitor(u32, u32, u32),
    Done(String),
    UpdateCheck(Result<update::UpdateStatus, String>),
    UpdateProgress(u64, u64),
    UpdateDone(Result<bool, String>, String),
    DlProgress(String, u64, u64),
    DlState(String, u8, String),
    LocalScan(Result<Vec<String>, String>),
    Account(Result<String, String>),
    RemoteCollections(Result<Vec<RemoteCollection>, String>),
    RemoteWallpapers(String, Result<SearchResponse, String>),
}

#[derive(Clone)]
struct DownloadedItem {
    key: String,
    path: PathBuf,
    title: String,
    meta: String,
}

struct DownloadItem {
    key: String,
    title: String,
    active_title: String,
    active_meta: String,
    wallpaper: Wallpaper,
    url: String,
    dest: PathBuf,
    set_after: bool,
    state: u8,
    resume: bool,
    written: u64,
    total: u64,
    message: String,
    pause: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
}

/// Decode compressed image bytes off the UI thread and optionally downscale
/// so the in-memory RGBA buffers stay small.
fn decode_image(bytes: &[u8], max_dim: u32) -> Result<(u32, u32, Vec<u8>), String> {
    let rgba = image::load_from_memory(bytes)
        .map_err(|e| e.to_string())?
        .into_rgba8();
    let (w, h) = (rgba.width(), rgba.height());
    if max_dim > 0 && (w > max_dim || h > max_dim) {
        let scale = max_dim as f32 / w.max(h) as f32;
        let nw = ((w as f32 * scale).round() as u32).max(1);
        let nh = ((h as f32 * scale).round() as u32).max(1);
        let small = image::imageops::thumbnail(&rgba, nw, nh);
        Ok((small.width(), small.height(), small.into_raw()))
    } else {
        Ok((w, h, rgba.into_raw()))
    }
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
    thumb_tx: Sender<(String, String)>,
    selected: Option<Wallpaper>,
    preview_image: Option<Image>,
    selected_ids: HashSet<String>,
    monitor: (u32, u32, u32),
    update_status: String,
    update_progress: f32,
    update_downloading: bool,
    quit_after_update: bool,
    pending_update: Option<(String, String, String)>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    toast: Option<(String, Instant)>,
    downloads: Vec<DownloadItem>,
    dl_seq: u64,
    downloaded: Vec<DownloadedItem>,
    downloaded_dirty: bool,
    local_files: Vec<String>,
    remote_collections: Vec<RemoteCollection>,
    account_status: String,
    tag_suggestions: Vec<String>,
    card_ids: Vec<String>,
    view_request: Option<i32>,
    last_hour: u32,
    last_view: i32,
    started: Instant,
}

impl State {
    fn new() -> Self {
        let (tx, rx) = channel();
        let store = storage::Store::load();
        let cache_bytes = store.cache_limit_mb.saturating_mul(1_048_576);
        // Prune cache + detect monitor off the UI thread so cold start stays fast.
        {
            let tx = tx.clone();
            std::thread::spawn(move || {
                api::prune_cache(cache_bytes);
                let (w, h, n) = wallpaper::monitor_info();
                let _ = tx.send(Msg::Monitor(w, h, n));
            });
        }
        // Bounded worker pool for thumbnails: 4 concurrent downloads/decodes.
        let (thumb_tx, thumb_rx) = channel::<(String, String)>();
        let thumb_rx = Arc::new(Mutex::new(thumb_rx));
        for _ in 0..4 {
            let rx_jobs = thumb_rx.clone();
            let tx_out = tx.clone();
            std::thread::spawn(move || loop {
                let job = {
                    let guard = match rx_jobs.lock() { Ok(g) => g, Err(_) => break };
                    guard.recv()
                };
                let Ok((id, url)) = job else { break };
                let res = api::download_cached(&url, &id, "thumb")
                    .and_then(|b| decode_image(&b, 640));
                let _ = tx_out.send(Msg::Thumb(id, res));
            });
        }
        let status = i18n::strings(&store.language).status_start.to_string();
        let last_hour = wallpaper::local_hour();
        let results = if store.last_results.is_empty() {
            vec![]
        } else {
            store.last_results.clone()
        };
        let last_page = if results.is_empty() { 1 } else { store.last_page.max(1) };
        let total = if results.is_empty() { 0 } else { store.last_total };
        let last_view = store.last_view.clamp(0, 7);
        Self {
            store,
            results,
            last_page,
            total,
            status,
            loading: false,
            thumbs: HashMap::new(),
            requested: HashSet::new(),
            thumb_tx,
            selected: None,
            preview_image: None,
            selected_ids: HashSet::new(),
            monitor: (0, 0, 1),
            update_status: String::new(),
            update_progress: 0.0,
            update_downloading: false,
            quit_after_update: false,
            pending_update: None,
            tx,
            rx,
            toast: None,
            downloads: Vec::new(),
            dl_seq: 0,
            downloaded: Vec::new(),
            downloaded_dirty: true,
            local_files: Vec::new(),
            remote_collections: Vec::new(),
            account_status: String::new(),
            tag_suggestions: Vec::new(),
            card_ids: Vec::new(),
            view_request: None,
            last_hour,
            last_view,
            started: Instant::now(),
        }
    }
    fn s(&self) -> i18n::Strings {
        i18n::strings(&self.store.language)
    }
    fn fa(&self) -> bool {
        self.store.language != "en"
    }
    fn notify(&mut self, msg: impl Into<String>) {
        let text = msg.into();
        log::info(&text);
        self.toast = Some((text, Instant::now() + Duration::from_secs(3)));
    }
    /// Rebuild the downloaded-wallpapers list from the download folder using
    /// persisted metadata when available, plus any extra image files found on
    /// disk (e.g. downloads made before metadata was recorded).
    fn reload_downloaded(&mut self) {
        self.downloaded_dirty = false;
        let dir = self.store.download_dir();
        let files = wallpaper::scan_images(&dir);
        let names: HashSet<String> = files
            .iter()
            .filter_map(|p| {
                let path = PathBuf::from(p);
                path.file_name().map(|n| n.to_string_lossy().to_string())
            })
            .collect();
        let s = self.s();
        let mut seen: HashSet<String> = HashSet::new();
        let mut out: Vec<DownloadedItem> = Vec::new();
        for w in &self.store.downloaded {
            let name = wallpaper::file_name(w);
            if !names.contains(&name) || !seen.insert(name.clone()) {
                continue;
            }
            let path = dir.join(&name);
            let meta = format!("{} {} {}", w.resolution, w.category, w.ratio);
            let meta = meta.trim().to_string();
            out.push(DownloadedItem {
                key: format!("downloaded:{name}"),
                path,
                title: name,
                meta: if meta.is_empty() {
                    s.downloaded_unknown.to_string()
                } else {
                    meta
                },
            });
        }
        let mut extras: Vec<(std::time::SystemTime, String, PathBuf)> = files
            .iter()
            .filter_map(|p| {
                let path = PathBuf::from(p);
                let name = path.file_name()?.to_string_lossy().to_string();
                if seen.contains(&name) {
                    return None;
                }
                let modified = std::fs::metadata(&path)
                    .and_then(|m| m.modified())
                    .unwrap_or(std::time::UNIX_EPOCH);
                Some((modified, name, path))
            })
            .collect();
        extras.sort_by(|a, b| b.0.cmp(&a.0));
        for (_modified, name, path) in extras {
            if !seen.insert(name.clone()) {
                continue;
            }
            let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            out.push(DownloadedItem {
                key: format!("downloaded:{name}"),
                path,
                title: name,
                meta: format!(
                    "{} • {:.1} MB",
                    s.downloaded_unknown,
                    size as f64 / 1_048_576.0
                ),
            });
        }
        out.truncate(150);
        let keep: HashSet<&str> = out.iter().map(|d| d.key.as_str()).collect();
        self.thumbs
            .retain(|k, _| !k.starts_with("downloaded:") || keep.contains(k.as_str()));
        self.downloaded = out;
    }
    fn items_ref(&self, view: i32) -> &[Wallpaper] {
        match view {
            1 => &self.store.favorites,
            2 => &self.store.history,
            _ => &self.results,
        }
    }
    fn search(&mut self) {
        self.search_append(false);
    }
    fn search_append(&mut self, append: bool) {
        if self.store.offline && !append {
            self.loading = false;
            if !self.store.last_results.is_empty() {
                self.results = self.store.last_results.clone();
                self.last_page = self.store.last_page.max(1);
                self.total = self.store.last_total;
            }
            self.status = self.s().offline_fallback.to_string();
            return;
        }
        self.loading = true;
        self.status = if append {
            self.s().loading_more.to_string()
        } else {
            self.s().status_searching.to_string()
        };
        self.store.save_async();
        let f = self.store.filters.clone();
        let key = self.store.api_key.clone();
        let fa = self.fa();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Search(api::search(&f, &key, fa), append));
        });
    }
    /// Infinite scroll: fetch and append the next page.
    fn load_more(&mut self) {
        if self.loading || self.store.filters.page >= self.last_page {
            return;
        }
        self.store.filters.page += 1;
        self.search_append(true);
    }
    fn spawn_thumb(&mut self, id: String, url: String) {
        if self.thumbs.contains_key(&id) || self.requested.contains(&id) {
            return;
        }
        self.requested.insert(id.clone());
        let _ = self.thumb_tx.send((id, url));
    }
    fn request_thumb(&mut self, w: &Wallpaper) {
        self.spawn_thumb(w.id.clone(), w.thumbs.large.clone());
    }
    fn queue_download(&mut self, w: &Wallpaper, set_after: bool) {
        let dir = self.store.download_dir();
        let dest = dir.join(wallpaper::file_name(w));
        self.dl_seq = self.dl_seq.wrapping_add(1);
        let key = format!("dl{}", self.dl_seq);
        self.downloads.push(DownloadItem {
            key,
            title: format!("{} • {}", w.resolution, w.id),
            active_title: wallpaper::file_name(w),
            active_meta: format!("{} {} {}", w.resolution, w.category, w.ratio),
            wallpaper: w.clone(),
            url: w.path.clone(),
            dest,
            set_after,
            state: DL_QUEUED,
            resume: false,
            written: 0,
            total: 0,
            message: String::new(),
            pause: Arc::new(AtomicBool::new(false)),
            cancel: Arc::new(AtomicBool::new(false)),
        });
        self.pump_downloads();
    }
    /// Start queued downloads while keeping at most 2 active workers.
    fn pump_downloads(&mut self) {
        let active = self
            .downloads
            .iter()
            .filter(|d| d.state == DL_RUNNING)
            .count();
        let slots = 2usize.saturating_sub(active);
        if slots == 0 {
            return;
        }
        let idxs: Vec<usize> = self
            .downloads
            .iter()
            .enumerate()
            .filter(|(_, d)| d.state == DL_QUEUED)
            .map(|(i, _)| i)
            .take(slots)
            .collect();
        for idx in idxs {
            self.downloads[idx].state = DL_RUNNING;
            let key = self.downloads[idx].key.clone();
            let url = self.downloads[idx].url.clone();
            let dest = self.downloads[idx].dest.clone();
            let pause = self.downloads[idx].pause.clone();
            let cancel = self.downloads[idx].cancel.clone();
            let set_after = self.downloads[idx].set_after;
            let tx = self.tx.clone();
            let s = self.s();
            let fa = self.fa();
            let style = self.store.wallpaper_style;
            let monitor = if self.store.target_monitor < 0 {
                None
            } else {
                Some(self.store.target_monitor as usize)
            };
            std::thread::spawn(move || {
                let mut ok = false;
                let mut paused = false;
                let mut canceled = false;
                let mut err = String::new();
                // Always resume from an existing partial file. A complete
                // file is detected by the server returning 416 to our Range
                // request; never assume any existing bytes mean "done".
                let initial = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
                let k2 = key.clone();
                let tx_in = tx.clone();
                let mut last_emit = Instant::now() - Duration::from_secs(1);
                api::stream_download(&url, &dest, initial, pause.clone(), cancel.clone(), |ev| {
                    match ev {
                        DlEvent::Progress(w, t) => {
                            if last_emit.elapsed() >= Duration::from_millis(120) || (t > 0 && w >= t) {
                                last_emit = Instant::now();
                                let _ = tx_in.send(Msg::DlProgress(k2.clone(), w, t));
                            }
                        }
                        DlEvent::Done => ok = true,
                        DlEvent::Paused(_) => paused = true,
                        DlEvent::Canceled => canceled = true,
                        DlEvent::Failed(e) => err = e,
                    }
                });
                if canceled {
                    let _ = tx.send(Msg::DlState(key, DL_CANCELED, String::new()));
                    return;
                }
                if paused {
                    let _ = tx.send(Msg::DlState(key, DL_PAUSED, String::new()));
                    return;
                }
                if ok {
                    let msg = if set_after {
                        match wallpaper::set_wallpaper_monitor(&dest, fa, monitor, style) {
                            Ok(()) => format!("{}: {}", s.status_set, dest.display()),
                            Err(e) => format!("{}: {e}", s.status_downloaded_not_set),
                        }
                    } else {
                        format!("{}: {}", s.status_downloaded, dest.display())
                    };
                    let _ = tx.send(Msg::DlState(key, DL_DONE, msg));
                } else {
                    let _ = tx.send(Msg::DlState(key, DL_FAILED, err));
                }
            });
        }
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
        self.store.save_async();
        let s = self.s();
        self.status = if set { s.status_setting } else { s.status_downloading }.to_string();
        self.queue_download(&w, set);
    }
    fn batch_download(&mut self, items: Vec<Wallpaper>) {
        if items.is_empty() {
            return;
        }
        for w in &items {
            self.store.push_history(w);
            self.queue_download(w, false);
        }
        self.store.save_async();
        let s = self.s();
        self.status = format!("{} ({} )…", s.batch_download, items.len());
        self.selected_ids.clear();
    }
    fn request_preview(&mut self, w: &Wallpaper) {
        self.preview_image = None;
        let id = w.id.clone();
        let url = w.path.clone();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let bytes = api::download_cached(&url, &id, "full")
                .and_then(|b| decode_image(&b, 1600));
            let _ = tx.send(Msg::Preview(id, bytes));
        });
    }
    fn check_update(&mut self) {
        if self.update_downloading {
            return;
        }
        self.pending_update = None;
        self.update_progress = 0.0;
        self.update_status = self.s().checking_update.to_string();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Msg::UpdateCheck(update::check()));
        });
    }
    fn install_update(&mut self) {
        if self.update_downloading {
            return;
        }
        if let Some((version, installer_url, installer_name)) = self.pending_update.clone() {
            self.update_status = format!(
                "{}: {version} — {}",
                self.s().update_available,
                self.s().downloading_update
            );
            self.update_progress = 0.0;
            self.update_downloading = true;
            let tx = self.tx.clone();
            std::thread::spawn(move || {
                let tx_progress = tx.clone();
                let mut last_emit = Instant::now() - Duration::from_secs(1);
                let result = update::download_installer(&installer_url, &installer_name, |w, t| {
                    if last_emit.elapsed() >= Duration::from_millis(120) || (t > 0 && w >= t) {
                        last_emit = Instant::now();
                        let _ = tx_progress.send(Msg::UpdateProgress(w, t));
                    }
                })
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
    fn pick_rotation(&mut self) -> Option<Wallpaper> {
        let source = self.store.rotation_source.clone();
        let w = {
            let primary: &[Wallpaper] = match source.as_str() {
                "history" => &self.store.history,
                "results" => &self.results,
                _ => &self.store.favorites,
            };
            let list: &[Wallpaper] = if primary.is_empty() {
                if source != "favorites" && !self.store.favorites.is_empty() {
                    &self.store.favorites
                } else {
                    return None;
                }
            } else {
                primary
            };
            let idx = self.store.rotate_index % list.len();
            list[idx].clone()
        };
        self.store.rotate_index = self.store.rotate_index.wrapping_add(1);
        Some(w)
    }
    fn rotate_now(&mut self) -> bool {
        if let Some(w) = self.pick_rotation() {
            self.act(w, true);
            true
        } else {
            let s = self.s();
            self.notify(s.no_collections);
            false
        }
    }
    fn poll(&mut self) -> bool {
        let mut changed = false;
        if let Some((_, until)) = &self.toast {
            if Instant::now() >= *until {
                self.toast = None;
                changed = true;
            }
        }
        // Smart auto-rotate from the chosen source on the configured interval,
        // honoring active hours and optionally pausing on battery.
        if self.store.auto_rotate && self.store.rotate_hours > 0 {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let interval = self.store.rotate_hours as u64 * 3600;
            let hour = wallpaper::local_hour();
            let active = in_active_hours(self.store.rotate_from, self.store.rotate_to, hour);
            let on_battery = self.store.pause_on_battery && wallpaper::on_battery();
            if active && !on_battery && now.saturating_sub(self.store.last_rotate) >= interval {
                if let Some(w) = self.pick_rotation() {
                    self.store.last_rotate = now;
                    self.store.save_async();
                    self.act(w, true);
                    return true;
                }
            }
        }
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
                    self.store.last_results = self.results.iter().take(120).cloned().collect();
                    self.store.last_page = self.last_page;
                    self.store.last_total = self.total;
                    self.store.save_async();
                }
                Msg::Search(Err(e), append) => {
                    if append && self.store.filters.page > 1 {
                        self.store.filters.page -= 1;
                    }
                    self.loading = false;
                    if !append && self.results.is_empty() && !self.store.last_results.is_empty() {
                        self.results = self.store.last_results.clone();
                        self.last_page = self.store.last_page.max(1);
                        self.total = self.store.last_total;
                        self.status = self.s().offline_fallback.to_string();
                        self.notify(self.s().offline_fallback);
                    } else {
                        self.status = e.clone();
                        self.notify(e);
                    }
                    log::error(&self.status.clone());
                }
                Msg::Thumb(id, Ok((w, h, raw))) => {
                    let mut buf = SharedPixelBuffer::<Rgba8Pixel>::new(w, h);
                    buf.make_mut_bytes().copy_from_slice(&raw);
                    self.thumbs.insert(id, Image::from_rgba8(buf));
                }
                Msg::Thumb(_, Err(_)) => {}
                Msg::Preview(id, Ok((w, h, raw))) => {
                    if self.selected.as_ref().map(|w| &w.id) == Some(&id) {
                        let mut buf = SharedPixelBuffer::<Rgba8Pixel>::new(w, h);
                        buf.make_mut_bytes().copy_from_slice(&raw);
                        self.preview_image = Some(Image::from_rgba8(buf));
                    }
                }
                Msg::Preview(_, Err(_)) => {}
                Msg::Monitor(w, h, n) => self.monitor = (w, h, n),
                Msg::Done(s) => {
                    self.status = s.clone();
                    self.notify(s);
                }
                Msg::UpdateCheck(Ok(update::UpdateStatus::UpToDate)) => {
                    let m = self.s().up_to_date.to_string();
                    self.update_status = m.clone();
                    self.notify(m);
                }
                Msg::UpdateCheck(Ok(update::UpdateStatus::NoInstaller { version })) => {
                    self.update_status = format!(
                        "{} {version}. {}",
                        self.s().update_available,
                        self.s().update_no_installer
                    );
                }
                Msg::UpdateCheck(Ok(update::UpdateStatus::Available { version, installer_url, installer_name })) => {
                    // Ask first: never download without the user's go-ahead.
                    self.update_progress = 0.0;
                    self.update_downloading = false;
                    let m = format!(
                        "{}: {version} — {}",
                        self.s().update_available,
                        self.s().update_ask
                    );
                    self.update_status = m.clone();
                    self.notify(m);
                    self.pending_update = Some((version, installer_url, installer_name));
                }
                Msg::UpdateCheck(Err(e)) => {
                    let m = format!("{}: {e}", self.s().update_error);
                    self.update_status = m.clone();
                    self.notify(m);
                }
                Msg::UpdateProgress(written, total) => {
                    self.update_progress = if total > 0 {
                        (written as f32 / total as f32).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                }
                Msg::UpdateDone(Ok(true), _) => {
                    self.pending_update = None;
                    self.update_progress = 1.0;
                    self.update_downloading = false;
                    let m = self.s().update_launched.to_string();
                    self.update_status = m.clone();
                    self.notify(m);
                    // Hide Wallina and exit so the installer can replace the exe
                    // and the NSIS taskkill does not kill the installer itself.
                    self.store.save();
                    self.quit_after_update = true;
                }
                Msg::UpdateDone(Ok(false), path) => {
                    self.update_downloading = false;
                    self.update_status = format!("{}: {path}", self.s().update_downloaded);
                }
                Msg::UpdateDone(Err(e), _) => {
                    self.update_progress = 0.0;
                    self.update_downloading = false;
                    let m = format!("{}: {e}", self.s().update_error);
                    self.update_status = m.clone();
                    self.notify(m);
                }
                Msg::DlProgress(key, written, total) => {
                    if let Some(d) = self.downloads.iter_mut().find(|d| d.key == key) {
                        d.written = written;
                        d.total = total;
                    }
                }
                Msg::DlState(key, state, msg) => {
                    let s = self.s();
                    let mut notify_msg = String::new();
                    let mut activated: Option<(String, String)> = None;
                    let mut done_wallpaper: Option<Wallpaper> = None;
                    if let Some(d) = self.downloads.iter_mut().find(|d| d.key == key) {
                        d.state = state;
                        if state == DL_PAUSED {
                            d.resume = true;
                            d.pause.store(true, Ordering::Relaxed);
                        } else if state != DL_RUNNING && state != DL_QUEUED {
                            d.resume = false;
                        }
                        if !msg.is_empty() {
                            d.message = msg;
                        }
                        if state == DL_DONE || state == DL_FAILED || state == DL_CANCELED {
                            notify_msg = if !d.message.is_empty() {
                                d.message.clone()
                            } else {
                                match state {
                                    DL_DONE => s.dl_done.to_string(),
                                    DL_FAILED => s.dl_failed.to_string(),
                                    _ => s.dl_canceled.to_string(),
                                }
                            };
                            if state == DL_DONE {
                                d.written = d.total.max(d.written).max(1);
                                d.total = d.written;
                                done_wallpaper = Some(d.wallpaper.clone());
                                if d.set_after {
                                    activated = Some((d.active_title.clone(), d.active_meta.clone()));
                                }
                            }
                        }
                    }
                    if let Some(w) = done_wallpaper {
                        self.store.push_downloaded(&w);
                        self.store.save_async();
                        self.downloaded_dirty = true;
                    }
                    if let Some((title, meta)) = activated {
                        self.store.active_title = title;
                        self.store.active_meta = meta;
                        self.store.save_async();
                    }
                    if !notify_msg.is_empty() {
                        self.status = notify_msg.clone();
                        if state == DL_FAILED {
                            log::error(&notify_msg);
                        }
                        self.notify(notify_msg);
                    }
                    self.pump_downloads();
                }
                Msg::LocalScan(Ok(files)) => {
                    let n = files.len();
                    self.local_files = files;
                    let m = if n == 0 {
                        self.s().no_library.to_string()
                    } else {
                        format!("{}: {n}", self.s().scan_library)
                    };
                    self.status = m.clone();
                    self.notify(m);
                }
                Msg::LocalScan(Err(e)) => {
                    self.status = e.clone();
                    self.notify(e);
                }
                Msg::Account(Ok(user)) => {
                    let m = format!("{}: {user}", self.s().account_ok);
                    self.account_status = m.clone();
                    self.store.username = user;
                    self.status = m.clone();
                    self.notify(m);
                    self.store.save_async();
                }
                Msg::Account(Err(e)) => {
                    let m = format!("{}: {e}", self.s().account_failed);
                    self.account_status = m.clone();
                    self.status = m.clone();
                    self.notify(m);
                }
                Msg::RemoteCollections(Ok(list)) => {
                    let n = list.len();
                    self.remote_collections = list;
                    let m = format!("{}: {n}", self.s().remote_collections);
                    self.status = m.clone();
                    self.notify(m);
                }
                Msg::RemoteCollections(Err(e)) => {
                    self.status = e.clone();
                    self.notify(e);
                }
                Msg::RemoteWallpapers(label, Ok(resp)) => {
                    self.loading = false;
                    self.results = resp.data;
                    self.last_page = resp.meta.last_page.max(1);
                    self.total = resp.meta.total;
                    self.selected = None;
                    self.preview_image = None;
                    self.store.last_results = self.results.iter().take(120).cloned().collect();
                    self.store.last_page = self.last_page;
                    self.store.last_total = self.total;
                    self.store.save_async();
                    self.view_request = Some(0);
                    self.status = label.clone();
                    self.notify(label);
                }
                Msg::RemoteWallpapers(_, Err(e)) => {
                    self.status = e.clone();
                    self.notify(e);
                }
            }
        }
        changed
    }
}

fn in_active_hours(from: u32, to: u32, hour: u32) -> bool {
    if from == to {
        return true;
    }
    let (f, t, h) = (from.min(23), to.min(24), hour.min(23));
    if f < t {
        h >= f && h < t
    } else {
        h >= f || h < t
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
    let hex = custom_accent.trim().trim_start_matches('#');
    if hex.len() == 6 {
        if let Ok(v) = u32::from_str_radix(hex, 16) {
            p.accent = ((v >> 16) as u8, (v >> 8) as u8, v as u8);
        }
    }
    let white = (255u8, 255u8, 255u8);
    let black = (0u8, 0u8, 0u8);
    // Glass surfaces: translucent cards over the ambient wallpaper backdrop.
    let (card, panel, field_bg, bar, sidebar) = if p.dark {
        (
            color(white).transparentize(0.92),
            color((13, 25, 46)).transparentize(0.10),
            color((5, 13, 26)).transparentize(0.42),
            color((8, 16, 32)).transparentize(0.34),
            color((6, 13, 26)).transparentize(0.16),
        )
    } else {
        (
            color(white).transparentize(0.18),
            color(white).transparentize(0.06),
            color((239, 242, 250)).transparentize(0.12),
            color(white).transparentize(0.25),
            color(white).transparentize(0.10),
        )
    };
    let subtle = color(if p.dark { white } else { black })
        .transparentize(if p.dark { 0.94 } else { 0.95 });
    let subtle_hover = color(if p.dark { white } else { black })
        .transparentize(if p.dark { 0.89 } else { 0.90 });
    let line = color(if p.dark { white } else { black })
        .transparentize(if p.dark { 0.86 } else { 0.90 });
    let t = ui.global::<Theme>();
    t.set_bg(color(p.bg));
    t.set_panel(panel);
    t.set_card(card);
    t.set_input(field_bg);
    t.set_text(color(p.text));
    t.set_muted(color(p.muted));
    t.set_border(color(p.border));
    t.set_accent(color(p.accent));
    t.set_accent_text(color(p.accent_text));
    t.set_is_dark(p.dark);
    t.set_sidebar(sidebar);
    t.set_field_bg(field_bg);
    t.set_pill(color(p.accent));
    t.set_pill_text(color(p.accent_text));
    t.set_subtle(subtle);
    t.set_subtle_hover(subtle_hover);
    t.set_line(line);
    t.set_bar(bar);
    ui.set_theme_index(index as i32);
}

/// Pick manual theme or day/night automatic theme.
fn apply_store_theme(ui: &AppWindow, store: &storage::Store) {
    let index = if store.theme_mode == "auto" {
        let hour = wallpaper::local_hour();
        if (7..19).contains(&hour) { store.light_theme } else { store.dark_theme }
    } else {
        store.theme
    };
    apply_theme(ui, index, &store.custom_accent);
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
    l.set_update_ask(s.update_ask.into());
    l.set_delete(s.delete.into());
    l.set_pause(s.pause.into());
    l.set_resume(s.resume.into());
    l.set_retry(s.retry.into());
    l.set_cancel(s.cancel.into());
    l.set_open_folder(s.open_folder.into());
    l.set_dl_queued(s.dl_queued.into());
    l.set_dl_downloading(s.dl_downloading.into());
    l.set_dl_paused(s.dl_paused.into());
    l.set_dl_done(s.dl_done.into());
    l.set_dl_failed(s.dl_failed.into());
    l.set_dl_canceled(s.dl_canceled.into());
    l.set_no_downloads(s.no_downloads.into());
    l.set_saved_searches(s.saved_searches.into());
    l.set_save_search(s.save_search.into());
    l.set_search_name(s.search_name.into());
    l.set_tag_suggestions(s.tag_suggestions.into());
    l.set_preview_tags(s.preview_tags.into());
    l.set_similar(s.similar.into());
    l.set_more_color(s.more_color.into());
    l.set_copy_link(s.copy_link.into());
    l.set_copied(s.copied.into());
    l.set_open_source(s.open_source.into());
    l.set_zoom_in(s.zoom_in.into());
    l.set_zoom_out(s.zoom_out.into());
    l.set_account(s.account.into());
    l.set_check_account(s.check_account.into());
    l.set_account_ok(s.account_ok.into());
    l.set_account_failed(s.account_failed.into());
    l.set_remote_collections(s.remote_collections.into());
    l.set_load_collections(s.load_collections.into());
    l.set_local_collections(s.local_collections.into());
    l.set_collection_name(s.collection_name.into());
    l.set_save_collection(s.save_collection.into());
    l.set_no_collections(s.no_collections.into());
    l.set_local_library(s.local_library.into());
    l.set_library_dir(s.library_dir.into());
    l.set_scan_library(s.scan_library.into());
    l.set_no_library(s.no_library.into());
    l.set_local_library_hint(s.local_library_hint.into());
    l.set_offline_mode(s.offline_mode.into());
    l.set_theme_auto(s.theme_auto.into());
    l.set_font_size(s.font_size.into());
    l.set_card_size(s.card_size.into());
    l.set_compact(s.compact.into());
    l.set_comfortable(s.comfortable.into());
    l.set_large(s.large.into());
    l.set_rotation_source(s.rotation_source.into());
    l.set_source_favorites(s.source_favorites.into());
    l.set_source_history(s.source_history.into());
    l.set_source_results(s.source_results.into());
    l.set_active_hours(s.active_hours.into());
    l.set_from_hour(s.from_hour.into());
    l.set_to_hour(s.to_hour.into());
    l.set_pause_battery(s.pause_battery.into());
    l.set_profiles(s.profiles.into());
    l.set_profile_name(s.profile_name.into());
    l.set_save_profile(s.save_profile.into());
    l.set_open_logs(s.open_logs.into());
    l.set_close_to_tray(s.close_to_tray.into());
    l.set_start_with_windows(s.start_with_windows.into());
    l.set_command_palette(s.command_palette.into());
    l.set_palette_hint(s.palette_hint.into());
    l.set_tray_open(s.tray_open.into());
    l.set_tray_rotate(s.tray_rotate.into());
    l.set_tray_quit(s.tray_quit.into());
    l.set_tray_autostart(s.tray_autostart.into());
    l.set_tray_update(s.tray_update.into());
    l.set_cache_limit(s.cache_limit.into());
    l.set_collection_saved(s.collection_saved.into());
    l.set_search_saved(s.search_saved.into());
    l.set_offline_fallback(s.offline_fallback.into());
    l.set_help(s.help.into());
    l.set_apply(s.apply.into());
    l.set_overview(s.overview.into());
    l.set_details(s.details.into());
    l.set_fit(s.fit.into());
    l.set_fit_hint(s.fit_hint.into());
    l.set_fit_fill(s.fit_fill.into());
    l.set_fit_fit(s.fit_fit.into());
    l.set_fit_stretch(s.fit_stretch.into());
    l.set_fit_center(s.fit_center.into());
    l.set_fit_tile(s.fit_tile.into());
    l.set_fit_span(s.fit_span.into());
    l.set_pref_search(s.pref_search.into());
    l.set_preferences(s.preferences.into());
    l.set_preferences_sub(s.preferences_sub.into());
    l.set_cat_appearance(s.cat_appearance.into());
    l.set_cat_rotation(s.cat_rotation.into());
    l.set_cat_library(s.cat_library.into());
    l.set_cat_account(s.cat_account.into());
    l.set_cat_advanced(s.cat_advanced.into());
    l.set_performance(s.performance.into());
    l.set_performance_sub(s.performance_sub.into());
    l.set_stat_active(s.stat_active.into());
    l.set_stat_done(s.stat_done.into());
    l.set_stat_favorites(s.stat_favorites.into());
    l.set_stat_history(s.stat_history.into());
    l.set_stat_uptime(s.stat_uptime.into());
    l.set_trend(s.trend.into());
    l.set_trend_sub(s.trend_sub.into());
    l.set_collections(s.collections.into());
    l.set_collections_sub(s.collections_sub.into());
    l.set_inspector_empty(s.inspector_empty.into());
    l.set_now_desktop(s.now_desktop.into());
    l.set_no_active(s.no_active.into());
    l.set_grid_view(s.grid_view.into());
    l.set_list_view(s.list_view.into());
    l.set_selection(s.selection.into());
    l.set_displays(s.displays.into());
    l.set_displays_sub(s.displays_sub.into());
    l.set_downloaded_section(s.downloaded_section.into());
    l.set_downloaded_sub(s.downloaded_sub.into());
    l.set_downloaded_unknown(s.downloaded_unknown.into());
    l.set_active_downloads(s.active_downloads.into());
    l.set_no_downloaded(s.no_downloaded.into());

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

fn apply_tray_language(tray: Option<&Tray>, s: i18n::Strings, autostart: bool) {
    if let Some(t) = tray {
        t.set_tray_open_text(s.tray_open.into());
        t.set_tray_rotate_text(s.tray_rotate.into());
        t.set_tray_quit_text(s.tray_quit.into());
        t.set_tray_autostart_text(s.tray_autostart.into());
        t.set_tray_update_text(s.tray_update.into());
        t.set_tray_autostart_checked(autostart);
    }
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
    let new_dir = ui.get_download_dir().to_string();
    if st.store.download_dir.trim() != new_dir.trim() {
        st.downloaded_dirty = true;
    }
    st.store.api_key = ui.get_api_key().to_string();
    st.store.download_dir = new_dir;
    if let Ok(h) = ui.get_rotate_hours().trim().parse::<u32>() {
        st.store.rotate_hours = h.clamp(1, 720);
    }
}

fn read_settings_from_ui(ui: &AppWindow, st: &mut State) {
    read_filters_from_ui(ui, st);
    st.store.library_dir = ui.get_library_dir().to_string();
    st.store.card_size = ui.get_card_size_index().clamp(0, 2);
    st.store.font_size = ui.get_ui_font_size().clamp(10, 20) as u32;
    if let Ok(mb) = ui.get_cache_limit().trim().parse::<u64>() {
        st.store.cache_limit_mb = mb.clamp(64, 16_384);
    }
    if let Ok(h) = ui.get_rotate_from().trim().parse::<u32>() {
        st.store.rotate_from = h.min(23);
    }
    if let Ok(h) = ui.get_rotate_to().trim().parse::<u32>() {
        st.store.rotate_to = h.min(24);
    }
    st.store.pause_on_battery = ui.get_pause_battery();
}

fn sync_meta_to_ui(ui: &AppWindow, st: &State) {
    ui.set_list_mode(st.store.list_mode);
    ui.set_pref_tab(st.store.pref_tab.clamp(0, 4));
    ui.set_wallpaper_style(st.store.wallpaper_style.clamp(0, 5));
    ui.set_active_title(st.store.active_title.clone().into());
    ui.set_active_meta(st.store.active_meta.clone().into());
    ui.set_card_size_index(st.store.card_size.clamp(0, 2));
    ui.set_library_dir(st.store.library_dir.clone().into());
    ui.set_cache_limit(st.store.cache_limit_mb.to_string().into());
    ui.set_rotate_from(st.store.rotate_from.to_string().into());
    ui.set_rotate_to(st.store.rotate_to.to_string().into());
    ui.set_pause_battery(st.store.pause_on_battery);
}

fn refresh(ui: &AppWindow, st: &mut State) {
    if let Some(v) = st.view_request.take() {
        ui.set_view(v);
    }
    let view = ui.get_view();
    if view != st.last_view {
        st.last_view = view;
        st.store.last_view = view;
        st.store.save_async();
        if view == 2 {
            st.downloaded_dirty = true;
        }
    }
    if st.downloaded_dirty {
        st.reload_downloaded();
    }
    // Request pending thumbnails in a small batch, then borrow the current
    // list immutably to avoid cloning every wallpaper on each refresh.
    let pending: Vec<(String, String)> = st
        .items_ref(view)
        .iter()
        .filter(|w| !st.thumbs.contains_key(&w.id) && !st.requested.contains(&w.id))
        .take(8)
        .map(|w| (w.id.clone(), w.thumbs.large.clone()))
        .collect();
    for (id, url) in pending {
        st.spawn_thumb(id, url);
    }
    // Decode local thumbnails for downloaded files off the UI thread.
    let pending_local: Vec<(String, PathBuf)> = st
        .downloaded
        .iter()
        .filter(|d| !st.thumbs.contains_key(&d.key) && !st.requested.contains(&d.key))
        .take(8)
        .map(|d| (d.key.clone(), d.path.clone()))
        .collect();
    for (key, path) in pending_local {
        st.requested.insert(key.clone());
        let tx = st.tx.clone();
        std::thread::spawn(move || {
            let res = std::fs::read(&path)
                .map_err(|e| e.to_string())
                .and_then(|b| decode_image(&b, 480));
            let _ = tx.send(Msg::Thumb(key, res));
        });
    }
    let fav_ids: HashSet<&str> = st.store.favorites.iter().map(|w| w.id.as_str()).collect();
    let cards: Vec<CardData> = {
        let items = st.items_ref(view);
        items
            .iter()
            .map(|w| CardData {
                id: w.id.clone().into(),
                title: wallpaper::file_name(w).into(),
                meta: format!("{} {} {}", w.resolution, w.category, w.ratio).into(),
                image: st.thumbs.get(&w.id).cloned().unwrap_or_default(),
                has_image: st.thumbs.contains_key(&w.id),
                fav: fav_ids.contains(w.id.as_str()),
                selected: st.selected_ids.contains(&w.id),
            })
            .collect()
    };
    let featured_w = st.items_ref(view).first().cloned();
    let mut tags: Vec<String> = Vec::new();
    let mut seen_tags: HashSet<String> = HashSet::new();
    'tag_loop: for w in st.results.iter().chain(st.store.favorites.iter()) {
        for t in &w.tags {
            let name = t.name.trim();
            if !name.is_empty() && seen_tags.insert(name.to_lowercase()) {
                tags.push(name.to_string());
                if tags.len() >= 40 {
                    break 'tag_loop;
                }
            }
        }
    }
    st.tag_suggestions = tags;
    let card_count = cards.len() as i32;
    let same_cards = st.card_ids.len() == cards.len()
        && st.card_ids.iter().zip(cards.iter()).all(|(id, c)| id == c.id.as_str());
    if same_cards && !cards.is_empty() {
        let model = ui.get_cards();
        for (i, card) in cards.into_iter().enumerate() {
            model.set_row_data(i, card);
        }
    } else {
        st.card_ids = cards.iter().map(|c| c.id.to_string()).collect();
        ui.set_cards(ModelRc::new(VecModel::from(cards)));
    }
    ui.set_cards_count(card_count);
    let s = st.s();
    ui.set_status(st.status.clone().into());
    ui.set_loading(st.loading);
    ui.set_page(st.store.filters.page as i32);
    ui.set_last_page(st.last_page as i32);
    ui.set_page_label(
        format!("{} {} {} {}", s.page, st.store.filters.page, s.of, st.last_page).into(),
    );
    ui.set_app_version(env!("CARGO_PKG_VERSION").into());
    ui.set_update_status(st.update_status.clone().into());
    ui.set_update_available(st.pending_update.is_some());
    ui.set_update_progress(st.update_progress.clamp(0.0, 1.0));
    ui.set_update_downloading(st.update_downloading);
    ui.global::<Theme>().set_font_size(st.store.font_size.clamp(10, 20) as i32);
    ui.set_selected_count(st.selected_ids.len() as i32);
    ui.set_auto_rotate(st.store.auto_rotate);
    ui.set_theme_sync(st.store.theme_sync);
    ui.set_target_monitor(st.store.target_monitor);
    ui.set_wallpaper_style(st.store.wallpaper_style.clamp(0, 5));
    ui.set_pref_tab(st.store.pref_tab.clamp(0, 4));
    ui.set_active_title(st.store.active_title.clone().into());
    ui.set_active_meta(st.store.active_meta.clone().into());
    ui.set_monitor_count(st.monitor.2 as i32);
    ui.set_perf_active(
        st.downloads
            .iter()
            .filter(|d| matches!(d.state, DL_QUEUED | DL_RUNNING | DL_PAUSED))
            .count() as i32,
    );
    ui.set_perf_done(st.downloads.iter().filter(|d| d.state == DL_DONE).count() as i32);
    ui.set_perf_failed(
        st.downloads
            .iter()
            .filter(|d| matches!(d.state, DL_FAILED | DL_CANCELED))
            .count() as i32,
    );
    ui.set_perf_favorites(st.store.favorites.len() as i32);
    ui.set_perf_history(st.store.history.len() as i32);
    ui.set_perf_uptime(st.started.elapsed().as_secs().min(i32::MAX as u64) as i32);
    ui.set_monitor_label(if st.monitor.0 > 0 {
        format!(
            "{}: {}x{} • {} {}",
            s.monitor_detected, st.monitor.0, st.monitor.1, st.monitor.2, s.monitor
        )
        .into()
    } else {
        format!("{}: —", s.monitor_detected).into()
    });
    if let Some(w) = featured_w {
        ui.set_featured_title(wallpaper::file_name(&w).into());
        ui.set_featured_meta(format!("{} {} {}", w.resolution, w.category, w.ratio).into());
        ui.set_featured_has_image(st.thumbs.contains_key(&w.id));
        if let Some(img) = st.thumbs.get(&w.id) {
            ui.set_featured_image(img.clone());
        }
    } else {
        ui.set_featured_has_image(false);
    }
    if let Some(w) = &st.selected {
        ui.set_preview_open(true);
        ui.set_preview_title(wallpaper::file_name(w).into());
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
        ui.set_preview_tags(
            w.tags
                .iter()
                .map(|t| t.name.as_str())
                .collect::<Vec<_>>()
                .join(" • ")
                .into(),
        );
        ui.set_preview_tag_list(options(
            w.tags.iter().map(|t| t.name.clone()).collect(),
        ));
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

    // ---- Extended UI state ----
    ui.set_offline(st.store.offline);
    ui.set_theme_auto(st.store.theme_mode == "auto");
    ui.set_close_to_tray(st.store.close_to_tray);
    ui.set_autostart(st.store.autostart);
    ui.set_pause_battery(st.store.pause_on_battery);
    ui.set_ui_font_size(st.store.font_size as i32);
    ui.set_card_size_index(st.store.card_size);
    let source_index = match st.store.rotation_source.as_str() {
        "history" => 1,
        "results" => 2,
        _ => 0,
    };
    ui.set_rotation_source_index(source_index);
    ui.set_account_status(st.account_status.clone().into());
    ui.set_saved_search_names(options(
        st.store.saved_searches.iter().map(|x| x.name.clone()).collect(),
    ));
    ui.set_local_collection_names(options(
        st.store.collections.iter().map(|c| c.name.clone()).collect(),
    ));
    ui.set_remote_collection_names(options(
        st.remote_collections
            .iter()
            .map(|c| format!("{} ({})", c.label, c.count))
            .collect(),
    ));
    ui.set_rotation_profile_names(options(
        st.store.rotation_profiles.iter().map(|p| p.name.clone()).collect(),
    ));
    ui.set_local_files(options(st.local_files.clone()));
    ui.set_tag_suggestions(options(st.tag_suggestions.clone()));
    let dl_cards: Vec<DownloadData> = st
        .downloads
        .iter()
        .rev()
        .take(60)
        .map(|d| {
            let status = match d.state {
                DL_QUEUED => s.dl_queued.to_string(),
                DL_RUNNING => {
                    if d.total > 0 {
                        format!("{} {}%", s.dl_downloading, (d.written * 100 / d.total).min(100))
                    } else {
                        s.dl_downloading.to_string()
                    }
                }
                DL_PAUSED => s.dl_paused.to_string(),
                DL_DONE => {
                    if d.message.is_empty() { s.dl_done.to_string() } else { d.message.clone() }
                }
                DL_FAILED => {
                    if d.message.is_empty() { s.dl_failed.to_string() } else { d.message.clone() }
                }
                _ => s.dl_canceled.to_string(),
            };
            let progress = if d.state == DL_DONE {
                1.0
            } else if d.total > 0 {
                (d.written as f32 / d.total as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            DownloadData {
                id: d.key.clone().into(),
                title: d.title.clone().into(),
                status: status.into(),
                progress,
                active: matches!(d.state, DL_QUEUED | DL_RUNNING | DL_PAUSED),
                paused: d.state == DL_PAUSED,
                finished: d.state == DL_DONE,
                failed: matches!(d.state, DL_FAILED | DL_CANCELED),
                path: d.dest.display().to_string().into(),
            }
        })
        .collect();
    ui.set_downloads_list(ModelRc::new(VecModel::from(dl_cards)));
    let downloaded_cards: Vec<DownloadedData> = st
        .downloaded
        .iter()
        .map(|d| DownloadedData {
            id: d.key.clone().into(),
            title: d.title.clone().into(),
            meta: d.meta.clone().into(),
            image: st.thumbs.get(&d.key).cloned().unwrap_or_default(),
            has_image: st.thumbs.contains_key(&d.key),
        })
        .collect();
    ui.set_downloaded_count(downloaded_cards.len() as i32);
    ui.set_downloaded_list(ModelRc::new(VecModel::from(downloaded_cards)));
    ui.set_toast_text(
        st.toast
            .as_ref()
            .map(|(m, _)| m.clone())
            .unwrap_or_default()
            .into(),
    );
    ui.set_toast_visible(st.toast.is_some());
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
    log::install_panic_hook();
    log::info("Wallina started");
    // Launch-at-login passes --tray: start silently in the background
    // (system tray only) instead of popping the window onto the desktop.
    let start_hidden = std::env::args().skip(1).any(|a| {
        matches!(a.as_str(), "--tray" | "--hidden" | "--minimized" | "--background")
    });
    let ui = AppWindow::new()?;
    let tray = Tray::new().ok();
    let state = Rc::new(RefCell::new(State::new()));
    {
        let st = state.borrow();
        apply_store_theme(&ui, &st.store);
        apply_language(&ui, &st.store.language);
        sync_filters_to_ui(&ui, &st);
        sync_meta_to_ui(&ui, &st);
        ui.set_view(st.store.last_view.clamp(0, 7));
        apply_tray_language(tray.as_ref(), st.s(), st.store.autostart);
        // Rewrite the Run entry so older installs also launch silently in tray.
        if st.store.autostart && !start_hidden {
            let _ = wallpaper::set_autostart(true);
        }
    }
    refresh(&ui, &mut state.borrow_mut());

    // Close button: hide to tray when enabled, otherwise quit cleanly.
    {
        let state_close = state.clone();
        let has_tray = tray.is_some();
        ui.window().on_close_requested(move || {
            match state_close.try_borrow() {
                Ok(st) => {
                    if has_tray && st.store.close_to_tray {
                        log::info("window hidden to tray");
                        slint::CloseRequestResponse::HideWindow
                    } else {
                        st.store.save();
                        let _ = slint::quit_event_loop();
                        slint::CloseRequestResponse::HideWindow
                    }
                }
                Err(_) => slint::CloseRequestResponse::KeepWindowShown,
            }
        });
    }

    // System tray actions.
    if let Some(tray) = tray.as_ref() {
        let win_weak = ui.as_weak();
        tray.on_open_requested(move || {
            if let Some(w) = win_weak.upgrade() {
                let _ = w.show();
            }
        });
        let win_weak = ui.as_weak();
        let st_cl = state.clone();
        tray.on_rotate_requested(move || {
            if let Some(w) = win_weak.upgrade() {
                let mut st = st_cl.borrow_mut();
                if st.rotate_now() {
                    refresh(&w, &mut st);
                }
            }
        });
        let win_weak = ui.as_weak();
        let st_cl = state.clone();
        tray.on_check_update_requested(move || {
            if let Some(w) = win_weak.upgrade() {
                let mut st = st_cl.borrow_mut();
                st.check_update();
                refresh(&w, &mut st);
            }
        });
        let win_weak = ui.as_weak();
        let st_cl = state.clone();
        let tray_weak = tray.as_weak();
        tray.on_autostart_toggled(move || {
            let mut st = st_cl.borrow_mut();
            let v = !st.store.autostart;
            st.store.autostart = v;
            match wallpaper::set_autostart(v) {
                Ok(()) => {
                    st.store.save_async();
                    let msg = st.s().status_saved.to_string();
                    st.status = msg;
                }
                Err(e) => {
                    let msg = format!("{}: {e}", st.s().status_error);
                    st.status = msg.clone();
                    st.notify(msg);
                }
            }
            if let Some(t) = tray_weak.upgrade() {
                t.set_tray_autostart_checked(v);
            }
            if let Some(w) = win_weak.upgrade() {
                refresh(&w, &mut st);
            }
        });
        let st_cl = state.clone();
        tray.on_quit_requested(move || {
            {
                let st = st_cl.borrow();
                st.store.save();
                log::info("quit from tray");
            }
            let _ = slint::quit_event_loop();
        });
    }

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
        st.store.save_async();
        sync_filters_to_ui(ui, st);
    });
    on!(on_nav, |view|, |ui: &AppWindow, _st: &mut State, view: i32| {
        ui.set_view(view);
    });
    on!(on_trending, |ui: &AppWindow, st: &mut State| {
        ui.set_sorting_index(5);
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
        let target = st.items_ref(ui.get_view()).get(i.max(0) as usize).cloned();
        if let Some(w) = target {
            st.request_thumb(&w);
            st.request_preview(&w);
            st.selected = Some(w);
        }
    });
    on!(on_card_set, |i|, |ui: &AppWindow, st: &mut State, i: i32| {
        let target = st.items_ref(ui.get_view()).get(i.max(0) as usize).cloned();
        if let Some(w) = target {
            st.act(w, true);
        }
    });
    on!(on_card_download, |i|, |ui: &AppWindow, st: &mut State, i: i32| {
        let target = st.items_ref(ui.get_view()).get(i.max(0) as usize).cloned();
        if let Some(w) = target {
            st.act(w, false);
        }
    });
    on!(on_card_fav, |i|, |ui: &AppWindow, st: &mut State, i: i32| {
        let target = st.items_ref(ui.get_view()).get(i.max(0) as usize).cloned();
        if let Some(w) = target {
            st.store.toggle_favorite(&w);
            st.store.save_async();
        }
    });
    on!(on_save_settings, |ui: &AppWindow, st: &mut State| {
        read_settings_from_ui(ui, st);
        st.store.save();
        let limit = st.store.cache_limit_mb.saturating_mul(1_048_576);
        std::thread::spawn(move || api::prune_cache(limit));
        let msg = st.s().status_saved.to_string();
        st.status = msg.clone();
        st.notify(msg);
    });
    on!(on_set_theme, |i|, |ui: &AppWindow, st: &mut State, i: i32| {
        let idx = i.clamp(0, 9) as usize;
        st.store.theme = idx;
        if idx < 5 { st.store.light_theme = idx; } else { st.store.dark_theme = idx; }
        st.store.theme_mode = "manual".into();
        st.store.save_async();
        apply_store_theme(ui, &st.store);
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
        st.preview_image = None;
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
            st.store.save_async();
        }
    });
    on!(on_preview_open_wallhaven, |_ui: &AppWindow, st: &mut State| {
        if let Some(w) = &st.selected {
            let url = w.url.clone();
            open_url(&url);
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
        let target = st.items_ref(ui.get_view()).get(i.max(0) as usize).cloned();
        if let Some(w) = target {
            if !st.selected_ids.remove(&w.id) {
                st.selected_ids.insert(w.id);
            }
        }
    });
    on!(on_select_all, |ui: &AppWindow, st: &mut State| {
        let ids: Vec<String> = st
            .items_ref(ui.get_view())
            .iter()
            .map(|w| w.id.clone())
            .collect();
        for id in ids {
            st.selected_ids.insert(id);
        }
    });
    on!(on_clear_selection, |_ui: &AppWindow, st: &mut State| {
        st.selected_ids.clear();
    });
    on!(on_batch_download, |ui: &AppWindow, st: &mut State| {
        let items: Vec<Wallpaper> = {
            let view = ui.get_view();
            st.items_ref(view)
                .iter()
                .filter(|w| st.selected_ids.contains(&w.id))
                .cloned()
                .collect()
        };
        st.batch_download(items);
    });
    on!(on_set_auto_rotate, |v|, |ui: &AppWindow, st: &mut State, v: bool| {
        if let Ok(h) = ui.get_rotate_hours().trim().parse::<u32>() {
            st.store.rotate_hours = h.clamp(1, 720);
        }
        st.store.auto_rotate = v;
        if v && st.store.last_rotate == 0 {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            st.store.last_rotate =
                now.saturating_sub(st.store.rotate_hours as u64 * 3600).saturating_add(60);
        }
        st.store.save_async();
    });
    on!(on_set_theme_sync, |v|, |_ui: &AppWindow, st: &mut State, v: bool| {
        st.store.theme_sync = v;
        if !v {
            st.store.custom_accent.clear();
        }
        st.store.save_async();
    });
    on!(on_set_target_monitor, |i|, |_ui: &AppWindow, st: &mut State, i: i32| {
        st.store.target_monitor = i;
        st.store.save_async();
    });
    on!(on_set_wallpaper_style, |i|, |_ui: &AppWindow, st: &mut State, i: i32| {
        st.store.wallpaper_style = i.clamp(0, 5);
        st.store.save_async();
    });
    on!(on_set_pref_tab, |i|, |_ui: &AppWindow, st: &mut State, i: i32| {
        st.store.pref_tab = i.clamp(0, 4);
        st.store.save_async();
    });
    on!(on_apply_monitor_filter, |ui: &AppWindow, st: &mut State| {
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

    // ---- Language (also refreshes the standalone tray instance) ----
    {
        let weak = ui.as_weak();
        let state = state.clone();
        let tray_weak = tray.as_ref().map(|t| t.as_weak());
        ui.on_set_language(move |lang| {
            let Some(ui) = weak.upgrade() else { return };
            let mut st = state.borrow_mut();
            st.store.language = lang.to_string();
            st.store.save_async();
            let lang = st.store.language.clone();
            apply_language(&ui, &lang);
            if let Some(t) = tray_weak.as_ref().and_then(|w| w.upgrade()) {
                apply_tray_language(Some(&t), st.s(), st.store.autostart);
            }
            refresh(&ui, &mut st);
        });
    }

    // ---- Download manager ----
    on!(on_download_pause, |key|, |_ui: &AppWindow, st: &mut State, key: slint::SharedString| {
        let key = key.to_string();
        if let Some(d) = st.downloads.iter_mut().find(|d| d.key == key) {
            if d.state == DL_RUNNING || d.state == DL_QUEUED {
                d.pause.store(true, Ordering::Relaxed);
                if d.state == DL_QUEUED {
                    d.state = DL_PAUSED;
                    d.resume = true;
                }
            }
        }
    });
    on!(on_download_resume, |key|, |_ui: &AppWindow, st: &mut State, key: slint::SharedString| {
        let key = key.to_string();
        if let Some(d) = st.downloads.iter_mut().find(|d| d.key == key) {
            if matches!(d.state, DL_PAUSED | DL_FAILED | DL_CANCELED) {
                d.pause.store(false, Ordering::Relaxed);
                d.cancel.store(false, Ordering::Relaxed);
                d.state = DL_QUEUED;
                d.resume = true;
                d.message.clear();
                if d.written == 0 {
                    d.total = 0;
                }
            }
        }
        st.pump_downloads();
    });
    on!(on_download_cancel, |key|, |_ui: &AppWindow, st: &mut State, key: slint::SharedString| {
        let key = key.to_string();
        if let Some(d) = st.downloads.iter_mut().find(|d| d.key == key) {
            if matches!(d.state, DL_QUEUED | DL_RUNNING | DL_PAUSED) {
                d.cancel.store(true, Ordering::Relaxed);
                if d.state == DL_QUEUED || d.state == DL_PAUSED {
                    d.state = DL_CANCELED;
                    let _ = std::fs::remove_file(&d.dest);
                }
            }
        }
        st.pump_downloads();
    });
    on!(on_download_open_folder, |key|, |_ui: &AppWindow, st: &mut State, key: slint::SharedString| {
        let key = key.to_string();
        if let Some(d) = st.downloads.iter().find(|d| d.key == key) {
            if let Some(parent) = d.dest.parent() {
                let _ = std::fs::create_dir_all(parent);
                wallpaper::open_folder(parent);
            }
        }
    });

    // ---- Downloaded wallpapers (files saved in the download folder) ----
    on!(on_downloaded_set, |key|, |_ui: &AppWindow, st: &mut State, key: slint::SharedString| {
        let key = key.to_string();
        if let Some(d) = st.downloaded.iter().find(|d| d.key == key).cloned() {
            let tx = st.tx.clone();
            let s = st.s();
            let fa = st.fa();
            let style = st.store.wallpaper_style;
            let monitor = if st.store.target_monitor < 0 {
                None
            } else {
                Some(st.store.target_monitor as usize)
            };
            st.status = s.status_setting.to_string();
            st.store.active_title = d
                .path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| d.title.clone());
            st.store.active_meta = d.meta.clone();
            st.store.save_async();
            let path = d.path.clone();
            std::thread::spawn(move || {
                let msg = match wallpaper::set_wallpaper_monitor(&path, fa, monitor, style) {
                    Ok(()) => format!("{}: {}", s.status_set, path.display()),
                    Err(e) => format!("{}: {e}", s.status_error),
                };
                let _ = tx.send(Msg::Done(msg));
            });
        }
    });
    on!(on_downloaded_open_folder, |_ui: &AppWindow, st: &mut State| {
        let dir = st.store.download_dir();
        let _ = std::fs::create_dir_all(&dir);
        wallpaper::open_folder(&dir);
    });

    // ---- Saved searches, tags, appearance, offline ----
    on!(on_save_search, |ui: &AppWindow, st: &mut State| {
        let s = st.s();
        let typed = ui.get_saved_search_name().trim().to_string();
        let name = if !typed.is_empty() {
            typed
        } else if !st.store.filters.query.trim().is_empty() {
            st.store.filters.query.trim().to_string()
        } else {
            format!("Search {}", st.store.saved_searches.len() + 1)
        };
        st.store.saved_searches.push(storage::SavedSearch {
            name,
            filters: st.store.filters.clone(),
        });
        st.store.save_async();
        ui.set_saved_search_name("".into());
        let msg = s.search_saved.to_string();
        st.status = msg.clone();
        st.notify(msg);
    });
    on!(on_apply_saved_search, |i|, |ui: &AppWindow, st: &mut State, i: i32| {
        if let Some(f) = st.store.saved_searches.get(i.max(0) as usize).map(|x| x.filters.clone()) {
            st.store.filters = f;
            st.store.filters.page = 1;
            sync_filters_to_ui(ui, st);
            ui.set_view(0);
            st.search();
        }
    });
    on!(on_delete_saved_search, |i|, |_ui: &AppWindow, st: &mut State, i: i32| {
        let idx = i.max(0) as usize;
        if idx < st.store.saved_searches.len() {
            st.store.saved_searches.remove(idx);
            st.store.save_async();
        }
    });
    on!(on_tag_clicked, |tag|, |ui: &AppWindow, st: &mut State, tag: slint::SharedString| {
        let tag = tag.trim().trim_start_matches('+').to_string();
        if tag.is_empty() { return; }
        let current = ui.get_query().trim().to_string();
        st.store.filters.query = if current.is_empty() {
            format!("+{tag}")
        } else {
            format!("{current} +{tag}")
        };
        st.store.filters.page = 1;
        sync_filters_to_ui(ui, st);
        ui.set_view(0);
        st.search();
    });
    on!(on_set_card_size, |i|, |ui: &AppWindow, st: &mut State, i: i32| {
        let idx = i.clamp(0, 2);
        st.store.card_size = idx;
        ui.set_card_size_index(idx);
        st.store.save_async();
    });
    on!(on_set_list_mode, |v|, |ui: &AppWindow, st: &mut State, v: bool| {
        st.store.list_mode = v;
        ui.set_list_mode(v);
        st.store.save_async();
    });
    on!(on_set_font_size, |size|, |ui: &AppWindow, st: &mut State, size: i32| {
        let px = size.clamp(10, 20);
        st.store.font_size = px as u32;
        ui.set_ui_font_size(px);
        st.store.save_async();
    });
    on!(on_set_offline, |v|, |ui: &AppWindow, st: &mut State, v: bool| {
        st.store.offline = v;
        st.store.save_async();
        if v && st.results.is_empty() && !st.store.last_results.is_empty() {
            st.results = st.store.last_results.clone();
            st.last_page = st.store.last_page.max(1);
            st.total = st.store.last_total;
            ui.set_view(0);
            st.status = st.s().offline_fallback.to_string();
        }
    });
    on!(on_set_theme_auto, |v|, |ui: &AppWindow, st: &mut State, v: bool| {
        st.store.theme_mode = if v { "auto".into() } else { "manual".into() };
        st.store.save_async();
        apply_store_theme(ui, &st.store);
    });
    on!(on_set_close_to_tray, |v|, |_ui: &AppWindow, st: &mut State, v: bool| {
        st.store.close_to_tray = v;
        st.store.save_async();
    });

    // ---- Autostart (also syncs the tray checkbox) ----
    {
        let weak = ui.as_weak();
        let state = state.clone();
        let tray_weak = tray.as_ref().map(|t| t.as_weak());
        ui.on_set_autostart(move |v| {
            let Some(ui) = weak.upgrade() else { return };
            let mut st = state.borrow_mut();
            st.store.autostart = v;
            match wallpaper::set_autostart(v) {
                Ok(()) => {
                    st.store.save_async();
                    let s = st.s().status_saved.to_string();
                    st.status = s;
                }
                Err(e) => {
                    let msg = format!("{}: {e}", st.s().status_error);
                    st.status = msg.clone();
                    st.notify(msg);
                }
            }
            if let Some(t) = tray_weak.as_ref().and_then(|w| w.upgrade()) {
                t.set_tray_autostart_checked(v);
            }
            refresh(&ui, &mut st);
        });
    }

    // ---- Local library ----
    on!(on_scan_library, |ui: &AppWindow, st: &mut State| {
        let dir = ui.get_library_dir().trim().to_string();
        st.store.library_dir = dir.clone();
        st.store.save_async();
        if dir.is_empty() {
            let m = st.s().no_library.to_string();
            st.status = m.clone();
            st.notify(m);
        } else {
            let tx = st.tx.clone();
            let m = format!("{}…", st.s().scan_library);
            st.status = m;
            std::thread::spawn(move || {
                let res = std::panic::catch_unwind(|| wallpaper::scan_images(std::path::Path::new(&dir)))
                    .map_err(|_| "scan failed".to_string());
                let _ = tx.send(Msg::LocalScan(res));
            });
        }
    });
    on!(on_set_local_file, |i|, |_ui: &AppWindow, st: &mut State, i: i32| {
        if let Some(p) = st.local_files.get(i.max(0) as usize).cloned() {
            let tx = st.tx.clone();
            let s = st.s();
            let fa = st.fa();
            let style = st.store.wallpaper_style;
            let monitor = if st.store.target_monitor < 0 {
                None
            } else {
                Some(st.store.target_monitor as usize)
            };
            st.status = s.status_setting.to_string();
            let path_now = PathBuf::from(&p);
            st.store.active_title = path_now
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| p.clone());
            st.store.active_meta = s.local_library.to_string();
            st.store.save_async();
            std::thread::spawn(move || {
                let path = PathBuf::from(&p);
                let msg = match wallpaper::set_wallpaper_monitor(&path, fa, monitor, style) {
                    Ok(()) => format!("{}: {}", s.status_set, path.display()),
                    Err(e) => format!("{}: {e}", s.status_error),
                };
                let _ = tx.send(Msg::Done(msg));
            });
        }
    });

    // ---- Collections (local + Wallhaven account sync) ----
    on!(on_save_collection, |ui: &AppWindow, st: &mut State| {
        let s = st.s();
        let typed = ui.get_collection_name().trim().to_string();
        let name = if typed.is_empty() {
            format!("Collection {}", st.store.collections.len() + 1)
        } else {
            typed
        };
        let mut items = st.items_ref(ui.get_view()).to_vec();
        if items.is_empty() && ui.get_view() != 1 {
            items = st.store.favorites.clone();
        }
        if items.is_empty() {
            let m = s.no_collections.to_string();
            st.notify(m);
            return;
        }
        st.store.collections.push(storage::LocalCollection {
            name,
            wallpapers: items,
        });
        st.store.save_async();
        ui.set_collection_name("".into());
        let msg = s.collection_saved.to_string();
        st.status = msg.clone();
        st.notify(msg);
    });
    on!(on_apply_local_collection, |i|, |ui: &AppWindow, st: &mut State, i: i32| {
        if let Some(c) = st.store.collections.get(i.max(0) as usize).cloned() {
            st.results = c.wallpapers;
            st.total = st.results.len() as u64;
            st.last_page = 1;
            st.selected_ids.clear();
            st.selected = None;
            st.preview_image = None;
            st.store.last_results = st.results.iter().take(120).cloned().collect();
            st.store.last_total = st.total;
            st.store.last_page = 1;
            st.store.save_async();
            ui.set_view(0);
            st.status = c.name.clone();
            st.notify(c.name);
        }
    });
    on!(on_delete_local_collection, |i|, |_ui: &AppWindow, st: &mut State, i: i32| {
        let idx = i.max(0) as usize;
        if idx < st.store.collections.len() {
            st.store.collections.remove(idx);
            st.store.save_async();
        }
    });
    on!(on_check_account, |ui: &AppWindow, st: &mut State| {
        read_filters_from_ui(ui, st);
        st.store.save_async();
        let key = st.store.api_key.clone();
        if key.trim().is_empty() {
            let m = format!("{}: {}", st.s().account_failed, st.s().api_key);
            st.account_status = m.clone();
            st.notify(m);
            return;
        }
        let tx = st.tx.clone();
        st.account_status = format!("{}…", st.s().check_account);
        std::thread::spawn(move || {
            let res = api::account_username(&key).map_err(|e| e.to_string());
            let _ = tx.send(Msg::Account(res));
        });
    });
    on!(on_load_remote_collections, |_ui: &AppWindow, st: &mut State| {
        let key = st.store.api_key.clone();
        let user = st.store.username.clone();
        if key.trim().is_empty() || user.trim().is_empty() {
            let m = format!("{}: {}", st.s().account_failed, st.s().check_account);
            st.notify(m);
            return;
        }
        let tx = st.tx.clone();
        st.status = format!("{}…", st.s().remote_collections);
        std::thread::spawn(move || {
            let res = api::remote_collections(&key, &user).map_err(|e| e.to_string());
            let _ = tx.send(Msg::RemoteCollections(res));
        });
    });
    on!(on_load_remote_collection, |i|, |_ui: &AppWindow, st: &mut State, i: i32| {
        if let Some(c) = st.remote_collections.get(i.max(0) as usize).cloned() {
            let key = st.store.api_key.clone();
            let user = st.store.username.clone();
            let tx = st.tx.clone();
            st.status = format!("{}: {}…", st.s().loading, c.label);
            std::thread::spawn(move || {
                let res = api::remote_collection_wallpapers(&key, &user, c.id).map_err(|e| e.to_string());
                let _ = tx.send(Msg::RemoteWallpapers(c.label, res));
            });
        }
    });

    // ---- Smart rotation schedule & profiles ----
    on!(on_set_rotation_source, |i|, |_ui: &AppWindow, st: &mut State, i: i32| {
        st.store.rotation_source = match i {
            1 => "history".into(),
            2 => "results".into(),
            _ => "favorites".into(),
        };
        st.store.save_async();
    });
    on!(on_save_rotation_profile, |ui: &AppWindow, st: &mut State| {
        read_settings_from_ui(ui, st);
        let typed = ui.get_profile_name().trim().to_string();
        let name = if typed.is_empty() {
            format!("Profile {}", st.store.rotation_profiles.len() + 1)
        } else {
            typed
        };
        let source = match ui.get_rotation_source_index() {
            1 => "history".to_string(),
            2 => "results".to_string(),
            _ => "favorites".to_string(),
        };
        st.store.rotation_profiles.push(storage::RotationProfile {
            name,
            source,
            hours: st.store.rotate_hours,
            from_hour: st.store.rotate_from,
            to_hour: st.store.rotate_to,
        });
        st.store.save_async();
        ui.set_profile_name("".into());
        let msg = st.s().status_saved.to_string();
        st.status = msg.clone();
        st.notify(msg);
    });
    on!(on_apply_rotation_profile, |i|, |ui: &AppWindow, st: &mut State, i: i32| {
        if let Some(p) = st.store.rotation_profiles.get(i.max(0) as usize).cloned() {
            st.store.rotation_source = p.source;
            st.store.rotate_hours = p.hours.clamp(1, 720);
            st.store.rotate_from = p.from_hour.min(23);
            st.store.rotate_to = p.to_hour.min(24);
            st.store.save_async();
            sync_meta_to_ui(ui, st);
            let msg = st.s().status_saved.to_string();
            st.status = msg.clone();
            st.notify(msg);
        }
    });
    on!(on_delete_rotation_profile, |i|, |_ui: &AppWindow, st: &mut State, i: i32| {
        let idx = i.max(0) as usize;
        if idx < st.store.rotation_profiles.len() {
            st.store.rotation_profiles.remove(idx);
            st.store.save_async();
        }
    });

    // ---- Logs & advanced preview actions ----
    on!(on_open_logs, |_ui: &AppWindow, _st: &mut State| {
        log::info("opening log folder");
        wallpaper::open_folder(&log::log_dir());
    });
    on!(on_preview_copy_link, |_ui: &AppWindow, st: &mut State| {
        if let Some(w) = &st.selected {
            let url = w.url.clone();
            wallpaper::copy_text(&url);
            let msg = st.s().copied.to_string();
            st.notify(msg);
        }
    });
    on!(on_preview_open_source, |_ui: &AppWindow, st: &mut State| {
        if let Some(w) = &st.selected {
            let target = if w.source.trim().is_empty() { w.url.clone() } else { w.source.clone() };
            open_url(&target);
        }
    });
    on!(on_preview_similar, |ui: &AppWindow, st: &mut State| {
        if let Some(w) = st.selected.clone() {
            st.store.filters.query = format!("like:{}", w.id);
            st.store.filters.exclude_tags.clear();
            st.store.filters.page = 1;
            sync_filters_to_ui(ui, st);
            ui.set_view(0);
            st.search();
        }
    });
    on!(on_preview_more_color, |ui: &AppWindow, st: &mut State| {
        if let Some(w) = st.selected.clone() {
            if let Some(hex) = w.colors.first() {
                st.store.filters.color = hex.trim().trim_start_matches('#').to_string();
                st.store.filters.page = 1;
                sync_filters_to_ui(ui, st);
                ui.set_view(0);
                st.search();
            }
        }
    });
    on!(on_preview_tag, |tag|, |ui: &AppWindow, st: &mut State, tag: slint::SharedString| {
        let tag = tag.trim().trim_start_matches('+').to_string();
        if tag.is_empty() { return; }
        let current = ui.get_query().trim().to_string();
        st.store.filters.query = if current.is_empty() {
            format!("+{tag}")
        } else {
            format!("{current} +{tag}")
        };
        st.store.filters.page = 1;
        sync_filters_to_ui(ui, st);
        ui.set_view(0);
        st.search();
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
                let changed = st.poll();
                let hour = wallpaper::local_hour();
                let theme_due = st.store.theme_mode == "auto" && hour != st.last_hour;
                if theme_due {
                    st.last_hour = hour;
                }
                if changed || theme_due {
                    if let Some(ui) = weak.upgrade() {
                        if theme_due {
                            apply_store_theme(&ui, &st.store);
                        }
                        if changed {
                            ui.set_seed(st.store.filters.seed.clone().into());
                            refresh(&ui, &mut st);
                        }
                        if st.quit_after_update {
                            log::info("closing for installer");
                            let _ = ui.hide();
                            let _ = slint::quit_event_loop();
                        }
                    }
                }
            },
        );
    }

    // Launch-at-login passes --tray: start silently in the background
    // (system tray only) instead of popping the window onto the desktop.
    if start_hidden && tray.is_some() {
        // The window is never shown here; the tray "Open Wallina" action shows it on demand.
        log::info("starting hidden in tray");
        slint::run_event_loop_until_quit()
    } else {
        ui.run()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn active_hours_ranges() {
        assert!(in_active_hours(0, 24, 12));
        assert!(in_active_hours(8, 8, 3)); // equal = always active
        assert!(in_active_hours(9, 17, 9));
        assert!(!in_active_hours(9, 17, 17));
        assert!(!in_active_hours(9, 17, 3));
        assert!(in_active_hours(22, 6, 23));
        assert!(in_active_hours(22, 6, 5));
        assert!(!in_active_hours(22, 6, 12));
    }
}
