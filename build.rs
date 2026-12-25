// Materializes binary assets (font, icon) from their base64 text copies
// (the GitHub connector used for pushes only accepts UTF-8 files), then
// compiles the Slint UI and embeds the Windows .exe icon.
fn decode_b64(input: &str) -> Vec<u8> {
    fn val(c: u8) -> Option<u8> {
        match c {
            b'A'..=b'Z' => Some(c - b'A'),
            b'a'..=b'z' => Some(c - b'a' + 26),
            b'0'..=b'9' => Some(c - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let (mut buf, mut bits) = (0u32, 0);
    for &c in input.as_bytes() {
        if c == b'=' { break; }
        if let Some(v) = val(c) {
            buf = (buf << 6) | v as u32;
            bits += 6;
            if bits >= 8 { bits -= 8; out.push((buf >> bits) as u8); }
        }
    }
    out
}

fn materialize(b64_path: &str, out_path: &str) {
    println!("cargo:rerun-if-changed={b64_path}");
    let bytes = decode_b64(&std::fs::read_to_string(b64_path).expect("read b64 asset"));
    let current = std::fs::read(out_path).unwrap_or_default();
    if current != bytes {
        std::fs::write(out_path, bytes).expect("write binary asset");
    }
}

fn main() {
    materialize("assets/fonts/Vazirmatn.ttf.b64", "assets/fonts/Vazirmatn.ttf");
    materialize("assets/icon.png.b64", "assets/icon.png");
    println!("cargo:rerun-if-changed=ui/app.slint");
    slint_build::compile("ui/app.slint").expect("compile Slint UI");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let ico = decode_b64(include_str!("assets/icon.ico.b64"));
        let path = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("icon.ico");
        std::fs::write(&path, ico).expect("write icon.ico");
        #[cfg(windows)]
        {
            let mut res = winresource::WindowsResource::new();
            res.set_icon(path.to_str().unwrap());
            res.compile().expect("embed exe icon");
        }
    }
}
