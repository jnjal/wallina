use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use crate::filters::Filters;

static CLIENT: OnceLock<reqwest::blocking::Client> = OnceLock::new();

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Thumbs { pub large: String, pub original: String, pub small: String }
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Tag {
    #[serde(default)] pub id: u32,
    #[serde(default)] pub name: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Wallpaper {
    pub id: String, pub url: String, #[serde(default)] pub short_url: String,
    #[serde(default)] pub views: u64, #[serde(default)] pub favorites: u64,
    #[serde(default)] pub source: String, #[serde(default)] pub purity: String,
    #[serde(default)] pub category: String, #[serde(default)] pub dimension_x: u32,
    #[serde(default)] pub dimension_y: u32, #[serde(default)] pub resolution: String,
    #[serde(default)] pub ratio: String, #[serde(default)] pub file_size: u64,
    #[serde(default)] pub file_type: String, #[serde(default)] pub created_at: String,
    #[serde(default)] pub colors: Vec<String>,
    #[serde(default)] pub tags: Vec<Tag>,
    pub path: String, pub thumbs: Thumbs,
}
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Meta { #[serde(default)] pub current_page: u32, #[serde(default)] pub last_page: u32,
    #[serde(default)] pub per_page: u32, #[serde(default)] pub total: u64, #[serde(default)] pub seed: Option<String> }
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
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

pub fn client() -> Result<reqwest::blocking::Client, String> {
    if let Some(c) = CLIENT.get() {
        return Ok(c.clone());
    }
    let c = reqwest::blocking::Client::builder()
        .user_agent("Wallina/0.2.0 (Windows; Rust Slint)")
        .connect_timeout(std::time::Duration::from_secs(15))
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())?;
    Ok(CLIENT.get_or_init(|| c).clone())
}

/// Dedicated client for image/file downloads: short connect timeout, long
/// overall timeout for large wallpapers, browser-like headers so Wallhaven
/// and CDNs do not reject requests as bots/hotlinks.
static DL_CLIENT: OnceLock<reqwest::blocking::Client> = OnceLock::new();

fn download_client() -> Result<reqwest::blocking::Client, String> {
    if let Some(c) = DL_CLIENT.get() {
        return Ok(c.clone());
    }
    let c = reqwest::blocking::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0 Safari/537.36 Wallina/0.2.0")
        .connect_timeout(std::time::Duration::from_secs(20))
        .timeout(std::time::Duration::from_secs(600))
        .build()
        .map_err(|e| e.to_string())?;
    Ok(DL_CLIENT.get_or_init(|| c).clone())
}

fn apply_download_headers(mut req: reqwest::blocking::RequestBuilder, url: &str) -> reqwest::blocking::RequestBuilder {
    req = req
        .header("Accept", "image/avif,image/webp,image/apng,image/*,*/*;q=0.8")
        .header("Accept-Language", "en-US,en;q=0.9");
    if url.contains("wallhaven") {
        req = req.header("Referer", "https://wallhaven.cc/");
    }
    req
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

/// Check that the API key works and return the authenticated username.
pub fn account_username(api_key: &str) -> Result<String, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err("API key is empty".into());
    }
    let resp = client()?
        .get("https://wallhaven.cc/api/v1/settings")
        .query(&[("apikey", key)])
        .send()
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }
    let text = resp.text().map_err(|e| e.to_string())?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    Ok(v.get("data")
        .and_then(|d| d.get("username"))
        .and_then(|u| u.as_str())
        .unwrap_or("user")
        .to_string())
}

/// List the authenticated user's (own) Wallhaven collections.
pub fn remote_collections(
    api_key: &str,
    username: &str,
) -> Result<Vec<RemoteCollection>, String> {
    #[derive(Deserialize, Default)]
    struct ListResponse {
        #[serde(default)]
        data: Vec<RemoteCollection>,
    }
    let url = format!("https://wallhaven.cc/api/v1/collections/{username}");
    let resp = client()?
        .get(url)
        .query(&[("apikey", api_key.trim())])
        .send()
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }
    let text = resp.text().map_err(|e| e.to_string())?;
    let parsed: ListResponse = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    Ok(parsed.data)
}

/// Fetch the wallpapers contained in one Wallhaven collection.
pub fn remote_collection_wallpapers(
    api_key: &str,
    username: &str,
    id: u64,
) -> Result<SearchResponse, String> {
    let url = format!("https://wallhaven.cc/api/v1/collections/{username}/{id}");
    let resp = client()?
        .get(url)
        .query(&[("apikey", api_key.trim()), ("page", "1")])
        .send()
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }
    let text = resp.text().map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

/// Keep the cache bounded by total size and a max number of entries.
pub fn prune_cache(max_bytes: u64) {
    const MAX_ENTRIES: usize = 1200;
    let dir = crate::storage::Store::cache_dir();
    let mut files: Vec<(std::time::SystemTime, u64, std::path::PathBuf)> = std::fs::read_dir(&dir)
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let m = e.metadata().ok()?;
                    Some((m.modified().ok()?, m.len(), e.path()))
                })
                .collect()
        })
        .unwrap_or_default();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    if total <= max_bytes && files.len() <= MAX_ENTRIES {
        return;
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let mut count = files.len();
    for (_, size, p) in files {
        if total <= max_bytes && count <= MAX_ENTRIES {
            break;
        }
        if std::fs::remove_file(p).is_ok() {
            total = total.saturating_sub(size);
            count -= 1;
        }
    }
}

/// Sleep in small steps so pause/cancel are honoured while waiting to retry.
/// Returns Some(true) for cancel, Some(false) for pause, None for completed wait.
fn sleep_interruptible(
    ms: u64,
    pause: &AtomicBool,
    cancel: &AtomicBool,
) -> Option<bool> {
    let mut left = ms;
    while left > 0 {
        if cancel.load(Ordering::Relaxed) {
            return Some(true);
        }
        if pause.load(Ordering::Relaxed) {
            return Some(false);
        }
        let step = left.min(100);
        std::thread::sleep(std::time::Duration::from_millis(step));
        left -= step;
    }
    None
}

fn is_retryable_status(code: u16) -> bool {
    code == 408 || code == 429 || (500..600).contains(&code)
}

/// Streaming file download with progress, retry, resume and pause/cancel flags.
/// Partial files are kept on failure/pause and resumed with an HTTP Range
/// request; a 416 response means the local file is already complete.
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
        Err(e) => {
            emit(DlEvent::Failed(e));
            return;
        }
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
        let mut req = apply_download_headers(client.get(url), url);
        if resume_from > 0 {
            req = req.header("Range", format!("bytes={resume_from}-"));
        }
        let mut resp = match req.send() {
            Ok(r) => r,
            Err(e) => {
                last_err = e.to_string();
                if attempt + 1 < attempts {
                    let backoff = 500u64.saturating_mul(1u64 << attempt.min(3));
                    match sleep_interruptible(backoff, &pause, &cancel) {
                        Some(true) => {
                            let _ = std::fs::remove_file(dest);
                            emit(DlEvent::Canceled);
                            return;
                        }
                        Some(false) => {
                            emit(DlEvent::Paused(resume_from));
                            return;
                        }
                        None => continue,
                    }
                }
                break;
            }
        };
        let code = resp.status().as_u16();
        if code == 416 && resume_from > 0 {
            // Range starts past EOF: the existing file is already complete.
            let existing = std::fs::metadata(dest).map(|m| m.len()).unwrap_or(0);
            if existing > 0 {
                emit(DlEvent::Progress(existing, existing));
                emit(DlEvent::Done);
                return;
            }
            resume_from = 0;
            if attempt + 1 < attempts {
                continue;
            }
            last_err = "HTTP 416".into();
            break;
        }
        if !(resp.status().is_success() || code == 206) {
            last_err = format!("HTTP {code}");
            if is_retryable_status(code) && attempt + 1 < attempts {
                let backoff = if code == 429 {
                    1500u64.saturating_mul(1u64 << attempt.min(3))
                } else {
                    600u64.saturating_mul(1u64 << attempt.min(3))
                };
                match sleep_interruptible(backoff, &pause, &cancel) {
                    Some(true) => {
                        let _ = std::fs::remove_file(dest);
                        emit(DlEvent::Canceled);
                        return;
                    }
                    Some(false) => {
                        emit(DlEvent::Paused(resume_from));
                        return;
                    }
                    None => continue,
                }
            }
            break;
        }
        let ctype = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ctype.starts_with("text/html") {
            last_err = "unexpected HTML response".into();
            if attempt + 1 < attempts {
                match sleep_interruptible(800, &pause, &cancel) {
                    Some(true) => {
                        let _ = std::fs::remove_file(dest);
                        emit(DlEvent::Canceled);
                        return;
                    }
                    Some(false) => {
                        emit(DlEvent::Paused(resume_from));
                        return;
                    }
                    None => continue,
                }
            }
            break;
        }
        let append = code == 206 && resume_from > 0;
        if !append {
            resume_from = 0;
        }
        let header_len = resp.content_length().unwrap_or(0);
        let total = if header_len > 0 {
            header_len.saturating_add(resume_from)
        } else {
            0
        };
        let mut file = match {
            let mut opts = std::fs::OpenOptions::new();
            opts.create(true).write(true);
            if append {
                opts.append(true);
            } else {
                opts.truncate(true);
            }
            opts.open(dest)
        } {
            Ok(f) => f,
            Err(e) => {
                emit(DlEvent::Failed(e.to_string()));
                return;
            }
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
                        break;
                    }
                    if total > 0 && written < total {
                        // Connection closed early: resume from the current
                        // offset instead of treating a truncated file as done.
                        last_err = format!("incomplete download ({written}/{total})");
                        resume_from = written;
                        retry = true;
                        break;
                    }
                    emit(DlEvent::Progress(written, total.max(written)));
                    emit(DlEvent::Done);
                    return;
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
            let backoff = 600u64.saturating_mul(1u64 << attempt.min(3));
            match sleep_interruptible(backoff, &pause, &cancel) {
                Some(true) => {
                    let _ = std::fs::remove_file(dest);
                    emit(DlEvent::Canceled);
                    return;
                }
                Some(false) => {
                    emit(DlEvent::Paused(resume_from));
                    return;
                }
                None => continue,
            }
        }
        if last_err.is_empty() {
            last_err = "download interrupted".into();
        }
        break;
    }
    emit(DlEvent::Failed(last_err));
}

pub fn download_bytes(url: &str) -> Result<Vec<u8>, String> {
    let client = download_client()?;
    let mut last_err = String::new();
    for attempt in 0..3u64 {
        match apply_download_headers(client.get(url), url).send() {
            Ok(resp) => {
                let status = resp.status();
                if status.is_success() {
                    match resp.bytes() {
                        Ok(b) if !b.is_empty() => return Ok(b.to_vec()),
                        Ok(_) => {
                            last_err = "empty response".into();
                        }
                        Err(e) => last_err = e.to_string(),
                    }
                } else {
                    last_err = format!("HTTP {}", status.as_u16());
                    if !is_retryable_status(status.as_u16()) {
                        return Err(format!("?????? ??????: {last_err}"));
                    }
                }
            }
            Err(e) => last_err = e.to_string(),
        }
        if attempt < 2 {
            std::thread::sleep(std::time::Duration::from_millis(500 * (attempt + 1)));
        }
    }
    Err(format!("?????? ??????: {last_err}"))
}
