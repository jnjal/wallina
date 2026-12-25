//! Update check against GitHub Releases for jnjal/wallina.
//! Uses the existing reqwest client; no extra dependencies.

use serde::Deserialize;
use std::path::PathBuf;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Effective installed version: the Cargo version, raised to the version
/// recorded by the installer (registry DisplayVersion / version.txt next
/// to the exe) when that is higher. The release workflow takes the version
/// as an input, so the installed copy can be newer than Cargo.toml says;
/// without this the updater re-downloads the already-installed release.
pub fn current_version() -> String {
    let mut best = CURRENT_VERSION.to_string();
    for cand in [installed_version_file(), installed_version_registry()]
        .into_iter()
        .flatten()
    {
        if is_newer(&cand, &best) {
            best = cand.trim().trim_start_matches(['v', 'V']).to_string();
        }
    }
    best
}

fn installed_version_file() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let text = std::fs::read_to_string(exe.parent()?.join("version.txt")).ok()?;
    let v = text.trim().to_string();
    (!parse_version(&v).is_empty()).then_some(v)
}

#[cfg(windows)]
fn installed_version_registry() -> Option<String> {
    let out = std::process::Command::new("reg")
        .args([
            "query",
            r"HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\Wallina",
            "/v",
            "DisplayVersion",
        ])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let v = text.split_whitespace().last()?.to_string();
    (!parse_version(&v).is_empty()).then_some(v)
}

#[cfg(not(windows))]
fn installed_version_registry() -> Option<String> {
    None
}
const LATEST_RELEASE_URL: &str = "https://api.github.com/repos/jnjal/wallina/releases/latest";

#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    assets: Vec<Asset>,
}
#[derive(Debug, Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum UpdateStatus {
    UpToDate,
    Available { version: String, installer_url: String, installer_name: String },
    NoInstaller { version: String },
}

/// Parse "v1.2.3" / "1.2.3" into comparable parts. Non-numeric suffixes
/// (e.g. "-beta") are ignored.
pub fn parse_version(s: &str) -> Vec<u64> {
    s.trim()
        .trim_start_matches(['v', 'V'])
        .split(['.', '-', '+'])
        .map_while(|p| p.parse::<u64>().ok())
        .collect()
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    let (a, b) = (parse_version(latest), parse_version(current));
    if a.is_empty() {
        return false;
    }
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if x != y {
            return x > y;
        }
    }
    false
}

pub fn pick_installer<'a>(assets: &'a [(String, String)]) -> Option<&'a (String, String)> {
    assets
        .iter()
        .find(|(name, _)| name.to_lowercase().ends_with("-setup.exe"))
        .or_else(|| assets.iter().find(|(name, _)| name.to_lowercase().ends_with(".exe")))
}

pub fn check() -> Result<UpdateStatus, String> {
    let client = reqwest::blocking::Client::builder()
        .user_agent(format!("wallina/{CURRENT_VERSION}"))
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .get(LATEST_RELEASE_URL)
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("GitHub: {}", resp.status()));
    }
    let release: Release = resp.json().map_err(|e| e.to_string())?;
    if !is_newer(&release.tag_name, &current_version()) {
        return Ok(UpdateStatus::UpToDate);
    }
    let version = release.tag_name.trim_start_matches(['v', 'V']).to_string();
    let assets: Vec<(String, String)> = release
        .assets
        .into_iter()
        .map(|a| (a.name, a.browser_download_url))
        .collect();
    match pick_installer(&assets) {
        Some((name, url)) => Ok(UpdateStatus::Available {
            version,
            installer_url: url.clone(),
            installer_name: name.clone(),
        }),
        None => Ok(UpdateStatus::NoInstaller { version }),
    }
}

/// Download the installer into the temp directory and return its path.
pub fn download_installer(url: &str, name: &str) -> Result<PathBuf, String> {
    let bytes = crate::api::download_bytes(url)?;
    let safe: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    let path = std::env::temp_dir().join(if safe.is_empty() { "Wallina-setup.exe".into() } else { safe });
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Launch the downloaded installer. On non-Windows it is only downloaded.
pub fn launch_installer(path: &PathBuf) -> Result<bool, String> {
    #[cfg(windows)]
    {
        std::process::Command::new(path)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(true)
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn version_compare() {
        assert!(is_newer("v0.2.0", "0.1.0"));
        assert!(is_newer("0.1.1", "0.1.0"));
        assert!(is_newer("v1.0", "0.9.9"));
        assert!(!is_newer("v0.1.0", "0.1.0"));
        assert!(!is_newer("v0.0.9", "0.1.0"));
        // Equality must never trigger a re-download of the installed release.
        assert!(!is_newer("v0.1.2", "0.1.2"));
        assert!(!is_newer("0.1.2", "v0.1.2"));
        assert!(!is_newer("v0.1.2.0", "0.1.2"));
        assert!(!is_newer("v0.1.2", "0.1.2.0"));
        assert!(!is_newer("v1.2.3.4", "1.2.3.4"));
        assert!(is_newer("v0.1.2.1", "0.1.2"));
        assert!(!is_newer("v0.1.2", "0.1.3"));
        assert!(!is_newer("garbage", "0.1.0"));
    }
    #[test]
    fn installer_pick() {
        let assets = vec![
            ("wallina.exe".into(), "u1".into()),
            ("Wallina-0.2.0-setup.exe".into(), "u2".into()),
        ];
        assert_eq!(pick_installer(&assets).unwrap().1, "u2");
        assert!(pick_installer(&[("notes.txt".into(), "u".into())]).is_none());
    }
}
