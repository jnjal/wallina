# والینا (Wallina)

**اپ دسکتاپ سبک با Rust برای جست‌وجو در [Wallhaven](https://wallhaven.cc)، دانلود والپیپر و ست‌کردن آن روی دسکتاپ.**

[English](README.md)

والینا یک باینری بومی واحد با **Rust + egui/eframe** است؛ بدون Electron، بدون WebView و بدون Node. در API وال‌هیون جست‌وجو می‌کند، گرید بندانگشتی سریع نشان می‌دهد و پیش‌نمایش، دانلود، علاقه‌مندی و ست‌کردن والپیپر با یک کلیک ممکن است. تمرکز اصلی روی ویندوز است و لینوکس هم پشتیبانی می‌شود.

<!-- اسکرین‌شات اینجا اضافه شود: docs/screenshot.png -->

## قابلیت‌ها

- **جست‌وجوی کامل وال‌هیون:** متن، برچسب، `+tag`، `-tag`، `@کاربر`، `id:شماره`، `type:png`، `like:wallpaper-id`
- **دسته‌بندی:** General / Anime / People
- **Purity:** SFW / Sketchy / NSFW (NSFW نیازمند کلید API)
- **فیلتر کامل:** مرتب‌سازی (تازه‌ترین، مرتبط، تصادفی، پربازدید، محبوب، برترین‌ها، داغ)، ترتیب صعودی/نزولی، بازه زمانی toplist، seed تصادفی، حداقل و دقیق رزولوشن، نسبت تصویر، رنگ، حذف برچسب، صفحه‌بندی
- **پیش‌نمایش و اعمال:** پیش‌نمایش بزرگ، دانلود محلی، ست‌کردن والپیپر با یک کلیک
- **کتابخانه:** علاقه‌مندی‌ها و تاریخچه محلی، فیلترها و تنظیمات ذخیره‌شده
- رابط تیره فارسی با بارگذاری تنبل بندانگشتی‌ها

## دانلود

آخرین بیلد ویندوز را از تب [Actions](../../actions) بگیر: workflow به نام `build-windows` را اجرا کن (یا آخرین اجرایش را باز کن) و artifact به نام `wallina` شامل `wallina.exe` را دانلود کن.

## کلید API

برای NSFW و محتوای کامل، از [wallhaven.cc/settings/account](https://wallhaven.cc/settings/account) کلید API بگیر و در تنظیمات اپ واردش کن. کلید فقط در فایل تنظیمات محلی خودت ذخیره می‌شود و جایی فرستاده نمی‌شود جز خود وال‌هیون.

## اجرا از سورس

پیش‌نیاز: [Rust](https://rustup.rs)

```bash
git clone https://github.com/jnjal/wallina.git
cd wallina
cargo run --release
```

تست‌ها:

```bash
cargo test
cargo build --release
```

### ویندوز

```powershell
cargo build --release
# خروجی: target\release\wallina.exe
```

یا بدون نصب چیزی، workflow `build-windows` در GitHub Actions را اجرا کن تا `wallina.exe` ساخته شود.

### لینوکس

```bash
cargo build --release
# خروجی: target/release/wallina
```

## ست‌کردن والپیپر چطور کار می‌کند؟

- **ویندوز:** `SystemParametersInfoW`
- **لینوکس:** به‌ترتیب `gsettings` (GNOME)، `swww`، `feh`، `swaybg` و `plasma-apply-wallpaperimage` (KDE)

دانلودها پیش‌فرض در `Pictures/Wallina` ذخیره می‌شوند (در تنظیمات قابل تغییر است). علاقه‌مندی‌ها، تاریخچه، فیلترها و کلید API در پوشه کانفیگ کاربر ذخیره می‌شوند.

## چرا egui و نه Tauri/Electron؟

یک باینری بومی سبک، بدون WebView و بدون Node. Tauri هم سبک است ولی به WebView2 و ابزارهای بیشتر نیاز دارد؛ egui اینجا ساده‌تر بیلد و تست می‌شود و برای گرید عکس کافی است.

## لایسنس

MIT
