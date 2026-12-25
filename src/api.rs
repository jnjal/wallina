use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
use crate::filters::Filters;

static CLIENT: OnceLock<reqwest::blocking::Client> = OnceLock::new();

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Thumbs { pub large: String, pub original: String, pub small: String }
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Wallpaper {
    pub id: String, pub url: String, #[serde(default)] pub short_url: String,
    #[serde(default)] pub views: u64, #[serde(default)] pub favorites: u64,
    #[serde(default)] pub source: String, #[serde(default)] pub purity: String,
    #[serde(default)] pub category: String, #[serde(default)] pub dimension_x: u32,
    #[serde(default)] pub dimension_y: u32, #[serde(default)] pub resolution: String,
    #[serde(default)] pub ratio: String, #[serde(default)] pub file_size: u64,
    #[serde(default)] pub file_type: String, #[serde(default)] pub created_at: String,
    #[serde(default)] pub colors: Vec<String>, pub path: String, pub thumbs: Thumbs,
}
#[derive(Debug, Deserialize, Default)]
pub struct Meta { #[serde(default)] pub current_page: u32, #[serde(default)] pub last_page: u32,
    #[serde(default)] pub per_page: u32, #[serde(default)] pub total: u64, #[serde(default)] pub seed: Option<String> }
#[derive(Debug, Deserialize)]
pub struct SearchResponse { pub data: Vec<Wallpaper>, #[serde(default)] pub meta: Meta }

pub fn client() -> Result<reqwest::blocking::Client, String> {
    if let Some(c) = CLIENT.get() {
        return Ok(c.clone());
    }
    let c = reqwest::blocking::Client::builder()
        .user_agent("wallina/0.2.0 (Rust Slint)")
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;
    Ok(CLIENT.get_or_init(|| c).clone())
}
pub fn search(filters: &Filters, api_key: &str, fa: bool) -> Result<SearchResponse, String> {
    let t = |fa_s: &'static str, en_s: &'static str| if fa { fa_s } else { en_s };
    if filters.categories() == "000" { return Err(t("دست‌کم یک دسته انتخاب کن.","Select at least one category.").into()); }
    if filters.purity() == "000" { return Err(t("دست‌کم یک سطح purity انتخاب کن.","Select at least one purity level.").into()); }
    if (filters.sketchy || filters.nsfw) && api_key.trim().is_empty() {
        // Wallhaven allows sketchy anonymously in some cases, nsfw needs key; warn only for nsfw.
        if filters.nsfw { return Err(t("برای NSFW کلید API وال‌هیون لازم است؛ در تنظیمات واردش کن.","NSFW needs a Wallhaven API key; add it in Settings.").into()); }
    }
    let resp = client()?.get(filters.url(api_key)).send().map_err(|e| format!("{}: {e}", t("خطای شبکه","Network error")))?;
    let status = resp.status();
    let text = resp.text().map_err(|e| e.to_string())?;
    if !status.is_success() { return Err(format!("{} ({status}): {}", t("وال‌هیون خطا داد","Wallhaven error"), text.chars().take(300).collect::<String>())); }
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", t("پاسخ وال‌هیون خوانده نشد","Could not parse Wallhaven response")))
}
/// Idea 1: download through the on-disk cache; repeat views are instant
/// and work offline. Cache files are keyed by wallpaper id + kind.
pub fn download_cached(url: &str, id: &str, kind: &str) -> Result<Vec<u8>, String> {
    let safe: String = id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    let path = crate::storage::Store::cache_dir().join(format!("{kind}-{safe}.img"));
    if let Ok(bytes) = std::fs::read(&path) {
        if !bytes.is_empty() { return Ok(bytes); }
    }
    let bytes = download_bytes(url)?;
    let _ = std::fs::write(&path, &bytes);
    Ok(bytes)
}

/// Keep the cache bounded: drop oldest files beyond `max` entries.
pub fn prune_cache(max: usize) {
    let dir = crate::storage::Store::cache_dir();
    let mut files: Vec<(std::time::SystemTime, std::path::PathBuf)> = std::fs::read_dir(&dir)
        .map(|rd| rd.flatten().filter_map(|e| {
            let m = e.metadata().ok()?;
            Some((m.modified().ok()?, e.path()))
        }).collect())
        .unwrap_or_default();
    if files.len() > max {
        files.sort();
        let excess = files.len() - max;
        for (_, p) in files.into_iter().take(excess) {
            let _ = std::fs::remove_file(p);
        }
    }
}

pub fn download_bytes(url: &str) -> Result<Vec<u8>, String> {
    let resp = client()?.get(url).send().map_err(|e| e.to_string())?;
    if !resp.status().is_success() { return Err(format!("دانلود ناموفق: {}", resp.status())); }
    Ok(resp.bytes().map_err(|e| e.to_string())?.to_vec())
}
