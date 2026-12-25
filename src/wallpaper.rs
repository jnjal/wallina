use std::path::{Path, PathBuf};
use crate::api::{download_bytes, Wallpaper};

pub fn file_name(w: &Wallpaper) -> String {
    let ext = w.path.rsplit('.').next().filter(|e| e.len() <= 5).unwrap_or("jpg");
    format!("wallhaven-{}.{ext}", w.id)
}
pub fn download(w: &Wallpaper, dir: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join(file_name(w));
    if !path.exists() {
        let bytes = download_bytes(&w.path)?;
        std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    }
    Ok(path)
}

#[cfg(windows)]
pub fn set_wallpaper(path: &Path, fa: bool) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_SETDESKWALLPAPER, SPIF_UPDATEINIFILE, SPIF_SENDCHANGE};
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let ok = unsafe { SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, wide.as_ptr() as *mut _, SPIF_UPDATEINIFILE | SPIF_SENDCHANGE) };
    if ok == 0 { Err(if fa { "ویندوز والپیپر را ست نکرد." } else { "Windows did not set the wallpaper." }.into()) } else { Ok(()) }
}
#[cfg(not(windows))]
pub fn set_wallpaper(path: &Path, fa: bool) -> Result<(), String> {
    let p = path.to_string_lossy().to_string();
    let uri = format!("file://{p}");
    let cmds: Vec<Vec<String>> = vec![
        vec!["gsettings".into(),"set".into(),"org.gnome.desktop.background".into(),"picture-uri".into(),uri.clone()],
        vec!["gsettings".into(),"set".into(),"org.gnome.desktop.background".into(),"picture-uri-dark".into(),uri],
        vec!["swww".into(),"img".into(),p.clone()],
        vec!["feh".into(),"--bg-fill".into(),p.clone()],
        vec!["swaybg".into(),"-i".into(),p.clone(),"-m".into(),"fill".into()],
        vec!["plasma-apply-wallpaperimage".into(),p],
    ];
    let mut last = String::new();
    for c in cmds {
        match std::process::Command::new(&c[0]).args(&c[1..]).output() {
            Ok(o) if o.status.success() => return Ok(()),
            Ok(o) => last = String::from_utf8_lossy(&o.stderr).to_string(),
            Err(e) => last = e.to_string(),
        }
    }
    Err(format!("{} (gsettings/swww/feh): {last}", if fa { "ابزار ست‌کردن والپیپر پیدا نشد" } else { "No wallpaper tool found" }))
}
/// Idea 8/9: primary monitor resolution + monitor count.
/// Windows: GetSystemMetrics. Linux: xrandr when available.
pub fn monitor_info() -> (u32, u32, u32) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetSystemMetrics, SM_CMONITORS, SM_CXSCREEN, SM_CYSCREEN,
        };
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

/// Idea 9: set wallpaper on one monitor (None = all monitors).
/// Windows uses the IDesktopWallpaper COM interface when a specific
/// monitor is chosen, and falls back to the global API if COM fails.
pub fn set_wallpaper_monitor(path: &Path, fa: bool, monitor: Option<usize>) -> Result<(), String> {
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
    // IDesktopWallpaper vtable (after IUnknown's 3 entries):
    // SetWallpaper, GetWallpaper, GetMonitorDevicePathAt,
    // GetMonitorDevicePathCount, GetMonitorRECT, ...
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
        let hr = CoCreateInstance(
            &CLSID_DESKTOP_WALLPAPER,
            std::ptr::null_mut(),
            CLSCTX_ALL,
            &IID_IDESKTOP_WALLPAPER,
            &mut obj,
        );
        if hr < 0 || obj.is_null() {
            return Err(format!("IDesktopWallpaper unavailable ({hr:#x})"));
        }
        let vtable = *(obj as *const *const usize);
        let release: ReleaseFn = std::mem::transmute(*vtable.add(2));
        let set_wallpaper_fn: SetWallpaperFn = std::mem::transmute(*vtable.add(3));
        let get_path_at: GetPathAtFn = std::mem::transmute(*vtable.add(5));
        let mut monitor_id: *mut u16 = std::ptr::null_mut();
        let hr = get_path_at(obj, index as u32, &mut monitor_id);
        if hr < 0 || monitor_id.is_null() {
            release(obj);
            return Err(format!("monitor {index} not found ({hr:#x})"));
        }
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        let hr = set_wallpaper_fn(obj, monitor_id, wide.as_ptr());
        CoTaskMemFree(monitor_id as *const c_void);
        release(obj);
        if hr < 0 {
            return Err(format!("SetWallpaper failed ({hr:#x})"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests { use super::*; #[test] fn name() { let w=Wallpaper{id:"abc".into(),path:"https://x/y.png".into(),..Default::default()}; assert_eq!(file_name(&w),"wallhaven-abc.png"); } }
