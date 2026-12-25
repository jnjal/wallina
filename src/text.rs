//! Persian/Arabic display text for egui.
//!
//! egui's default font has no Persian glyphs (they render as tofu boxes)
//! and egui does not shape Arabic script or reorder bidirectional text.
//! We therefore embed Vazirmatn and convert logical-order Persian strings
//! to presentation forms in visual order before handing them to egui.
//! This is display-only: stored/user-entered text stays in logical order.

use std::sync::Arc;

pub const FONT_NAME: &str = "Vazirmatn";
const FONT_B64: &str = include_str!("../assets/fonts/Vazirmatn.ttf.b64");

/// Minimal base64 decoder so binary assets can live in the repo as text
/// (the GitHub connector used for pushes only accepts UTF-8 files).
pub fn decode_b64(input: &str) -> Vec<u8> {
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
    let mut buf: u32 = 0;
    let mut bits = 0;
    for &c in input.as_bytes() {
        if c == b'=' { break; }
        if let Some(v) = val(c) {
            buf = (buf << 6) | v as u32;
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push((buf >> bits) as u8);
            }
        }
    }
    out
}

pub fn font_bytes() -> Vec<u8> { decode_b64(FONT_B64) }

pub fn font_definitions() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        FONT_NAME.to_owned(),
        Arc::new(egui::FontData::from_owned(font_bytes())),
    );
    // Vazirmatn first so Persian (and Latin) text uses it; egui's bundled
    // fonts stay as fallback for symbols/emoji it may not cover.
    fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default()
        .insert(0, FONT_NAME.to_owned());
    fonts
        .families
        .entry(egui::FontFamily::Monospace)
        .or_default()
        .push(FONT_NAME.to_owned());
    fonts
}

pub fn install_fonts(ctx: &egui::Context) {
    ctx.set_fonts(font_definitions());
}

fn has_arabic(s: &str) -> bool {
    s.chars().any(|c| ('\u{0600}'..='\u{06ff}').contains(&c))
}

/// Convert a logical-order string containing Persian/Arabic into the
/// presentation-form, visual-order string egui can render correctly.
/// Strings without Arabic-script characters are returned unchanged.
pub fn fa(text: impl AsRef<str>) -> String {
    let text = text.as_ref();
    if !has_arabic(text) {
        return text.to_owned();
    }
    let shaped = ar_reshaper::ArabicReshaper::default().reshape(text);
    let bidi = unicode_bidi::BidiInfo::new(&shaped, None);
    let mut out = String::with_capacity(shaped.len());
    for para in &bidi.paragraphs {
        let line = para.range.clone();
        out.push_str(&bidi.reorder_line(para, line));
    }
    if out.is_empty() {
        shaped
    } else {
        out
    }
}

/// egui widget helpers that run display text through [`fa`] first.
pub trait FaUi {
    fn fa_label(&mut self, text: impl AsRef<str>) -> egui::Response;
    fn fa_heading(&mut self, text: impl AsRef<str>) -> egui::Response;
    fn fa_button(&mut self, text: impl AsRef<str>) -> egui::Response;
    fn fa_selectable_label(&mut self, checked: bool, text: impl AsRef<str>) -> egui::Response;
    fn fa_checkbox(&mut self, checked: &mut bool, text: impl AsRef<str>) -> egui::Response;
    fn fa_radio_value<T: PartialEq>(
        &mut self,
        current: &mut T,
        selected: T,
        text: impl AsRef<str>,
    ) -> egui::Response;
    fn fa_selectable_value<T: PartialEq>(
        &mut self,
        current: &mut T,
        selected: T,
        text: impl AsRef<str>,
    ) -> egui::Response;
    fn fa_hyperlink_to(&mut self, text: impl AsRef<str>, url: impl AsRef<str>) -> egui::Response;
}

impl FaUi for egui::Ui {
    fn fa_label(&mut self, text: impl AsRef<str>) -> egui::Response {
        self.label(fa(text))
    }
    fn fa_heading(&mut self, text: impl AsRef<str>) -> egui::Response {
        self.heading(fa(text))
    }
    fn fa_button(&mut self, text: impl AsRef<str>) -> egui::Response {
        self.button(fa(text))
    }
    fn fa_selectable_label(&mut self, checked: bool, text: impl AsRef<str>) -> egui::Response {
        self.selectable_label(checked, fa(text))
    }
    fn fa_checkbox(&mut self, checked: &mut bool, text: impl AsRef<str>) -> egui::Response {
        self.checkbox(checked, fa(text))
    }
    fn fa_radio_value<T: PartialEq>(
        &mut self,
        current: &mut T,
        selected: T,
        text: impl AsRef<str>,
    ) -> egui::Response {
        self.radio_value(current, selected, fa(text))
    }
    fn fa_selectable_value<T: PartialEq>(
        &mut self,
        current: &mut T,
        selected: T,
        text: impl AsRef<str>,
    ) -> egui::Response {
        self.selectable_value(current, selected, fa(text))
    }
    fn fa_hyperlink_to(&mut self, text: impl AsRef<str>, url: impl AsRef<str>) -> egui::Response {
        self.hyperlink_to(fa(text), url.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latin_text_unchanged() {
        assert_eq!(fa("Wallina 1920x1080"), "Wallina 1920x1080");
    }

    #[test]
    fn persian_is_shaped_and_reordered() {
        let out = fa("سلام");
        // Logical-order input must not survive as-is: letters become
        // presentation forms (U+FB50..U+FEFF) in visual order.
        assert_ne!(out, "سلام");
        assert!(out.chars().all(|c| ('\u{fb50}'..='\u{feff}').contains(&c)), "{out:?}");
    }

    #[test]
    fn persian_letters_pe_che_zhe_gaf_shape() {
        let out = fa("پچژگ");
        assert_ne!(out, "پچژگ");
        assert!(out.chars().all(|c| ('\u{fb50}'..='\u{feff}').contains(&c)), "{out:?}");
    }

    #[test]
    fn mixed_text_keeps_latin() {
        let out = fa("General عمومی");
        assert!(out.contains("General"), "{out:?}");
        assert!(!out.contains("عمومی"), "{out:?}");
    }

    #[test]
    fn vazirmatn_is_primary_font() {
        let fonts = font_definitions();
        assert!(fonts.font_data.contains_key(FONT_NAME));
        assert_eq!(
            fonts.families[&egui::FontFamily::Proportional].first().map(String::as_str),
            Some(FONT_NAME)
        );
        assert!(font_bytes().len() > 100_000);
    }
}
