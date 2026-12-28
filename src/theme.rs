//! Default Rust/UI (shadcn-style) theme only: one light, one dark.
//! Token values mirror rust-ui.com (:root and .dark).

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

pub const THEMES: [Palette; 2] = [
    Palette {
        name_en: "Light", name_fa: "روشن", dark: false,
        bg: "#ffffff", panel: "#ffffff", card: "#ffffff", input: "#f5f5f5",
        text: "#0a0a0a", muted: "#737373", border: "#e5e5e5",
        accent: "#171717", accent_text: "#fafafa",
    },
    Palette {
        name_en: "Dark", name_fa: "تیره", dark: true,
        bg: "#0a0a0a", panel: "#0a0a0a", card: "#171717", input: "#262626",
        text: "#fafafa", muted: "#a1a1a1", border: "#262626",
        accent: "#e5e5e5", accent_text: "#171717",
    },
];
pub const DEFAULT_THEME: usize = 1; // dark

pub fn palette(index: usize) -> Palette {
    THEMES.get(index).copied().unwrap_or(THEMES[DEFAULT_THEME])
}

/// Migrate a stored theme index from the old 10 color themes
/// (0–4 light, 5–9 dark) to the new light/dark pair (0/1).
pub fn migrate(index: usize) -> usize {
    match index {
        0 | 1 => index,
        2..=4 => 0,
        _ => 1,
    }
}

impl Palette {
    pub fn css_vars(&self) -> String {
        format!(
            "--scheme:{};--bg:{};--panel:{};--card:{};--input:{};--text:{};--muted:{};--border:{};--accent:{};--accent-text:{};",
            if self.dark { "dark" } else { "light" }, self.bg, self.panel, self.card, self.input, self.text, self.muted,
            self.border, self.accent, self.accent_text
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn light_dark_only() {
        assert_eq!(THEMES.len(), 2);
        assert!(!THEMES[0].dark && THEMES[1].dark);
        assert_eq!(palette(99).name_en, "Dark");
    }
    #[test]
    fn migration() {
        assert_eq!(migrate(0), 0);
        assert_eq!(migrate(3), 0); // old White Orange -> light
        assert_eq!(migrate(8), 1); // old Black Amber -> dark
        assert_eq!(migrate(9), 1);
    }
}
