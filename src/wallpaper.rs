use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use crate::api::{stream_download, DlEvent, Wallpaper};

fn extension_for(w: &Wallpaper) -> String {
    const ALLOWED: [&str; 7] = ["jpg", "jpeg", "png", "webp", "bmp", "gif", "avif"];
    let clean = |s: &str| -> Option<String> {
        let e = s.trim().trim_start_matches('.').to_ascii_lowercase();
        if ALLOWED.contains(&e.as_str()) { Some(e) } else { None }
    };
    if let Some(ext) = w.file_type.rsplit('/').next().and_then(clean) { return ext; }
    let path = w.path.split(['?', '#']).next().unwrap_or("");
    let last = path.rsplit('/').next().unwrap_or("");
    if let Some(ext) = last.rsplit_once('.').and_then(|(_, e)| clean(e)) { return ext; }
    "jpg".to_string()
}

pub fn file_name(w: &Wallpaper) -> String {
    let id: String = w.id.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
    let id = if id.is_empty() { "image".to_string() } else { id };
    format!("wallhaven-{id}.{}", extension_for(w))
}

pub fn download(w: &Wallpaper, dir: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join(file_name(w));
    let existing = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    if existing > 0 {
        return Ok(path);
    }
    let pause = Arc::new(AtomicBool::new(false));
    let cancel = Arc::new(AtomicBool::new(false));
    let outcome: Arc<Mutex<Option<Result<(), String>>>> = Arc::new(Mutex::new(None));
    let sink = outcome.clone();
    stream_download(&w.path, &path, existing, pause, cancel, |ev| match ev {
        DlEvent::Done => {
            if let Ok(mut guard) = sink.lock() { *guard = Some(Ok(())); }
        }
        DlEvent::Failed(e) => {
            if let Ok(mut guard) = sink.lock() { *guard = Some(Err(e)); }
        }
        DlEvent::Canceled => {
            if let Ok(mut guard) = sink.lock() { *guard = Some(Err("canceled".into())); }
        }
        _ => {}
    });
    let result = outcome.lock().ok().and_then(|mut guard| guard.take());
    match result {
        Some(Ok(())) if path.exists() => Ok(path),
        Some(Err(e)) => Err(e),
        _ => Err("download failed".into()),
    }
}

#[cfg(windows)]
pub fn set_wallpaper(path: &Path, fa: bool) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SPI_SETDESKWALLPAPER,
    };
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let ok = unsafe {
        SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, wide.as_ptr() as *mut _,
                              SPIF_UPDATEINIFILE | SPIF_SENDCHANGE)
    };
    if ok == 0 {
        Err(if fa { "ویندوز والپیپر را ست نکرد." } else { "Windows did not set the wallpaper." }.into())
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
fn run(cmd: &str, args: &[&str]) -> Result<(), String> {
    match std::process::Command::new(cmd).args(args).output() {
        Ok(o) if o.status.success() => Ok(()),
        Ok(o) => Err(String::from_utf8_lossy(&o.stderr).trim().to_string()),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(not(windows))]
fn desktop_env() -> String {
    std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_ascii_lowercase()
}

/// Linux wallpaper: GNOME (gsettings), KDE Plasma
/// (plasma-apply-wallpaperimage, qdbus fallback), XFCE (xfconf-query),
/// then generic fallbacks (swww/feh/swaybg). Order follows the session.
#[cfg(not(windows))]
pub fn set_wallpaper(path: &Path, fa: bool) -> Result<(), String> {
    let p = path.to_string_lossy().to_string();
    let uri = format!("file://{p}");
    let de = desktop_env();

    let gnome = |uri: &str| -> Result<(), String> {
        run("gsettings", &["set", "org.gnome.desktop.background", "picture-uri", uri])?;
        run("gsettings", &["set", "org.gnome.desktop.background", "picture-uri-dark", uri])
    };
    let kde = |p: &str| -> Result<(), String> {
        if run("plasma-apply-wallpaperimage", &[p]).is_ok() {
            return Ok(());
        }
        let script = format!(
            "var allDesktops = desktops(); for (i=0;i<allDesktops.length;i++) {{ d = allDesktops[i]; d.wallpaperPlugin = 'org.kde.image'; d.currentConfigGroup = Array('Wallpaper','org.kde.image','General'); d.writeConfig('Image', 'file://{p}') }}"
        );
        for q in ["qdbus6", "qdbus"] {
            if run(q, &["org.kde.plasmashell", "/PlasmaShell",
                         "org.kde.PlasmaShell.evaluateScript", &script]).is_ok() {
                return Ok(());
            }
        }
        Err("KDE wallpaper tools failed".into())
    };
    let xfce = |p: &str| -> Result<(), String> {
        let out = std::process::Command::new("xfconf-query")
            .args(["-c", "xfce4-desktop", "-l"])
            .output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err("xfconf-query failed".into());
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let mut done = false;
        for prop in text.lines().map(str::trim)
            .filter(|l| l.ends_with("/last-image"))
        {
            if run("xfconf-query", &["-c", "xfce4-desktop", "-p", prop, "-s", p]).is_ok() {
                done = true;
            }
        }
        if done { Ok(()) } else { Err("no XFCE backdrop property".into()) }
    };

    let mut attempts: Vec<(&str, Box<dyn Fn() -> Result<(), String>>)> = Vec::new();
    if de.contains("kde") || de.contains("plasma") {
        attempts.push(("kde", Box::new(|| kde(&p))));
    } else if de.contains("xfce") {
        attempts.push(("xfce", Box::new(|| xfce(&p))));
    } else if de.contains("gnome") || de.contains("unity") || de.contains("budgie")
        || de.contains("pantheon") || de.contains("cinnamon") || de.contains("mate")
    {
        attempts.push(("gnome", Box::new(|| gnome(&uri))));
    }
    // Generic fallbacks, then the other desktops as a last resort.
    attempts.push(("swww", Box::new(|| run("swww", &["img", &p]))));
    attempts.push(("feh", Box::new(|| run("feh", &["--bg-fill", &p]))));
    attempts.push(("swaybg", Box::new(|| {
        // swaybg stays in the foreground; spawn detached.
        std::process::Command::new("swaybg").args(["-i", &p, "-m", "fill"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn().map(|_| ()).map_err(|e| e.to_string())
    })));
    attempts.push(("gnome", Box::new(|| gnome(&uri))));
    attempts.push(("kde", Box::new(|| kde(&p))));
    attempts.push(("xfce", Box::new(|| xfce(&p))));

    let mut last = String::new();
    for (_, f) in attempts {
        match f() {
            Ok(()) => return Ok(()),
            Err(e) => last = e,
        }
    }
    Err(format!("{} (GNOME/KDE/XFCE/feh/swaybg): {last}",
                if fa { "ابزار ست‌کردن والپیپر پیدا نشد" } else { "No wallpaper tool found" }))
}

/// (primary width, primary height, monitor count)
pub fn monitor_info() -> (u32, u32, u32) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CMONITORS, SM_CXSCREEN, SM_CYSCREEN};
        let w = unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(0) as u32;
        let h = unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(0) as u32;
        let n = unsafe { GetSystemMetrics(SM_CMONITORS) }.max(1) as u32;
        return (w, h, n);
    }
    #[cfg(not(windows))]
    {
        if let Ok(out) = std::process::Command::new("xrandr").arg("--current").output() {
            let text = String::from_utf8_lossy(&out.stdout);
            let count = text.lines().filter(|l| l.contains(" connected")).count().max(1) as u32;
            for line in text.lines() {
                if line.contains('*') {
                    if let Some(mode) = line.split_whitespace().next() {
                        if let Some((w, h)) = mode.split_once('x') {
                            if let (Ok(w), Ok(h)) = (w.parse(), h.parse()) {
                                return (w, h, count);
                            }
                        }
                    }
                }
            }
            return (0, 0, count);
        }
        (0, 0, 1)
    }
}

/// Fit modes: 0 fill, 1 fit, 2 stretch, 3 center, 4 tile, 5 span.
fn apply_wallpaper_style(style: i32) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let (wallpaper_style, tile) = match style {
            1 => ("6", "0"),
            2 => ("2", "0"),
            3 => ("0", "0"),
            4 => ("0", "1"),
            5 => ("22", "0"),
            _ => ("10", "0"),
        };
        for (name, value) in [("WallpaperStyle", wallpaper_style), ("TileWallpaper", tile)] {
            let _ = std::process::Command::new("reg")
                .args(["add", r"HKCU\Control Panel\Desktop", "/v", name, "/t", "REG_SZ", "/d", value, "/f"])
                .creation_flags(CREATE_NO_WINDOW)
                .status();
        }
    }
    #[cfg(not(windows))]
    {
        // GNOME picture-options + XFCE image-style (best effort).
        let gnome_opt = match style {
            1 => "scaled", 2 => "stretched", 3 => "centered",
            4 => "wallpaper", 5 => "spanned", _ => "zoom",
        };
        let _ = run("gsettings", &["set", "org.gnome.desktop.background",
                                   "picture-options", gnome_opt]);
        let xfce_style = match style {
            1 => "4", 2 => "3", 3 => "1", 4 => "2", _ => "5",
        };
        if let Ok(out) = std::process::Command::new("xfconf-query")
            .args(["-c", "xfce4-desktop", "-l"]).output()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            for prop in text.lines().map(str::trim)
                .filter(|l| l.ends_with("/image-style"))
            {
                let _ = run("xfconf-query",
                            &["-c", "xfce4-desktop", "-p", prop, "-s", xfce_style]);
            }
        }
    }
}

/// Set on one monitor (None = all). Windows: IDesktopWallpaper COM,
/// falling back to the global API.
pub fn set_wallpaper_monitor(path: &Path, fa: bool, monitor: Option<usize>, style: i32) -> Result<(), String> {
    apply_wallpaper_style(style);
    match monitor {
        None => set_wallpaper(path, fa),
        Some(index) => {
            #[cfg(windows)]
            {
                match set_one_monitor_windows(path, index) {
                    Ok(()) => Ok(()),
                    Err(_) => set_wallpaper(path, fa),
                }
            }
            #[cfg(not(windows))]
            {
                let _ = index;
                set_wallpaper(path, fa)
            }
        }
    }
}

#[cfg(windows)]
fn set_one_monitor_windows(path: &Path, index: usize) -> Result<(), String> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::core::GUID;
    use windows_sys::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
    };
    type SetWallpaperFn = unsafe extern "system" fn(*mut c_void, *const u16, *const u16) -> i32;
    type GetPathAtFn = unsafe extern "system" fn(*mut c_void, u32, *mut *mut u16) -> i32;
    type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;
    const CLSID_DESKTOP_WALLPAPER: GUID = GUID {
        data1: 0xC2CF3110, data2: 0x460E, data3: 0x4fc1,
        data4: [0xB9, 0xD0, 0x8A, 0x1C, 0x0C, 0x9C, 0xC4, 0xBD],
    };
    const IID_IDESKTOP_WALLPAPER: GUID = GUID {
        data1: 0xB92B56A9, data2: 0x8B55, data3: 0x4E14,
        data4: [0x9A, 0x89, 0x01, 0x99, 0xBB, 0xB6, 0xF9, 0x3B],
    };
    unsafe {
        let _ = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let mut obj: *mut c_void = std::ptr::null_mut();
        let hr = CoCreateInstance(&CLSID_DESKTOP_WALLPAPER, std::ptr::null_mut(),
                                  CLSCTX_ALL, &IID_IDESKTOP_WALLPAPER, &mut obj);
        if hr < 0 || obj.is_null() {
            return Err(format!("IDesktopWallpaper unavailable ({hr:#x})"));
        }
        let vtable = *(obj as *const *const usize);
        let release: ReleaseFn = std::mem::transmute(*vtable.add(2));
        let set_fn: SetWallpaperFn = std::mem::transmute(*vtable.add(3));
        let get_path_at: GetPathAtFn = std::mem::transmute(*vtable.add(5));
        let mut monitor_id: *mut u16 = std::ptr::null_mut();
        let hr = get_path_at(obj, index as u32, &mut monitor_id);
        if hr < 0 || monitor_id.is_null() {
            release(obj);
            return Err(format!("monitor {index} not found ({hr:#x})"));
        }
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        let hr = set_fn(obj, monitor_id, wide.as_ptr());
        CoTaskMemFree(monitor_id as *const c_void);
        release(obj);
        if hr < 0 {
            return Err(format!("SetWallpaper failed ({hr:#x})"));
        }
        Ok(())
    }
}

pub fn open_folder(path: &Path) {
    let dir = if path.is_dir() {
        path.to_path_buf()
    } else {
        path.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| path.to_path_buf())
    };
    #[cfg(windows)]
    { let _ = std::process::Command::new("explorer").arg(&dir).spawn(); }
    #[cfg(target_os = "macos")]
    { let _ = std::process::Command::new("open").arg(&dir).spawn(); }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    { let _ = std::process::Command::new("xdg-open").arg(&dir).spawn(); }
}

pub fn copy_text(text: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        if let Ok(mut child) = std::process::Command::new("cmd")
            .args(["/C", "clip"])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(std::process::Stdio::piped())
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(text.as_bytes());
            }
            let _ = child.wait();
        }
    }
    #[cfg(not(windows))]
    {
        for (cmd, args) in [("wl-copy", vec![]), ("xclip", vec!["-selection", "clipboard"]), ("pbcopy", vec![])] {
            if let Ok(mut child) = std::process::Command::new(cmd)
                .args(args).stdin(std::process::Stdio::piped()).spawn()
            {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(text.as_bytes());
                }
                let _ = child.wait();
                return;
            }
        }
    }
}

/// Launch-at-login via the per-user Windows Run key (`--tray` = silent start).
pub fn set_autostart(enabled: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        if enabled {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let cmd = format!("\"{}\" --tray", exe.display());
            let status = std::process::Command::new("reg")
                .args(["add", key, "/v", "Wallina", "/t", "REG_SZ", "/d", cmd.as_str(), "/f"])
                .creation_flags(CREATE_NO_WINDOW)
                .status().map_err(|e| e.to_string())?;
            if !status.success() { return Err("reg add failed".into()); }
        } else {
            let _ = std::process::Command::new("reg")
                .args(["delete", key, "/v", "Wallina", "/f"])
                .creation_flags(CREATE_NO_WINDOW)
                .status();
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        // XDG autostart entry (~/.config/autostart/wallina.desktop).
        let home = std::env::var("HOME").map_err(|_| "HOME not set".to_string())?;
        let dir = PathBuf::from(home).join(".config/autostart");
        let file = dir.join("wallina.desktop");
        if enabled {
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let content = format!(
                "[Desktop Entry]\nType=Application\nName=Wallina\nExec=\"{}\" --tray\nX-GNOME-Autostart-enabled=true\n",
                exe.display()
            );
            std::fs::write(&file, content).map_err(|e| e.to_string())?;
        } else {
            let _ = std::fs::remove_file(&file);
        }
        Ok(())
    }
}

pub fn scan_images(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else { return out };
    for e in rd.flatten() {
        let p = e.path();
        if !p.is_file() { continue; }
        let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
        if matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp" | "bmp" | "gif") {
            if let Some(s) = p.to_str() { out.push(s.to_string()); }
        }
    }
    out.sort();
    out
}

pub fn on_battery() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
        unsafe {
            let mut st: SYSTEM_POWER_STATUS = std::mem::zeroed();
            if GetSystemPowerStatus(&mut st) != 0 {
                return st.ACLineStatus == 0;
            }
        }
        false
    }
    #[cfg(not(windows))]
    {
        if let Ok(rd) = std::fs::read_dir("/sys/class/power_supply") {
            for e in rd.flatten() {
                if let Ok(status) = std::fs::read_to_string(e.path().join("status")) {
                    if status.trim() == "Discharging" { return true; }
                }
            }
        }
        false
    }
}

pub fn local_hour() -> u32 {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::SYSTEMTIME;
        use windows_sys::Win32::System::SystemInformation::GetLocalTime;
        unsafe {
            let mut st: SYSTEMTIME = std::mem::zeroed();
            GetLocalTime(&mut st);
            return (st.wHour as u32) % 24;
        }
    }
    #[cfg(not(windows))]
    {
        if let Ok(out) = std::process::Command::new("date").arg("+%H").output() {
            if let Ok(h) = String::from_utf8_lossy(&out.stdout).trim().parse::<u32>() {
                return h % 24;
            }
        }
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs()).unwrap_or(0);
        ((secs / 3600) % 24) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        let w = Wallpaper { id: "abc".into(), path: "https://x/y.png".into(), ..Default::default() };
        assert_eq!(file_name(&w), "wallhaven-abc.png");
        let w = Wallpaper {
            id: "../x".into(), path: "https://w/abc?x=1".into(), ..Default::default()
        };
        assert_eq!(file_name(&w), "wallhaven-x.jpg");
    }
}
