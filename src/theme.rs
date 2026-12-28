//! Default Rust/UI (shadcn-style) theme only: one light, one dark.
//! Palette values feed the Rust/UI design tokens emitted by [`Palette::css_vars`].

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
    /// Emits the Rust/UI design tokens (shadcn-style names) so both the
    /// vendored components and the app shell share one palette.
    pub fn css_vars(&self) -> String {
        format!(
            "--scheme:{scheme};\
             --background:{bg};--foreground:{text};\
             --card:{card};--card-foreground:{text};\
             --popover:{panel};--popover-foreground:{text};\
             --primary:{accent};--primary-foreground:{accent_text};\
             --secondary:{input};--secondary-foreground:{text};\
             --muted:{input};--muted-foreground:{muted};\
             --accent:{input};--accent-foreground:{text};\
             --border:{border};--input:{border};--ring:{muted};\
             --destructive:#dc2626;--destructive-foreground:#fff;\
             --warning:#d97706;--warning-foreground:#fff;\
             --success:#16a34a;--success-foreground:#fff;\
             --info:#2563eb;--info-foreground:#fff;",
            scheme = if self.dark { "dark" } else { "light" },
            bg = self.bg,
            text = self.text,
            card = self.card,
            panel = self.panel,
            accent = self.accent,
            accent_text = self.accent_text,
            input = self.input,
            muted = self.muted,
            border = self.border,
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
