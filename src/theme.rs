//! Ten color themes: five light (white) and five dark (deep blue glass),
//! each with a different accent color. The default is Black Amber, a warm
//! amber accent over a deep navy studio backdrop.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub name_en: &'static str,
    pub name_fa: &'static str,
    pub dark: bool,
    pub bg: (u8, u8, u8),
    pub panel: (u8, u8, u8),
    pub card: (u8, u8, u8),
    pub input: (u8, u8, u8),
    pub text: (u8, u8, u8),
    pub muted: (u8, u8, u8),
    pub border: (u8, u8, u8),
    pub accent: (u8, u8, u8),
    pub accent_text: (u8, u8, u8),
}

const fn light(
    name_en: &'static str,
    name_fa: &'static str,
    accent: (u8, u8, u8),
) -> Palette {
    Palette {
        name_en,
        name_fa,
        dark: false,
        bg: (244, 246, 252),
        panel: (255, 255, 255),
        card: (255, 255, 255),
        input: (239, 242, 250),
        text: (20, 22, 34),
        muted: (104, 108, 132),
        border: (221, 226, 240),
        accent,
        accent_text: (255, 255, 255),
    }
}

const fn dark(
    name_en: &'static str,
    name_fa: &'static str,
    accent: (u8, u8, u8),
    accent_text: (u8, u8, u8),
) -> Palette {
    Palette {
        name_en,
        name_fa,
        dark: true,
        bg: (9, 17, 32),
        panel: (13, 23, 42),
        card: (22, 36, 62),
        input: (17, 30, 52),
        text: (238, 243, 252),
        muted: (150, 170, 200),
        border: (48, 68, 104),
        accent,
        accent_text,
    }
}

/// Order matters: 0..5 light, 5..10 dark. Default theme index is 8
/// (Black Amber: amber accent with dark text on deep blue glass).
pub const THEMES: [Palette; 10] = [
    light("White Violet", "سفید بنفش", (124, 77, 255)),
    light("White Blue", "سفید آبی", (37, 117, 240)),
    light("White Green", "سفید سبز", (16, 160, 100)),
    light("White Orange", "سفید نارنجی", (240, 120, 20)),
    light("White Pink", "سفید صورتی", (235, 64, 140)),
    dark("Black Violet", "مشکی بنفش", (157, 124, 255), (255, 255, 255)),
    dark("Black Blue", "مشکی آبی", (96, 165, 250), (255, 255, 255)),
    dark("Black Green", "مشکی سبز", (52, 211, 153), (255, 255, 255)),
    dark("Black Amber", "مشکی کهربایی", (255, 200, 61), (24, 20, 10)),
    dark("Black Rose", "مشکی رز", (251, 113, 133), (255, 255, 255)),
];

/// Default theme index used when the stored value is missing or invalid.
pub const DEFAULT_THEME: usize = 8;

/// Pick the palette (same light/dark family as `current`) whose
/// accent is closest to the wallpaper's dominant color, and return that
/// color too so the accent can match the wallpaper exactly.
pub fn nearest_for_color(hex: &str, current: usize) -> Option<(usize, (u8, u8, u8))> {
    let h = hex.trim().trim_start_matches('#');
    if h.len() != 6 { return None; }
    let v = u32::from_str_radix(h, 16).ok()?;
    let c = ((v >> 16) as u8, (v >> 8) as u8, v as u8);
    let dark = palette(current).dark;
    let mut best = (usize::MAX, current);
    for (i, t) in THEMES.iter().enumerate() {
        if t.dark != dark { continue; }
        let d = (t.accent.0 as i32 - c.0 as i32).pow(2)
            + (t.accent.1 as i32 - c.1 as i32).pow(2)
            + (t.accent.2 as i32 - c.2 as i32).pow(2);
        if (d as usize) < best.0 { best = (d as usize, i); }
    }
    Some((best.1, c))
}

pub fn palette(index: usize) -> Palette {
    THEMES.get(index).copied().unwrap_or(THEMES[DEFAULT_THEME])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn five_light_five_dark() {
        assert_eq!(THEMES.len(), 10);
        assert_eq!(THEMES.iter().filter(|t| !t.dark).count(), 5);
        assert_eq!(THEMES.iter().filter(|t| t.dark).count(), 5);
        // Accents are all distinct.
        for i in 0..10 {
            for j in i + 1..10 {
                assert_ne!(THEMES[i].accent, THEMES[j].accent);
            }
        }
        assert_eq!(palette(99), THEMES[DEFAULT_THEME]);
        assert!(THEMES[DEFAULT_THEME].dark);
        // Default is the warm amber palette with dark text on accent.
        assert_eq!(THEMES[DEFAULT_THEME].name_en, "Black Amber");
    }
}
