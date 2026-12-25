// Embeds the Windows .exe icon. The .ico is stored base64-encoded in the
// repo (text-only pushes) and decoded here at build time.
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

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico.b64");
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
