use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use crate::filters::Filters;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct Thumbs { pub large: String, pub original: String, pub small: String }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct Tag {
    #[serde(default)] pub id: u32,
    #[serde(default)] pub name: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct Wallpaper {
    pub id: String,
    pub url: String,
    #[serde(default)] pub short_url: String,
    #[serde(default)] pub views: u64,
    #[serde(default)] pub favorites: u64,
    #[serde(default)] pub source: String,
    #[serde(default)] pub purity: String,
    #[serde(default)] pub category: String,
    #[serde(default)] pub dimension_x: u32,
    #[serde(default)] pub dimension_y: u32,
    #[serde(default)] pub resolution: String,
    #[serde(default)] pub ratio: String,
    #[serde(default)] pub file_size: u64,
    #[serde(default)] pub file_type: String,
    #[serde(default)] pub created_at: String,
    #[serde(default)] pub colors: Vec<String>,
    #[serde(default)] pub tags: Vec<Tag>,
    pub path: String,
    pub thumbs: Thumbs,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct Meta {
    #[serde(default)] pub current_page: u32,
    #[serde(default)] pub last_page: u32,
    #[serde(default)] pub per_page: u32,
    #[serde(default)] pub total: u64,
    #[serde(default)] pub seed: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct SearchResponse { pub data: Vec<Wallpaper>, #[serde(default)] pub meta: Meta }

#[derive(Clone, Debug, Deserialize, Default)]
pub struct RemoteCollection {
    #[serde(default)] pub id: u64,
    #[serde(default)] pub label: String,
    #[serde(default)] pub count: u64,
}

pub enum DlEvent {
    Progress(u64, u64),
    Paused(u64),
    Canceled,
    Done,
    Failed(String),
}

static CLIENT: OnceLock<reqwest::blocking::Client> = OnceLock::new();
static DL_CLIENT: OnceLock<reqwest::blocking::Client> = OnceLock::new();

pub fn client() -> Result<reqwest::blocking::Client, String> {
    if let Some(c) = CLIENT.get() { return Ok(c.clone()); }
    let c = reqwest::blocking::Client::builder()
        .user_agent("Wallina/0.3.1 (Windows; Rust Dioxus)")
        .connect_timeout(std::time::Duration::from_secs(15))
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())?;
    Ok(CLIENT.get_or_init(|| c).clone())
}

fn download_client() -> Result<reqwest::blocking::Client, String> {
    if let Some(c) = DL_CLIENT.get() { return Ok(c.clone()); }
    let c = reqwest::blocking::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0 Safari/537.36 Wallina/0.3.1")
        .connect_timeout(std::time::Duration::from_secs(20))
        .timeout(std::time::Duration::from_secs(600))
        .build()
        .map_err(|e| e.to_string())?;
    Ok(DL_CLIENT.get_or_init(|| c).clone())
}

fn dl_headers(mut req: reqwest::blocking::RequestBuilder, url: &str) -> reqwest::blocking::RequestBuilder {
    req = req
        .header("Accept", "image/avif,image/webp,image/apng,image/*,*/*;q=0.8")
        .header("Accept-Language", "en-US,en;q=0.9");
    if url.contains("wallhaven") {
        req = req.header("Referer", "https://wallhaven.cc/");
    }
    req
}

pub fn search(filters: &Filters, api_key: &str, fa: bool) -> Result<SearchResponse, String> {
    let t = |a: &'static str, b: &'static str| if fa { a } else { b };
    if filters.categories() == "000" {
        return Err(t("دست‌کم یک دسته انتخاب کن.", "Select at least one category.").into());
    }
    if filters.purity() == "000" {
        return Err(t("دست‌کم یک سطح purity انتخاب کن.", "Select at least one purity level.").into());
    }
    if filters.nsfw && api_key.trim().is_empty() {
        return Err(t("برای NSFW کلید API وال‌هیون لازم است؛ در تنظیمات واردش کن.",
                     "NSFW needs a Wallhaven API key; add it in Settings.").into());
    }
    let resp = client()?.get(filters.url(api_key)).send()
        .map_err(|e| format!("{}: {e}", t("خطای شبکه", "Network error")))?;
    let status = resp.status();
    let text = resp.text().map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(format!("{} ({status}): {}", t("وال‌هیون خطا داد", "Wallhaven error"),
                           text.chars().take(300).collect::<String>()));
    }
    serde_json::from_str(&text)
        .map_err(|e| format!("{}: {e}", t("پاسخ وال‌هیون خوانده نشد", "Could not parse Wallhaven response")))
}

pub fn account_username(api_key: &str) -> Result<String, String> {
    let key = api_key.trim();
    if key.is_empty() { return Err("API key is empty".into()); }
    let resp = client()?.get("https://wallhaven.cc/api/v1/settings")
        .query(&[("apikey", key)]).send().map_err(|e| e.to_string())?;
    if !resp.status().is_success() { return Err(format!("HTTP {}", resp.status())); }
    let v: serde_json::Value = resp.json().map_err(|e| e.to_string())?;
    Ok(v.get("data").and_then(|d| d.get("username")).and_then(|u| u.as_str())
        .unwrap_or("user").to_string())
}

pub fn remote_collections(api_key: &str, username: &str) -> Result<Vec<RemoteCollection>, String> {
    #[derive(Deserialize, Default)]
    struct ListResponse { #[serde(default)] data: Vec<RemoteCollection> }
    let resp = client()?
        .get(format!("https://wallhaven.cc/api/v1/collections/{username}"))
        .query(&[("apikey", api_key.trim())]).send().map_err(|e| e.to_string())?;
    if !resp.status().is_success() { return Err(format!("HTTP {}", resp.status())); }
    let parsed: ListResponse = resp.json().map_err(|e| e.to_string())?;
    Ok(parsed.data)
}

pub fn remote_collection_wallpapers(api_key: &str, username: &str, id: u64) -> Result<SearchResponse, String> {
    let resp = client()?
        .get(format!("https://wallhaven.cc/api/v1/collections/{username}/{id}"))
        .query(&[("apikey", api_key.trim()), ("page", "1")])
        .send().map_err(|e| e.to_string())?;
    if !resp.status().is_success() { return Err(format!("HTTP {}", resp.status())); }
    resp.json().map_err(|e| e.to_string())
}

/// On-disk thumbnail/full-image cache file for a wallpaper image.
/// Returns the cached path, downloading it first when missing.
pub fn cached_image(url: &str, id: &str, kind: &str) -> Result<std::path::PathBuf, String> {
    let safe: String = id.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')).collect();
    let ext = url.rsplit('.').next()
        .filter(|e| matches!(e.to_ascii_lowercase().as_str(), "jpg" | "jpeg" | "png" | "webp"))
        .unwrap_or("jpg");
    let dir = crate::storage::Store::cache_dir().join(kind);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{safe}.{ext}"));
    if path.exists() && std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) > 0 {
        return Ok(path);
    }
    let bytes = download_bytes(url)?;
    let tmp = path.with_extension("part");
    std::fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    Ok(path)
}

/// data: URI for a cached image file (file:// is blocked by the webview).
pub fn data_uri(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let mime = match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "png" => "image/png",
        "webp" => "image/webp",
        _ => "image/jpeg",
    };
    Some(format!("data:{mime};base64,{}", crate::secret::b64_encode(&bytes)))
}

pub fn cached_path_if_present(id: &str, kind: &str) -> Option<std::path::PathBuf> {
    let safe: String = id.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')).collect();
    let dir = crate::storage::Store::cache_dir().join(kind);
    for ext in ["jpg", "jpeg", "png", "webp"] {
        let p = dir.join(format!("{safe}.{ext}"));
        if p.exists() && std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0) > 0 {
            return Some(p);
        }
    }
    None
}

/// Bounded on-disk image cache (size + entry count), oldest first.
/// Covers the cache root and its thumbs/full subdirectories.
pub fn prune_cache(max_bytes: u64) {
    const MAX_ENTRIES: usize = 1200;
    let root = crate::storage::Store::cache_dir();
    let mut files: Vec<(std::time::SystemTime, u64, std::path::PathBuf)> = Vec::new();
    for dir in [root.clone(), root.join("thumbs"), root.join("full")] {
        if let Ok(rd) = std::fs::read_dir(&dir) {
            files.extend(rd.flatten().filter_map(|e| {
                let m = e.metadata().ok()?;
                if !m.is_file() { return None; }
                Some((m.modified().ok()?, m.len(), e.path()))
            }));
        }
    }
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    if total <= max_bytes && files.len() <= MAX_ENTRIES { return; }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let mut count = files.len();
    for (_, size, p) in files {
        if total <= max_bytes && count <= MAX_ENTRIES { break; }
        if std::fs::remove_file(p).is_ok() {
            total = total.saturating_sub(size);
            count -= 1;
        }
    }
}

fn retryable(code: u16) -> bool { code == 408 || code == 429 || (500..600).contains(&code) }

fn sleep_interruptible(ms: u64, pause: &AtomicBool, cancel: &AtomicBool) -> Option<bool> {
    let mut left = ms;
    while left > 0 {
        if cancel.load(Ordering::Relaxed) { return Some(true); }
        if pause.load(Ordering::Relaxed) { return Some(false); }
        let step = left.min(100);
        std::thread::sleep(std::time::Duration::from_millis(step));
        left -= step;
    }
    None
}

/// Streaming download with progress, retry, resume (Range) and pause/cancel.
pub fn stream_download(
    url: &str,
    dest: &Path,
    initial_resume: u64,
    pause: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    mut emit: impl FnMut(DlEvent),
) {
    if let Some(parent) = dest.parent() {
        if let Err(e) = std::fs::create_dir_all(parent) {
            emit(DlEvent::Failed(e.to_string()));
            return;
        }
    }
    let client = match download_client() {
        Ok(c) => c,
        Err(e) => { emit(DlEvent::Failed(e)); return; }
    };
    let attempts = 4u64;
    let mut resume_from = initial_resume;
    let mut last_err = String::new();
    for attempt in 0..attempts {
        if cancel.load(Ordering::Relaxed) {
            let _ = std::fs::remove_file(dest);
            emit(DlEvent::Canceled);
            return;
        }
        if pause.load(Ordering::Relaxed) {
            emit(DlEvent::Paused(resume_from));
            return;
        }
        let mut req = dl_headers(client.get(url), url);
        if resume_from > 0 {
            req = req.header("Range", format!("bytes={resume_from}-"));
        }
        let mut resp = match req.send() {
            Ok(r) => r,
            Err(e) => {
                last_err = e.to_string();
                if attempt + 1 < attempts {
                    match sleep_interruptible(500u64 << attempt.min(3), &pause, &cancel) {
                        Some(true) => { let _ = std::fs::remove_file(dest); emit(DlEvent::Canceled); return; }
                        Some(false) => { emit(DlEvent::Paused(resume_from)); return; }
                        None => continue,
                    }
                }
                break;
            }
        };
        let code = resp.status().as_u16();
        if code == 416 && resume_from > 0 {
            let existing = std::fs::metadata(dest).map(|m| m.len()).unwrap_or(0);
            if existing > 0 {
                emit(DlEvent::Progress(existing, existing));
                emit(DlEvent::Done);
                return;
            }
            resume_from = 0;
            if attempt + 1 < attempts { continue; }
            last_err = "HTTP 416".into();
            break;
        }
        if !(resp.status().is_success() || code == 206) {
            last_err = format!("HTTP {code}");
            if retryable(code) && attempt + 1 < attempts {
                let backoff = if code == 429 { 1500u64 << attempt.min(3) } else { 600u64 << attempt.min(3) };
                match sleep_interruptible(backoff, &pause, &cancel) {
                    Some(true) => { let _ = std::fs::remove_file(dest); emit(DlEvent::Canceled); return; }
                    Some(false) => { emit(DlEvent::Paused(resume_from)); return; }
                    None => continue,
                }
            }
            break;
        }
        let ctype = resp.headers().get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok()).unwrap_or("").to_ascii_lowercase();
        if ctype.starts_with("text/html") {
            last_err = "unexpected HTML response".into();
            if attempt + 1 < attempts {
                match sleep_interruptible(800, &pause, &cancel) {
                    Some(true) => { let _ = std::fs::remove_file(dest); emit(DlEvent::Canceled); return; }
                    Some(false) => { emit(DlEvent::Paused(resume_from)); return; }
                    None => continue,
                }
            }
            break;
        }
        let append = code == 206 && resume_from > 0;
        if !append { resume_from = 0; }
        let header_len = resp.content_length().unwrap_or(0);
        let total = if header_len > 0 { header_len.saturating_add(resume_from) } else { 0 };
        let mut file = match {
            let mut opts = std::fs::OpenOptions::new();
            opts.create(true).write(true);
            if append { opts.append(true); } else { opts.truncate(true); }
            opts.open(dest)
        } {
            Ok(f) => f,
            Err(e) => { emit(DlEvent::Failed(e.to_string())); return; }
        };
        let mut written = resume_from;
        let mut buf = [0u8; 64 * 1024];
        let mut retry = false;
        loop {
            if cancel.load(Ordering::Relaxed) {
                drop(file);
                let _ = std::fs::remove_file(dest);
                emit(DlEvent::Canceled);
                return;
            }
            if pause.load(Ordering::Relaxed) {
                let _ = file.flush();
                emit(DlEvent::Paused(written));
                return;
            }
            match resp.read(&mut buf) {
                Ok(0) => {
                    let _ = file.flush();
                    if written == 0 {
                        last_err = "empty response".into();
                        retry = true;
                    } else if total > 0 && written < total {
                        last_err = format!("incomplete download ({written}/{total})");
                        resume_from = written;
                        retry = true;
                    } else {
                        emit(DlEvent::Progress(written, total.max(written)));
                        emit(DlEvent::Done);
                        return;
                    }
                    break;
                }
                Ok(n) => {
                    if let Err(e) = file.write_all(&buf[..n]) {
                        drop(file);
                        emit(DlEvent::Failed(e.to_string()));
                        return;
                    }
                    written += n as u64;
                    emit(DlEvent::Progress(written, total.max(written)));
                }
                Err(e) => {
                    last_err = e.to_string();
                    resume_from = written;
                    retry = true;
                    break;
                }
            }
        }
        drop(file);
        if retry && attempt + 1 < attempts {
            match sleep_interruptible(600u64 << attempt.min(3), &pause, &cancel) {
                Some(true) => { let _ = std::fs::remove_file(dest); emit(DlEvent::Canceled); return; }
                Some(false) => { emit(DlEvent::Paused(resume_from)); return; }
                None => continue,
            }
        }
        if last_err.is_empty() { last_err = "download interrupted".into(); }
        break;
    }
    emit(DlEvent::Failed(last_err));
}

pub fn download_bytes(url: &str) -> Result<Vec<u8>, String> {
    let client = download_client()?;
    let mut last_err = String::new();
    for attempt in 0..3u64 {
        match dl_headers(client.get(url), url).send() {
            Ok(resp) => {
                let status = resp.status();
                if status.is_success() {
                    match resp.bytes() {
                        Ok(b) if !b.is_empty() => return Ok(b.to_vec()),
                        Ok(_) => last_err = "empty response".into(),
                        Err(e) => last_err = e.to_string(),
                    }
                } else {
                    last_err = format!("HTTP {}", status.as_u16());
                    if !retryable(status.as_u16()) { return Err(last_err); }
                }
            }
            Err(e) => last_err = e.to_string(),
        }
        if attempt < 2 {
            std::thread::sleep(std::time::Duration::from_millis(500 * (attempt + 1)));
        }
    }
    Err(last_err)
}
