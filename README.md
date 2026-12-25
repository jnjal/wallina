# Wallina — اپ دسکتاپ سبک Rust

اپ دسکتاپ سبک برای جست‌وجو در [Wallhaven](https://wallhaven.cc)، دانلود والپیپر و ست‌کردن آن روی دسکتاپ. فعلاً تمرکز روی **ویندوز** است و روی لینوکس هم اجرا می‌شود.

## چرا egui و نه Tauri؟

با **Rust + egui/eframe** ساخته شده، نه Tauri و نه Electron: یک باینری بومی سبک، بدون WebView و بدون Node. Tauri هم سبک است ولی به WebView2 و ابزارهای بیشتر نیاز دارد؛ egui اینجا ساده‌تر بیلد و تست می‌شود و برای گرید عکس کافی است.

## قابلیت‌ها

- جست‌وجوی Wallhaven API v1 با متن، برچسب، `+tag`، `-tag`، `@کاربر`، `id:شماره`، `type:png`، `like:wallpaper-id`
- **دسته‌بندی:** General / Anime / People
- **Purity:** SFW / Sketchy / NSFW (NSFW نیازمند کلید API)
- **فیلتر کامل:** مرتب‌سازی (تازه‌ترین، مرتبط، تصادفی، پربازدید، محبوب، برترین‌ها، داغ)، ترتیب صعودی/نزولی، بازه زمانی toplist، seed تصادفی، حداقل رزولوشن، رزولوشن دقیق، نسبت تصویر، رنگ، حذف برچسب، صفحه‌بندی
- پیش‌نمایش بزرگ، دانلود و ذخیره محلی، ست‌کردن والپیپر دسکتاپ
- علاقه‌مندی‌ها و تاریخچه محلی، تنظیمات و کلید API ذخیره‌شده روی همان دستگاه
- رابط تیره فارسی، گرید تصاویر با بارگذاری تنبل بندانگشتی‌ها

## کلید API

برای NSFW و دیدن محتوای کامل، از [wallhaven.cc/settings/account](https://wallhaven.cc/settings/account) کلید API بگیر و در دکمه «تنظیمات» داخل اپ واردش کن. کلید فقط در فایل تنظیمات محلی خودت ذخیره می‌شود و جایی فرستاده نمی‌شود جز خود وال‌هیون.

## اجرا از سورس

پیش‌نیاز: [Rust](https://rustup.rs)

```bash
cargo run --release
```

تست‌ها:

```bash
cargo test
cargo build --release
```

## بیلد ویندوز (exe)

روی خود ویندوز:

```powershell
cargo build --release
# خروجی: target\release\wallina.exe
```

یا بدون نصب چیزی، از تب **Actions** همین ریپو workflow به نام `build-windows` را اجرا کن تا `wallina.exe` به‌صورت artifact ساخته شود (فایل `.github/workflows/build-windows.yml`).

ست‌کردن والپیپر در ویندوز با `SystemParametersInfoW` انجام می‌شود. در لینوکس به‌ترتیب `gsettings` (GNOME)، `swww`، `feh`، `swaybg` و `plasma-apply-wallpaperimage` امتحان می‌شوند.

## دانلودها و داده‌ها

والپیپرها پیش‌فرض در `Pictures/Wallina` ذخیره می‌شوند (در تنظیمات قابل تغییر است). علاقه‌مندی‌ها، تاریخچه، فیلترها و کلید API در پوشه کانفیگ کاربر ذخیره می‌شوند.
