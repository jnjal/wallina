//! Ten themes (5 light, 5 dark) exposed as CSS variables for the
//! Rust/UI-style (shadcn-like) component layer.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub name_en: &'static str,
    pub name_fa: &'static str,
    pub dark: bool,
    pub bg: &'static str,
    pub panel: &'static str,
    pub card: &'static str,
    pub input: &'static str,
    pub text: &'static str,
    pub muted: &'static str,
    pub border: &'static str,
    pub accent: &'static str,
    pub accent_text: &'static str,
}

const fn light(name_en: &'static str, name_fa: &'static str, accent: &'static str) -> Palette {
    Palette {
        name_en, name_fa, dark: false,
        bg: "#f4f6fc", panel: "#ffffff", card: "#ffffff", input: "#eef2fa",
        text: "#141622", muted: "#686c84", border: "#dde2f0",
        accent, accent_text: "#ffffff",
    }
}
const fn dark(name_en: &'static str, name_fa: &'static str, accent: &'static str, accent_text: &'static str) -> Palette {
    Palette {
        name_en, name_fa, dark: true,
        bg: "#091120", panel: "#0d172a", card: "#16243e", input: "#111e34",
        text: "#eef3fc", muted: "#96aac8", border: "#304468",
        accent, accent_text,
    }
}

pub const THEMES: [Palette; 10] = [
    light("White Violet", "سفید بنفش", "#7c4dff"),
    light("White Blue", "سفید آبی", "#2575f0"),
    light("White Green", "سفید سبز", "#10a064"),
    light("White Orange", "سفید نارنجی", "#f07814"),
    light("White Pink", "سفید صورتی", "#eb408c"),
    dark("Black Violet", "مشکی بنفش", "#9d7cff", "#ffffff"),
    dark("Black Blue", "مشکی آبی", "#60a5fa", "#ffffff"),
    dark("Black Green", "مشکی سبز", "#34d399", "#ffffff"),
    dark("Black Amber", "مشکی کهربایی", "#ffc83d", "#18140a"),
    dark("Black Rose", "مشکی رز", "#fb7185", "#ffffff"),
];
pub const DEFAULT_THEME: usize = 8;

pub fn palette(index: usize) -> Palette {
    THEMES.get(index).copied().unwrap_or(THEMES[DEFAULT_THEME])
}

impl Palette {
    pub fn css_vars(&self, custom_accent: &str) -> String {
        let accent = if custom_accent.trim().is_empty() { self.accent } else { custom_accent.trim() };
        format!(
            "--bg:{};--panel:{};--card:{};--input:{};--text:{};--muted:{};--border:{};--accent:{};--accent-text:{};",
            self.bg, self.panel, self.card, self.input, self.text, self.muted,
            self.border, accent, self.accent_text
        )
    }
}

/// Nearest same-family theme for a wallpaper color (theme sync).
pub fn nearest_for_color(hex: &str, current: usize) -> Option<(usize, String)> {
    let h = hex.trim().trim_start_matches('#');
    if h.len() != 6 { return None; }
    let v = u32::from_str_radix(h, 16).ok()?;
    let c = ((v >> 16) as i32, ((v >> 8) & 0xff) as i32, (v & 0xff) as i32);
    let dark = palette(current).dark;
    let mut best = (i32::MAX, current);
    for (i, t) in THEMES.iter().enumerate() {
        if t.dark != dark { continue; }
        let a = u32::from_str_radix(t.accent.trim_start_matches('#'), 16).unwrap_or(0);
        let d = (((a >> 16) as i32 - c.0).pow(2))
            + ((((a >> 8) & 0xff) as i32 - c.1).pow(2))
            + (((a & 0xff) as i32 - c.2).pow(2));
        if d < best.0 { best = (d, i); }
    }
    Some((best.1, format!("#{h}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ten_themes() {
        assert_eq!(THEMES.iter().filter(|t| !t.dark).count(), 5);
        assert_eq!(THEMES.iter().filter(|t| t.dark).count(), 5);
        assert_eq!(palette(99).name_en, "Black Amber");
    }
}
