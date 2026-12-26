//! Kaydetme / dışa aktarma / panoya kopyalama yardımcıları.

use crate::config::{self, Settings};
use image::{DynamicImage, RgbaImage};
use std::path::{Path, PathBuf};

pub const SAVE_FILTERS: [(&str, &str); 4] = [
    ("png", "PNG görüntü (*.png)"),
    ("jpg", "JPEG görüntü (*.jpg)"),
    ("bmp", "BMP görüntü (*.bmp)"),
    ("html", "HTML (gömülü PNG + URL)"),
];

pub fn save_png(path: &Path, img: &RgbaImage) -> Result<(), String> {
    img.save_with_format(path, image::ImageFormat::Png).map_err(|e| e.to_string())
}

/// Görüntüyü uzantıya göre kaydeder: png / jpg / bmp / html.
pub fn save_image(path: &Path, img: &RgbaImage, html_url: Option<&str>) -> Result<(), String> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "jpg" | "jpeg" => {
            let rgb = DynamicImage::ImageRgba8(img.clone()).to_rgb8();
            rgb.save_with_format(path, image::ImageFormat::Jpeg).map_err(|e| e.to_string())
        }
        "bmp" => {
            let rgb = DynamicImage::ImageRgba8(img.clone()).to_rgb8();
            rgb.save_with_format(path, image::ImageFormat::Bmp).map_err(|e| e.to_string())
        }
        "html" | "htm" => save_html(path, img, html_url),
        _ => save_png(path, img),
    }
}

pub fn save_html(path: &Path, img: &RgbaImage, html_url: Option<&str>) -> Result<(), String> {
    use base64::Engine;
    let mut png: Vec<u8> = Vec::new();
    {
        let mut cur = std::io::Cursor::new(&mut png);
        DynamicImage::ImageRgba8(img.clone())
            .write_to(&mut cur, image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
    }
    let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
    let url_line = html_url
        .map(|u| format!("<p><a href=\"{u}\">{u}</a></p>\n"))
        .unwrap_or_default();
    let html = format!(
        "<!doctype html>\n<html lang=\"tr\">\n<head>\n<meta charset=\"utf-8\">\n<title>Ekran Alıntısı</title>\n</head>\n<body>\n{url_line}<img alt=\"Ekran alıntısı\" src=\"data:image/png;base64,{b64}\">\n</body>\n</html>\n"
    );
    std::fs::write(path, html).map_err(|e| e.to_string())
}

/// Otomatik ad: `YYYY-AA-GG SS-DD-SS.png` (+ isteğe bağlı önek), çakışmada ` (2)`.
pub fn auto_save_path(settings: &Settings, ext: &str) -> PathBuf {
    let dir = settings.snips_dir();
    let prefix = settings.get_str("name_prefix");
    let now = config::formatted_now::local_now();
    let name = config::timestamp_name(&prefix, ext, &now);
    config::unique_path(&dir, &name)
}

/// "Farklı kaydet" türüne göre uzantıyı değiştirir: `ornek.png` → `ornek.jpg`.
pub fn with_filter_ext(path: &Path, filter: &str) -> PathBuf {
    if filter.is_empty() {
        return path.to_path_buf();
    }
    let target = if filter == "jpeg" { "jpg" } else { filter };
    path.with_extension(target)
}

/// Görüntüyü panoya PNG olarak kopyalar (XWayland panosu üzerinden Wayland'a yansır).
pub fn copy_image(img: &RgbaImage) -> Result<(), String> {
    let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    let (w, h) = (img.width() as usize, img.height() as usize);
    let data: Vec<u8> = img.as_raw().clone();
    cb.set_image(arboard::ImageData { width: w, height: h, bytes: data.into() })
        .map_err(|e| e.to_string())
}

pub fn copy_text(text: &str) -> Result<(), String> {
    let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    cb.set_text(text.to_string()).map_err(|e| e.to_string())
}

pub fn paste_text() -> Option<String> {
    let mut cb = arboard::Clipboard::new().ok()?;
    cb.get_text().ok()
}

/// Görüntüye yazılacak URL satırı (html_add_url açıkken).
pub fn url_for(path: &Path) -> String {
    format!("file://{}", path.to_string_lossy())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn img() -> RgbaImage {
        RgbaImage::from_pixel(8, 6, image::Rgba([96, 205, 255, 255]))
    }

    #[test]
    fn saves_png_jpg_bmp_html() {
        let dir = std::env::temp_dir().join(format!("ea-rs-fileio-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["a.png", "a.jpg", "a.bmp"] {
            let p = dir.join(name);
            save_image(&p, &img(), None).unwrap();
            let im = image::open(&p).unwrap();
            assert_eq!((im.width(), im.height()), (8, 6));
        }
        let h = dir.join("a.html");
        save_image(&h, &img(), Some("file:///tmp/a.png")).unwrap();
        let s = std::fs::read_to_string(&h).unwrap();
        assert!(s.contains("data:image/png;base64,"));
        assert!(s.contains("file:///tmp/a.png"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn filter_changes_extension() {
        let p = Path::new("/tmp/ornek.png");
        assert_eq!(with_filter_ext(p, "jpg"), PathBuf::from("/tmp/ornek.jpg"));
        assert_eq!(with_filter_ext(p, ""), PathBuf::from("/tmp/ornek.png"));
    }
}
