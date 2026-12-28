use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use crate::{api::Wallpaper, filters::Filters, secret, theme};

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct SavedSearch { pub name: String, pub filters: Filters }

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct LocalCollection { pub name: String, pub wallpapers: Vec<Wallpaper> }

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct RotationProfile {
    pub name: String,
    pub source: String,
    pub hours: u32,
    pub from_hour: u32,
    pub to_hour: u32,
}

/// Same on-disk shape as the Slint version (store.json), so existing users
/// keep favorites/history/settings after upgrading to 0.3.0.
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Store {
    #[serde(default = "d_language")] pub language: String,
    #[serde(default = "d_theme")] pub theme: usize,
    #[serde(default)] pub api_key: String,
    #[serde(default)] pub download_dir: String,
    #[serde(default)] pub filters: Filters,
    #[serde(default)] pub favorites: Vec<Wallpaper>,
    #[serde(default)] pub history: Vec<Wallpaper>,
    #[serde(default)] pub downloaded: Vec<Wallpaper>,
    #[serde(default)] pub auto_rotate: bool,
    #[serde(default = "d_rotate_hours")] pub rotate_hours: u32,
    #[serde(default)] pub last_rotate: u64,
    #[serde(default)] pub rotate_index: usize,
    #[serde(default)] pub theme_sync: bool,
    #[serde(default)] pub custom_accent: String,
    #[serde(default = "d_monitor")] pub target_monitor: i32,
    #[serde(default)] pub saved_searches: Vec<SavedSearch>,
    #[serde(default)] pub collections: Vec<LocalCollection>,
    #[serde(default)] pub username: String,
    #[serde(default)] pub library_dir: String,
    #[serde(default = "d_cache_mb")] pub cache_limit_mb: u64,
    #[serde(default = "d_true")] pub close_to_tray: bool,
    #[serde(default)] pub autostart: bool,
    #[serde(default)] pub offline: bool,
    #[serde(default)] pub last_results: Vec<Wallpaper>,
    #[serde(default)] pub last_total: u64,
    #[serde(default)] pub last_page: u32,
    #[serde(default = "d_theme_mode")] pub theme_mode: String,
    #[serde(default = "d_light_theme")] pub light_theme: usize,
    #[serde(default = "d_dark_theme")] pub dark_theme: usize,
    #[serde(default = "d_font_size")] pub font_size: u32,
    #[serde(default = "d_card_size")] pub card_size: i32,
    #[serde(default = "d_rotation_source")] pub rotation_source: String,
    #[serde(default)] pub rotate_from: u32,
    #[serde(default = "d_hour_end")] pub rotate_to: u32,
    #[serde(default)] pub pause_on_battery: bool,
    #[serde(default)] pub rotation_profiles: Vec<RotationProfile>,
    #[serde(default)] pub list_mode: bool,
    #[serde(default)] pub last_view: i32,
    #[serde(default)] pub pref_tab: i32,
    #[serde(default)] pub wallpaper_style: i32,
    #[serde(default)] pub active_title: String,
    #[serde(default)] pub active_meta: String,
}

fn d_language() -> String { "fa".into() }
fn d_theme() -> usize { theme::DEFAULT_THEME }
fn d_rotate_hours() -> u32 { 6 }
fn d_monitor() -> i32 { -1 }
fn d_cache_mb() -> u64 { 512 }
fn d_true() -> bool { true }
fn d_theme_mode() -> String { "manual".into() }
fn d_light_theme() -> usize { 0 }
fn d_dark_theme() -> usize { 1 }
fn d_font_size() -> u32 { 13 }
fn d_card_size() -> i32 { 1 }
fn d_rotation_source() -> String { "favorites".into() }
fn d_hour_end() -> u32 { 24 }

impl Store {
    pub fn path() -> PathBuf {
        static PATH: OnceLock<PathBuf> = OnceLock::new();
        PATH.get_or_init(|| {
            if let Some(d) = directories::ProjectDirs::from("ir", "jnjal", "wallina") {
                let _ = std::fs::create_dir_all(d.config_dir());
                d.config_dir().join("store.json")
            } else {
                PathBuf::from("wallhaven-store.json")
            }
        }).clone()
    }

    pub fn load() -> Self {
        let mut s: Self = std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            // No store yet: parse "{}" so serde field defaults apply
            // (dark theme, fa, cache limit, ...), not derive(Default) zeros.
            .unwrap_or_else(|| serde_json::from_str("{}").unwrap_or_default());
        if s.language != "en" { s.language = "fa".into(); }
        // Migrate old 10 color themes to the light/dark pair.
        s.theme = theme::migrate(s.theme);
        s.light_theme = 0;
        s.dark_theme = 1;
        s.custom_accent.clear();
        s.theme_sync = false;
        if s.theme_mode != "auto" { s.theme_mode = "manual".into(); }
        if s.rotation_source.is_empty() { s.rotation_source = d_rotation_source(); }
        s.font_size = s.font_size.clamp(10, 20);
        s.card_size = s.card_size.clamp(0, 2);
        s.cache_limit_mb = s.cache_limit_mb.clamp(64, 16_384);
        s.rotate_to = s.rotate_to.min(24);
        s.rotate_from = s.rotate_from.min(24);
        s.wallpaper_style = s.wallpaper_style.clamp(0, 5);
        if let Some(plain) = secret::unprotect(&s.api_key) {
            s.api_key = plain;
        }
        s
    }

    fn serialized(&self) -> String {
        let mut v = serde_json::to_value(self).unwrap_or_default();
        let protected = if self.api_key.trim().is_empty() {
            String::new()
        } else {
            secret::protect(self.api_key.trim())
        };
        if let Some(obj) = v.as_object_mut() {
            obj.insert("api_key".into(), serde_json::Value::String(protected));
        }
        serde_json::to_string_pretty(&v).unwrap_or_default()
    }

    pub fn save(&self) { write_atomic(&self.serialized()); }

    pub fn save_async(&self) {
        static TX: OnceLock<Mutex<Sender<String>>> = OnceLock::new();
        let tx = TX.get_or_init(|| {
            let (tx, rx) = channel::<String>();
            std::thread::spawn(move || {
                while let Ok(mut latest) = rx.recv() {
                    while let Ok(next) = rx.try_recv() { latest = next; }
                    while let Ok(next) = rx.recv_timeout(std::time::Duration::from_millis(180)) {
                        latest = next;
                        while let Ok(next) = rx.try_recv() { latest = next; }
                    }
                    write_atomic(&latest);
                }
            });
            Mutex::new(tx)
        });
        if let Ok(tx) = tx.lock() {
            let _ = tx.send(self.serialized());
        }
    }

    pub fn cache_dir() -> PathBuf {
        static CACHE: OnceLock<PathBuf> = OnceLock::new();
        CACHE.get_or_init(|| {
            if let Some(d) = directories::ProjectDirs::from("ir", "jnjal", "wallina") {
                let dir = d.cache_dir().join("images");
                let _ = std::fs::create_dir_all(&dir);
                dir
            } else {
                PathBuf::from("wallina-cache")
            }
        }).clone()
    }

    pub fn download_dir(&self) -> PathBuf {
        if !self.download_dir.trim().is_empty() {
            return PathBuf::from(self.download_dir.trim());
        }
        if let Some(u) = directories::UserDirs::new() {
            if let Some(p) = u.picture_dir() { return p.join("Wallina"); }
            return u.home_dir().join("Pictures").join("Wallina");
        }
        PathBuf::from("Wallina")
    }

    pub fn toggle_favorite(&mut self, w: &Wallpaper) -> bool {
        if let Some(i) = self.favorites.iter().position(|x| x.id == w.id) {
            self.favorites.remove(i);
            false
        } else {
            self.favorites.insert(0, w.clone());
            true
        }
    }
    pub fn is_favorite(&self, id: &str) -> bool { self.favorites.iter().any(|x| x.id == id) }
    pub fn push_history(&mut self, w: &Wallpaper) {
        self.history.retain(|x| x.id != w.id);
        self.history.insert(0, w.clone());
        self.history.truncate(200);
    }
    pub fn push_downloaded(&mut self, w: &Wallpaper) {
        self.downloaded.retain(|x| x.id != w.id);
        self.downloaded.insert(0, w.clone());
        self.downloaded.truncate(200);
    }
}

fn write_atomic(data: &str) {
    let path = Store::path();
    let tmp = path.with_extension("json.tmp");
    let ok = std::fs::File::create(&tmp)
        .and_then(|mut f| { f.write_all(data.as_bytes())?; f.flush() })
        .is_ok()
        && std::fs::rename(&tmp, &path).is_ok();
    if !ok {
        let _ = std::fs::write(&path, data);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fav_history_downloaded() {
        let mut s = Store::default();
        let w = Wallpaper { id: "a".into(), ..Default::default() };
        assert!(s.toggle_favorite(&w));
        assert!(s.is_favorite("a"));
        assert!(!s.toggle_favorite(&w));
        s.push_history(&w);
        s.push_history(&w);
        assert_eq!(s.history.len(), 1);
        let w2 = Wallpaper { id: "b".into(), ..Default::default() };
        s.push_downloaded(&w);
        s.push_downloaded(&w2);
        s.push_downloaded(&w);
        assert_eq!(s.downloaded.len(), 2);
        assert_eq!(s.downloaded[0].id, "a");
    }
}
