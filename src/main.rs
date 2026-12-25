#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod api; mod filters; mod storage; mod text; mod wallpaper;
use text::{fa, FaUi};

use api::{SearchResponse, Wallpaper};
use filters::{COLORS, RATIOS, RESOLUTIONS, SORTINGS, TOP_RANGES};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, Sender};

enum Msg {
    Search(Result<SearchResponse, String>),
    Thumb(String, Result<Vec<u8>, String>),
    Done(String),
}

#[derive(PartialEq, Clone, Copy)]
enum View { Browse, Favorites, History }

struct App {
    store: storage::Store,
    view: View,
    results: Vec<Wallpaper>,
    last_page: u32,
    total: u64,
    status: String,
    loading: bool,
    textures: HashMap<String, egui::TextureHandle>,
    requested: HashSet<String>,
    selected: Option<Wallpaper>,
    show_settings: bool,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
}
impl App {
    fn new() -> Self {
        let (tx, rx) = channel();
        let store = storage::Store::load();
        Self { store, view: View::Browse, results: vec![], last_page: 1, total: 0,
            status: "برای شروع جست‌وجو کن.".into(), loading: false, textures: HashMap::new(),
            requested: HashSet::new(), selected: None, show_settings: false, tx, rx }
    }
    fn search(&mut self) {
        self.loading = true; self.status = "در حال جست‌وجو…".into(); self.view = View::Browse;
        self.store.save();
        let f = self.store.filters.clone(); let key = self.store.api_key.clone(); let tx = self.tx.clone();
        std::thread::spawn(move || { let _ = tx.send(Msg::Search(api::search(&f, &key))); });
    }
    fn request_thumb(&mut self, w: &Wallpaper) {
        if self.textures.contains_key(&w.id) || self.requested.contains(&w.id) { return; }
        self.requested.insert(w.id.clone());
        let id = w.id.clone(); let url = w.thumbs.large.clone(); let tx = self.tx.clone();
        std::thread::spawn(move || { let _ = tx.send(Msg::Thumb(id, api::download_bytes(&url))); });
    }
    fn act(&mut self, w: Wallpaper, set: bool) {
        self.store.push_history(&w); self.store.save();
        let dir = self.store.download_dir(); let tx = self.tx.clone();
        self.status = if set { "در حال دانلود و ست‌کردن…".into() } else { "در حال دانلود…".into() };
        std::thread::spawn(move || {
            let msg = match wallpaper::download(&w, &dir) {
                Ok(p) if set => match wallpaper::set_wallpaper(&p) { Ok(()) => format!("والپیپر ست شد: {}", p.display()), Err(e) => format!("دانلود شد ولی ست نشد: {e}") },
                Ok(p) => format!("دانلود شد: {}", p.display()),
                Err(e) => format!("خطا: {e}"),
            };
            let _ = tx.send(Msg::Done(msg));
        });
    }
    fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Search(Ok(r)) => { self.loading=false; self.last_page=r.meta.last_page.max(1); self.total=r.meta.total;
                    if let Some(seed)=r.meta.seed { if self.store.filters.sorting=="random" && self.store.filters.seed.is_empty() { self.store.filters.seed=seed; } }
                    self.status = format!("{} نتیجه — صفحه {} از {}", self.total, self.store.filters.page, self.last_page);
                    self.results=r.data; }
                Msg::Search(Err(e)) => { self.loading=false; self.status=e; }
                Msg::Thumb(id, Ok(bytes)) => {
                    if let Ok(img) = image::load_from_memory(&bytes) {
                        let img = img.to_rgba8(); let size=[img.width() as usize, img.height() as usize];
                        let color = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
                        self.textures.insert(id.clone(), ctx.load_texture(id, color, egui::TextureOptions::LINEAR));
                    }
                }
                Msg::Thumb(_, Err(_)) => {}
                Msg::Done(s) => self.status=s,
            }
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll(ctx);
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = egui::Color32::from_rgb(18,18,24);
        visuals.window_fill = egui::Color32::from_rgb(24,24,32);
        ctx.set_visuals(visuals);

        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.fa_heading("🖼 Wallina");
                let resp = ui.add(egui::TextEdit::singleline(&mut self.store.filters.query).hint_text(fa("جست‌وجو: cat, nature, id:123, @user…")).desired_width(320.0));
                if ui.fa_button("جست‌وجو").clicked() || (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                    self.store.filters.page=1; self.search();
                }
                if ui.fa_selectable_label(self.view==View::Favorites, "♥ علاقه‌مندی‌ها").clicked() { self.view=View::Favorites; }
                if ui.fa_selectable_label(self.view==View::History, "تاریخچه").clicked() { self.view=View::History; }
                if ui.fa_button("تنظیمات").clicked() { self.show_settings=!self.show_settings; }
                if self.loading { ui.spinner(); }
            });
            if self.show_settings {
                ui.separator();
                ui.horizontal(|ui| { ui.fa_label("کلید API وال‌هیون:"); ui.add(egui::TextEdit::singleline(&mut self.store.api_key).password(true).desired_width(300.0)); });
                ui.horizontal(|ui| { ui.fa_label("پوشه دانلود (خالی = Pictures/Wallina):"); ui.add(egui::TextEdit::singleline(&mut self.store.download_dir).desired_width(360.0)); });
                if ui.fa_button("ذخیره تنظیمات").clicked() { self.store.save(); self.status="تنظیمات ذخیره شد.".into(); }
                ui.fa_label("کلید API از wallhaven.cc/settings/account گرفته می‌شود و فقط روی همین دستگاه ذخیره می‌شود. برای NSFW لازم است.");
            }
        });

        egui::SidePanel::left("filters").resizable(true).default_width(250.0).show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                let f = &mut self.store.filters;
                ui.fa_heading("دسته‌بندی"); ui.fa_checkbox(&mut f.general,"General عمومی"); ui.fa_checkbox(&mut f.anime,"Anime انیمه"); ui.fa_checkbox(&mut f.people,"People افراد");
                ui.separator(); ui.fa_heading("Purity");
                ui.fa_checkbox(&mut f.sfw,"SFW"); ui.fa_checkbox(&mut f.sketchy,"Sketchy"); ui.fa_checkbox(&mut f.nsfw,"NSFW (نیازمند کلید API)");
                ui.separator(); ui.fa_heading("مرتب‌سازی");
                for (v,label) in SORTINGS { ui.fa_radio_value(&mut f.sorting, v.to_string(), *label); }
                ui.horizontal(|ui| { ui.fa_radio_value(&mut f.order,"desc".into(),"نزولی"); ui.fa_radio_value(&mut f.order,"asc".into(),"صعودی"); });
                if f.sorting=="toplist" { ui.fa_label("بازه برترین‌ها:");
                    egui::ComboBox::from_id_salt("top").selected_text(fa(TOP_RANGES.iter().find(|(v,_)| *v==f.top_range).map(|(_,l)| *l).unwrap_or(""))).show_ui(ui,|ui|{
                        for (v,l) in TOP_RANGES { ui.fa_selectable_value(&mut f.top_range, v.to_string(), *l); }});
                }
                if f.sorting=="random" { ui.fa_label("Seed تصادفی (خالی = تازه):"); ui.text_edit_singleline(&mut f.seed);
                    if ui.fa_button("Seed تازه").clicked() { f.seed.clear(); } }
                ui.separator(); ui.fa_heading("رزولوشن و نسبت");
                ui.fa_label("حداقل رزولوشن:"); combo(ui,"atleast",&mut f.atleast,RESOLUTIONS);
                ui.fa_label("رزولوشن دقیق (با کاما):"); ui.text_edit_singleline(&mut f.resolutions);
                ui.fa_label("نسبت تصویر:"); combo(ui,"ratio",&mut f.ratios,RATIOS);
                ui.fa_label("نسبت‌های بیشتر (با کاما):"); ui.text_edit_singleline(&mut f.ratios);
                ui.separator(); ui.fa_heading("رنگ");
                egui::ComboBox::from_id_salt("color").selected_text(fa(COLORS.iter().find(|(v,_)| *v==f.color).map(|(_,l)| *l).unwrap_or("سفارشی"))).show_ui(ui,|ui|{
                    for (v,l) in COLORS { ui.fa_selectable_value(&mut f.color, v.to_string(), *l); }});
                ui.fa_label("رنگ سفارشی hex:"); ui.text_edit_singleline(&mut f.color);
                ui.separator(); ui.fa_heading("برچسب‌ها");
                ui.fa_label("حذف برچسب (با کاما):"); ui.text_edit_singleline(&mut f.exclude_tags);
                ui.fa_label("در جست‌وجو: +tag -tag @کاربر id:شماره type:png like:wallpaper-id");
                ui.separator();
                if ui.fa_button("اعمال فیلترها").clicked() { self.store.filters.page=1; self.search(); }
                if ui.fa_button("پاک‌کردن فیلترها").clicked() { self.store.filters=Default::default(); self.store.save(); }
            });
        });

        egui::TopBottomPanel::bottom("bottom").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.fa_label(&self.status);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.fa_button("بعدی ▶").clicked() && self.store.filters.page < self.last_page { self.store.filters.page+=1; self.search(); }
                    ui.fa_label(format!("صفحه {} / {}", self.store.filters.page, self.last_page));
                    if ui.fa_button("◀ قبلی").clicked() && self.store.filters.page>1 { self.store.filters.page-=1; self.search(); }
                });
            });
        });

        let items: Vec<Wallpaper> = match self.view { View::Browse=>self.results.clone(), View::Favorites=>self.store.favorites.clone(), View::History=>self.store.history.clone() };
        let mut to_act: Option<(Wallpaper,bool)> = None;
        let mut to_fav: Option<Wallpaper> = None;
        let mut to_select: Option<Wallpaper> = None;
        egui::CentralPanel::default().show(ctx, |ui| {
            if items.is_empty() { ui.centered_and_justified(|ui| ui.fa_label("چیزی نیست. جست‌وجو کن یا فیلترها را تغییر بده.")); return; }
            egui::ScrollArea::vertical().show(ui, |ui| {
                let cols = ((ui.available_width()/300.0).floor() as usize).max(1);
                for row in items.chunks(cols) {
                    ui.horizontal_top(|ui| {
                        for w in row {
                            self.request_thumb(w);
                            ui.vertical(|ui| {
                                ui.set_width(290.0);
                                if let Some(t)=self.textures.get(&w.id) {
                                    if ui.add(egui::ImageButton::new((t.id(), egui::vec2(290.0,180.0)))).clicked() { to_select=Some(w.clone()); }
                                } else { ui.add_sized([290.0,180.0], egui::Label::new(fa("در حال بارگذاری…"))); }
                                ui.fa_label(format!("{} • {} • {}", w.resolution, w.category, w.purity));
                                ui.horizontal(|ui| {
                                    if ui.fa_button("ست‌کردن").clicked() { to_act=Some((w.clone(),true)); }
                                    if ui.fa_button("دانلود").clicked() { to_act=Some((w.clone(),false)); }
                                    let fav = self.store.is_favorite(&w.id);
                                    if ui.fa_button(if fav {"♥"} else {"♡"}).clicked() { to_fav=Some(w.clone()); }
                                });
                            });
                        }
                    });
                }
            });
        });
        if let Some(w)=to_select { self.selected=Some(w); }
        if let Some(w)=to_fav { self.store.toggle_favorite(&w); self.store.save(); }
        if let Some((w,set))=to_act { self.act(w,set); }

        if let Some(w)=self.selected.clone() {
            let mut open=true; let mut act=None; let mut fav=false;
            egui::Window::new(fa(format!("والپیپر {}", w.id))).open(&mut open).resizable(true).show(ctx, |ui| {
                self.request_thumb(&w);
                if let Some(t)=self.textures.get(&w.id) { ui.image((t.id(), egui::vec2(640.0,400.0))); }
                ui.fa_label(format!("رزولوشن {} • نسبت {} • {} • {}", w.resolution, w.ratio, w.category, w.purity));
                ui.fa_label(format!("بازدید {} • علاقه‌مندی {} • حجم {:.1} MB", w.views, w.favorites, w.file_size as f64/1048576.0));
                ui.fa_hyperlink_to("صفحه در وال‌هیون", &w.url);
                ui.horizontal(|ui| {
                    if ui.fa_button("ست‌کردن روی دسکتاپ").clicked() { act=Some(true); }
                    if ui.fa_button("دانلود").clicked() { act=Some(false); }
                    if ui.fa_button(if self.store.is_favorite(&w.id) {"حذف از علاقه‌مندی‌ها"} else {"افزودن به علاقه‌مندی‌ها"}).clicked() { fav=true; }
                });
            });
            if !open { self.selected=None; }
            if fav { self.store.toggle_favorite(&w); self.store.save(); }
            if let Some(set)=act { self.act(w,set); }
        }
        if self.loading { ctx.request_repaint_after(std::time::Duration::from_millis(200)); }
    }
}
fn combo(ui:&mut egui::Ui, id:&str, value:&mut String, options:&[&str]) {
    egui::ComboBox::from_id_salt(id).selected_text(fa(if value.is_empty() {"همه"} else {value.as_str()})).show_ui(ui,|ui|{
        for o in options { ui.fa_selectable_value(value, o.to_string(), if o.is_empty() {"همه"} else {o}); }
    });
}
fn app_icon() -> egui::IconData {
    let bytes = text::decode_b64(include_str!("../assets/icon.png.b64"));
    let img = image::load_from_memory(&bytes).expect("embedded icon").to_rgba8();
    let (width, height) = (img.width(), img.height());
    egui::IconData { rgba: img.into_raw(), width, height }
}
fn main() -> eframe::Result {
    let options = eframe::NativeOptions { viewport: egui::ViewportBuilder::default().with_inner_size([1280.0,820.0]).with_title("Wallina").with_icon(app_icon()), ..Default::default() };
    eframe::run_native("wallina", options, Box::new(|cc| { text::install_fonts(&cc.egui_ctx); Ok(Box::new(App::new())) }))
}
