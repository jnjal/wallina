//! API-key protection at rest. Windows: DPAPI (per-user), stored as
//! `dpapi:<base64>`. Other platforms / legacy values: plaintext passthrough.

const PREFIX: &str = "dpapi:";

pub fn protect(plain: &str) -> String {
    #[cfg(windows)]
    {
        if let Some(blob) = dpapi(plain.as_bytes(), true) {
            return format!("{PREFIX}{}", b64_encode(&blob));
        }
    }
    plain.to_string()
}

/// Returns Some(plaintext) when the stored value was protected and could be
/// decrypted; None means "keep the stored value as-is" (legacy plaintext).
pub fn unprotect(stored: &str) -> Option<String> {
    let rest = stored.strip_prefix(PREFIX)?;
    #[cfg(windows)]
    {
        let blob = b64_decode(rest)?;
        let plain = dpapi(&blob, false)?;
        return String::from_utf8(plain).ok();
    }
    #[cfg(not(windows))]
    {
        let _ = rest;
        None
    }
}

#[cfg(windows)]
fn dpapi(data: &[u8], encrypt: bool) -> Option<Vec<u8>> {
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB,
    };
    use windows_sys::Win32::Foundation::LocalFree;
    unsafe {
        let input = CRYPT_INTEGER_BLOB {
            cbData: data.len() as u32,
            pbData: data.as_ptr() as *mut u8,
        };
        let mut output = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        let ok = if encrypt {
            CryptProtectData(&input, std::ptr::null(), std::ptr::null(), std::ptr::null_mut(), std::ptr::null(), 0, &mut output)
        } else {
            CryptUnprotectData(&input, std::ptr::null_mut(), std::ptr::null(), std::ptr::null_mut(), std::ptr::null(), 0, &mut output)
        };
        if ok == 0 || output.pbData.is_null() { return None; }
        let out = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData as _);
        Some(out)
    }
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn b64_encode(data: &[u8]) -> String {
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(B64[(n >> 18) as usize & 63] as char);
        out.push(B64[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { B64[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { B64[n as usize & 63] as char } else { '=' });
    }
    out
}

pub fn b64_decode(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some((c - b'A') as u32),
            b'a'..=b'z' => Some((c - b'a' + 26) as u32),
            b'0'..=b'9' => Some((c - b'0' + 52) as u32),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let bytes: Vec<u8> = s.bytes().filter(|c| !c.is_ascii_whitespace()).collect();
    let mut out = Vec::new();
    for chunk in bytes.chunks(4) {
        if chunk.len() < 2 { return None; }
        let mut n: u32 = 0;
        let mut pad = 0;
        for i in 0..4 {
            n <<= 6;
            match chunk.get(i) {
                Some(b'=') | None => pad += 1,
                Some(c) => n |= val(*c)?,
            }
        }
        out.push((n >> 16) as u8);
        if pad < 2 { out.push((n >> 8) as u8); }
        if pad < 1 { out.push(n as u8); }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn b64_roundtrip() {
        for s in ["", "a", "ab", "abc", "hello world", "کلید"] {
            assert_eq!(b64_decode(&b64_encode(s.as_bytes())).unwrap(), s.as_bytes());
        }
    }
    #[test]
    fn legacy_plaintext_kept() {
        assert!(unprotect("plain-key").is_none());
    }
}
