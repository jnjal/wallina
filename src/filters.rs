use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Filters {
    pub query: String,
    pub exclude_tags: String,
    pub general: bool,
    pub anime: bool,
    pub people: bool,
    pub sfw: bool,
    pub sketchy: bool,
    pub nsfw: bool,
    pub sorting: String,
    pub order: String,
    pub top_range: String,
    pub atleast: String,
    pub resolutions: String,
    pub ratios: String,
    pub color: String,
    pub page: u32,
    pub seed: String,
}
impl Default for Filters {
    fn default() -> Self {
        Self {
            query: String::new(), exclude_tags: String::new(),
            general: true, anime: true, people: true,
            sfw: true, sketchy: false, nsfw: false,
            sorting: "date_added".into(), order: "desc".into(),
            top_range: "1M".into(), atleast: String::new(),
            resolutions: String::new(), ratios: String::new(),
            color: String::new(), page: 1, seed: String::new(),
        }
    }
}
impl Filters {
    pub fn categories(&self) -> String { bits([self.general, self.anime, self.people]) }
    pub fn purity(&self) -> String { bits([self.sfw, self.sketchy, self.nsfw]) }
    pub fn search_text(&self) -> String {
        let mut q = self.query.trim().to_string();
        for t in self.exclude_tags.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            if !q.is_empty() { q.push(' '); }
            q.push('-');
            q.push_str(t.trim_start_matches('-'));
        }
        q
    }
    pub fn url(&self, api_key: &str) -> String {
        let mut v: Vec<(String, String)> = vec![
            ("categories".into(), self.categories()),
            ("purity".into(), self.purity()),
            ("sorting".into(), self.sorting.clone()),
            ("order".into(), self.order.clone()),
            ("page".into(), self.page.max(1).to_string()),
        ];
        let q = self.search_text();
        if !q.is_empty() { v.push(("q".into(), q)); }
        if self.sorting == "toplist" { v.push(("topRange".into(), self.top_range.clone())); }
        if !self.atleast.trim().is_empty() { v.push(("atleast".into(), self.atleast.trim().into())); }
        if !self.resolutions.trim().is_empty() { v.push(("resolutions".into(), clean_list(&self.resolutions))); }
        if !self.ratios.trim().is_empty() { v.push(("ratios".into(), clean_list(&self.ratios))); }
        let c = self.color.trim().trim_start_matches('#');
        if !c.is_empty() { v.push(("colors".into(), c.into())); }
        if self.sorting == "random" && !self.seed.trim().is_empty() {
            v.push(("seed".into(), self.seed.trim().into()));
        }
        if !api_key.trim().is_empty() { v.push(("apikey".into(), api_key.trim().into())); }
        let qs = v.iter().map(|(k, val)| format!("{}={}", enc(k), enc(val))).collect::<Vec<_>>().join("&");
        format!("https://wallhaven.cc/api/v1/search?{qs}")
    }
}
fn bits(b: [bool; 3]) -> String { b.iter().map(|x| if *x { '1' } else { '0' }).collect() }
fn clean_list(s: &str) -> String {
    s.split(',').map(str::trim).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(",")
}
pub fn enc(s: &str) -> String {
    let mut out = String::new();
    for byte in s.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b',' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}
pub const SORTINGS: &[(&str, &str, &str)] = &[
    ("date_added", "تازه‌ترین", "Newest"), ("relevance", "مرتبط‌ترین", "Relevance"),
    ("random", "تصادفی", "Random"), ("views", "پربازدید", "Most views"),
    ("favorites", "محبوب‌ترین", "Most favorites"), ("toplist", "برترین‌ها", "Toplist"),
    ("hot", "داغ", "Hot"),
];
pub const TOP_RANGES: &[(&str, &str, &str)] = &[
    ("1d", "۱ روز", "1 day"), ("3d", "۳ روز", "3 days"), ("1w", "۱ هفته", "1 week"),
    ("1M", "۱ ماه", "1 month"), ("3M", "۳ ماه", "3 months"), ("6M", "۶ ماه", "6 months"),
    ("1y", "۱ سال", "1 year"),
];
pub const RESOLUTIONS: &[&str] = &[
    "", "1280x720", "1366x768", "1600x900", "1920x1080", "1920x1200", "2560x1440",
    "2560x1600", "3440x1440", "3840x2160", "5120x2880", "1080x1920", "1440x2560",
];
pub const RATIOS: &[&str] = &["", "16x9", "16x10", "21x9", "32x9", "4x3", "5x4", "1x1", "9x16", "10x16", "9x21"];
pub const COLORS: &[&str] = &[
    "", "660000", "990000", "cc0000", "cc3333", "ea4c88", "993399", "663399", "333399",
    "0066cc", "0099cc", "66cccc", "77cc33", "669900", "336600", "666600", "999900",
    "cccc33", "ffff00", "ffcc33", "ff9900", "ff6600", "cc6633", "996633", "663300",
    "000000", "999999", "cccccc", "ffffff", "424153",
];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bits_and_url() {
        let mut f = Filters::default();
        assert_eq!(f.categories(), "111");
        assert_eq!(f.purity(), "100");
        f.query = "cat".into();
        f.exclude_tags = "dog, -bird".into();
        f.sorting = "toplist".into();
        f.color = "#ff6600".into();
        let u = f.url("KEY");
        assert!(u.contains("q=cat%20-dog%20-bird"));
        assert!(u.contains("topRange=1M"));
        assert!(u.contains("colors=ff6600"));
        assert!(u.contains("apikey=KEY"));
    }
}
