use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::OnceLock;
use crate::{api::Wallpaper, filters::Filters};

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Store {
    #[serde(default = "default_language")]
    pub language: String,
    #[serde(default = "default_theme")]
    pub theme: usize,
    pub api_key: String,
    pub download_dir: String,
    pub filters: Filters,
    pub favorites: Vec<Wallpaper>,
    pub history: Vec<Wallpaper>,
    /// Idea 4: rotate wallpaper from favorites every N hours.
    #[serde(default)]
    pub auto_rotate: bool,
    #[serde(default = "default_rotate_hours")]
    pub rotate_hours: u32,
    #[serde(default)]
    pub last_rotate: u64,
    #[serde(default)]
    pub rotate_index: usize,
    /// Idea 5: sync accent/theme with the chosen wallpaper's colors.
    #[serde(default)]
    pub theme_sync: bool,
    #[serde(default)]
    pub custom_accent: String,
    /// Idea 9: -1 = all monitors, otherwise monitor index.
    #[serde(default = "default_monitor")]
    pub target_monitor: i32,
}
fn default_rotate_hours() -> u32 { 6 }
fn default_monitor() -> i32 { -1 }
fn default_language() -> String { "fa".into() }
fn default_theme() -> usize { 5 }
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
        })
        .clone()
    }
    pub fn load() -> Self {
        let mut s: Self = std::fs::read_to_string(Self::path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        if s.language != "en" { s.language = "fa".into(); }
        if s.theme >= 10 { s.theme = default_theme(); }
        s
    }
    pub fn save(&self) {
        if let Ok(s) = serde_json::to_string_pretty(self) { let _ = std::fs::write(Self::path(), s); }
    }
    /// Idea 1: on-disk thumbnail/preview cache directory.
    pub fn cache_dir() -> PathBuf {
        static CACHE: OnceLock<PathBuf> = OnceLock::new();
        CACHE
            .get_or_init(|| {
                if let Some(d) = directories::ProjectDirs::from("ir", "jnjal", "wallina") {
                    let dir = d.cache_dir().join("images");
                    let _ = std::fs::create_dir_all(&dir);
                    dir
                } else {
                    PathBuf::from("wallina-cache")
                }
            })
            .clone()
    }
    pub fn download_dir(&self) -> PathBuf {
        if !self.download_dir.trim().is_empty() { return PathBuf::from(self.download_dir.trim()); }
        if let Some(u) = directories::UserDirs::new() {
            if let Some(p) = u.picture_dir() { return p.join("Wallina"); }
            return u.home_dir().join("Pictures").join("Wallina");
        }
        PathBuf::from("Wallina")
    }
    pub fn toggle_favorite(&mut self, w: &Wallpaper) -> bool {
        if let Some(i) = self.favorites.iter().position(|x| x.id == w.id) { self.favorites.remove(i); false }
        else { self.favorites.insert(0, w.clone()); true }
    }
    pub fn is_favorite(&self, id: &str) -> bool { self.favorites.iter().any(|x| x.id == id) }
    pub fn push_history(&mut self, w: &Wallpaper) {
        self.history.retain(|x| x.id != w.id);
        self.history.insert(0, w.clone());
        self.history.truncate(200);
    }
}
#[cfg(test)]
mod tests { use super::*; #[test] fn fav_history() { let mut s=Store::default(); let w=Wallpaper{id:"a".into(),..Default::default()}; assert!(s.toggle_favorite(&w)); assert!(s.is_favorite("a")); assert!(!s.toggle_favorite(&w)); s.push_history(&w); s.push_history(&w); assert_eq!(s.history.len(),1); } }
