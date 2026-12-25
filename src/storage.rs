use serde::{Deserialize, Serialize};
use std::path::PathBuf;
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
}
fn default_language() -> String { "fa".into() }
fn default_theme() -> usize { 5 }
impl Store {
    pub fn path() -> PathBuf {
        if let Some(d) = directories::ProjectDirs::from("ir", "jnjal", "wallina") {
            let _ = std::fs::create_dir_all(d.config_dir());
            return d.config_dir().join("store.json");
        }
        PathBuf::from("wallhaven-store.json")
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
