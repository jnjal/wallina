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
    pub sorting: String,   // date_added relevance random views favorites toplist hot
    pub order: String,     // desc asc
    pub top_range: String, // 1d 3d 1w 1M 3M 6M 1y
    pub atleast: String,   // e.g. 1920x1080
    pub resolutions: String, // comma list exact
    pub ratios: String,    // comma list e.g. 16x9,21x9
    pub color: String,     // hex without #
    pub page: u32,
    pub seed: String,
}
impl Default for Filters {
    fn default() -> Self {
        Self { query: String::new(), exclude_tags: String::new(), general: true, anime: true, people: true,
            sfw: true, sketchy: false, nsfw: false, sorting: "date_added".into(), order: "desc".into(),
            top_range: "1M".into(), atleast: String::new(), resolutions: String::new(), ratios: String::new(),
            color: String::new(), page: 1, seed: String::new() }
    }
}
impl Filters {
    pub fn categories(&self) -> String { format!("{}{}{}", b(self.general), b(self.anime), b(self.people)) }
    pub fn purity(&self) -> String { format!("{}{}{}", b(self.sfw), b(self.sketchy), b(self.nsfw)) }
    pub fn search_text(&self) -> String {
        let mut q = self.query.trim().to_string();
        for t in self.exclude_tags.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            if !q.is_empty() { q.push(' '); }
            q.push('-'); q.push_str(t.trim_start_matches('-'));
        }
        q
    }
    pub fn to_query(&self, api_key: &str) -> Vec<(String, String)> {
        let mut v: Vec<(String,String)> = vec![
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
        if self.sorting == "random" && !self.seed.trim().is_empty() { v.push(("seed".into(), self.seed.trim().into())); }
        if !api_key.trim().is_empty() { v.push(("apikey".into(), api_key.trim().into())); }
        v
    }
    pub fn url(&self, api_key: &str) -> String {
        let qs = self.to_query(api_key).iter().map(|(k,val)| format!("{}={}", enc(k), enc(val))).collect::<Vec<_>>().join("&");
        format!("https://wallhaven.cc/api/v1/search?{qs}")
    }
}
fn b(x: bool) -> char { if x {'1'} else {'0'} }
fn clean_list(s: &str) -> String { s.split(',').map(str::trim).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(",") }
pub fn enc(s: &str) -> String {
    let mut out = String::new();
    for byte in s.bytes() {
        match byte { b'A'..=b'Z'|b'a'..=b'z'|b'0'..=b'9'|b'-'|b'_'|b'.'|b'~'|b',' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")) }
    }
    out
}
pub const SORTINGS: &[(&str,&str,&str)] = &[("date_added","تازه‌ترین","Newest"),("relevance","مرتبط‌ترین","Relevance"),("random","تصادفی","Random"),("views","پربازدید","Most views"),("favorites","محبوب‌ترین","Most favorites"),("toplist","برترین‌ها","Toplist"),("hot","داغ","Hot")];
pub const TOP_RANGES: &[(&str,&str,&str)] = &[("1d","۱ روز","1 day"),("3d","۳ روز","3 days"),("1w","۱ هفته","1 week"),("1M","۱ ماه","1 month"),("3M","۳ ماه","3 months"),("6M","۶ ماه","6 months"),("1y","۱ سال","1 year")];
pub const RESOLUTIONS: &[&str] = &["","1280x720","1366x768","1600x900","1920x1080","1920x1200","2560x1440","2560x1600","3440x1440","3840x2160","5120x2880","1080x1920","1440x2560"];
pub const RATIOS: &[&str] = &["","16x9","16x10","21x9","32x9","4x3","5x4","1x1","9x16","10x16","9x21"];
pub const COLORS: &[(&str,&str,&str)] = &[("","همه","All"),("660000","قرمز تیره","Dark red"),("990000","قرمز","Red"),("cc0000","قرمز روشن","Bright red"),("cc3333","قرمز","Red"),("ea4c88","صورتی","Pink"),("993399","بنفش","Purple"),("663399","بنفش تیره","Dark purple"),("333399","آبی تیره","Dark blue"),("0066cc","آبی","Blue"),("0099cc","آبی روشن","Light blue"),("66cccc","فیروزه‌ای","Turquoise"),("77cc33","سبز روشن","Light green"),("669900","سبز","Green"),("336600","سبز تیره","Dark green"),("666600","زیتونی","Olive"),("999900","زرد تیره","Dark yellow"),("cccc33","زرد","Yellow"),("ffff00","زرد روشن","Bright yellow"),("ffcc33","طلایی","Gold"),("ff9900","نارنجی","Orange"),("ff6600","نارنجی تیره","Dark orange"),("cc6633","قهوه‌ای روشن","Light brown"),("996633","قهوه‌ای","Brown"),("663300","قهوه‌ای تیره","Dark brown"),("000000","مشکی","Black"),("999999","خاکستری","Gray"),("cccccc","خاکستری روشن","Light gray"),("ffffff","سفید","White"),("424153","خاکستری آبی","Blue gray")];

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn bits() { let mut f=Filters::default(); assert_eq!(f.categories(),"111"); assert_eq!(f.purity(),"100"); f.anime=false; f.sketchy=true; f.nsfw=true; assert_eq!(f.categories(),"101"); assert_eq!(f.purity(),"111"); }
    #[test] fn exclude_and_url() { let mut f=Filters::default(); f.query="cat".into(); f.exclude_tags="dog, -bird".into(); f.sorting="toplist".into(); f.color="#ff6600".into(); let u=f.url("KEY"); assert!(u.contains("q=cat%20-dog%20-bird")); assert!(u.contains("topRange=1M")); assert!(u.contains("colors=ff6600")); assert!(u.contains("apikey=KEY")); }
    #[test] fn seed_only_random() { let mut f=Filters::default(); f.seed="abc".into(); assert!(!f.url("").contains("seed=")); f.sorting="random".into(); assert!(f.url("").contains("seed=abc")); }
}
