//! Ten color themes: five light (white) and five dark (black),
//! each with a different accent color.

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
        bg: (247, 247, 250),
        panel: (255, 255, 255),
        card: (255, 255, 255),
        input: (240, 240, 245),
        text: (24, 24, 32),
        muted: (110, 110, 125),
        border: (226, 226, 235),
        accent,
        accent_text: (255, 255, 255),
    }
}

const fn dark(
    name_en: &'static str,
    name_fa: &'static str,
    accent: (u8, u8, u8),
) -> Palette {
    Palette {
        name_en,
        name_fa,
        dark: true,
        bg: (13, 13, 18),
        panel: (20, 20, 28),
        card: (26, 26, 36),
        input: (32, 32, 44),
        text: (240, 240, 246),
        muted: (150, 150, 168),
        border: (44, 44, 60),
        accent,
        accent_text: (255, 255, 255),
    }
}

/// Order matters: 0..5 light, 5..10 dark. Default theme index is 5.
pub const THEMES: [Palette; 10] = [
    light("White Violet", "سفید بنفش", (124, 77, 255)),
    light("White Blue", "سفید آبی", (30, 120, 230)),
    light("White Green", "سفید سبز", (22, 160, 100)),
    light("White Orange", "سفید نارنجی", (235, 120, 25)),
    light("White Pink", "سفید صورتی", (230, 70, 140)),
    dark("Black Violet", "مشکی بنفش", (150, 105, 255)),
    dark("Black Blue", "مشکی آبی", (70, 155, 255)),
    dark("Black Green", "مشکی سبز", (60, 205, 140)),
    dark("Black Amber", "مشکی کهربایی", (245, 165, 45)),
    dark("Black Rose", "مشکی رز", (245, 90, 130)),
];

/// Idea 5: pick the palette (same light/dark family as `current`) whose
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
    THEMES.get(index).copied().unwrap_or(THEMES[5])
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
        assert_eq!(palette(99), THEMES[5]);
    }
}
