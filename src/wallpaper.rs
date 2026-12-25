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
#[cfg(test)]
mod tests { use super::*; #[test] fn name() { let w=Wallpaper{id:"abc".into(),path:"https://x/y.png".into(),..Default::default()}; assert_eq!(file_name(&w),"wallhaven-abc.png"); } }
