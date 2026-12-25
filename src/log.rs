//! Simple rotating file logger + panic hook (no extra dependencies).
use std::io::Write;
use std::path::PathBuf;
use std::sync::OnceLock;

static LOG_PATH: OnceLock<PathBuf> = OnceLock::new();

fn paths() -> (&'static PathBuf, PathBuf) {
    let main = LOG_PATH.get_or_init(|| {
        let dir = crate::storage::Store::cache_dir().join("logs");
        let _ = std::fs::create_dir_all(&dir);
        dir.join("wallina.log")
    });
    (main, main.with_extension("old.log"))
}

pub fn log_dir() -> PathBuf {
    paths().0.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."))
}

pub fn write(level: &str, msg: &str) {
    let (path, old) = paths();
    if let Ok(m) = std::fs::metadata(path) {
        if m.len() > 1_048_576 {
            let _ = std::fs::rename(path, old);
        }
    }
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "[{ts}] {level}: {msg}");
    }
}

pub fn info(msg: &str) {
    write("INFO", msg);
}

pub fn error(msg: &str) {
    write("ERROR", msg);
}

pub fn install_panic_hook() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        write("PANIC", &info.to_string());
        prev(info);
    }));
}
