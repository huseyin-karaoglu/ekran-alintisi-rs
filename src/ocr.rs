//! OCR: cihaz üstü metin tanıma (EasyOCR köprüsü) + satır birleştirme, tablo (TSV)
//! ve e-posta/telefon gizleme kutuları.
//!
//! EasyOCR Python paketi gerektirir; çalışma anında `easyocr` içeren bir Python
//! yorumlayıcısı aranır (EA_OCR_PYTHON ortam değişkeni, yaygın sanal ortamlar,
//! sistem python3). Bulunamazsa OCR düğmesi açıklayıcı bir hata gösterir.

use image::RgbaImage;
use std::path::PathBuf;
use std::process::{Command, Stdio};

#[derive(Clone, Debug)]
pub struct Word {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
    pub text: String,
    pub conf: f32,
}

#[derive(Clone, Debug)]
pub struct Line {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct OcrResult {
    pub words: Vec<Word>,
    pub lines: Vec<Line>,
    pub text: String,
    pub table: String,
    pub redactions: Vec<[i32; 4]>,
    pub lang: String,
}

const HELPER: &str = r#"
import sys, json
import easyocr
img_path, lang = sys.argv[1], sys.argv[2]
langs = [l for l in lang.split("+") if l] or ["tr"]
reader = easyocr.Reader(langs, gpu=False, verbose=False)
res = reader.readtext(img_path, detail=1, paragraph=False)
out = []
for box, text, conf in res:
    xs = [p[0] for p in box]
    ys = [p[1] for p in box]
    out.append([float(min(xs)), float(min(ys)), float(max(xs)), float(max(ys)), str(text), float(conf)])
json.dump(out, sys.stdout, ensure_ascii=False)
"#;

fn home() -> PathBuf {
    std::env::var("HOME").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("/home"))
}

fn has_easyocr(py: &str) -> bool {
    // Gerçek içe aktarmayı dene: bozuk PIL/torch kurulumları find_spec ile yanıltıcı olur.
    Command::new(py)
        .args(["-c", "import easyocr"])
        .env_remove("PYTHONPATH")
        .env_remove("PYTHONHOME")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Sistemde EasyOCR bulunan bir Python yorumlayıcısı arar.
pub fn find_python() -> Option<String> {
    let mut cands: Vec<String> = Vec::new();
    if let Ok(p) = std::env::var("EA_OCR_PYTHON") {
        if !p.is_empty() {
            cands.push(p);
        }
    }
    let h = home();
    for rel in [
        ".local/share/ekran-alintisi/ocr-venv/bin/python",
        "ekran-alintisi/.venv/bin/python",
        ".venv/bin/python",
    ] {
        let p = h.join(rel);
        if p.exists() {
            cands.push(p.to_string_lossy().to_string());
        }
    }
    // ~/.venvs/*/bin/python
    if let Ok(rd) = std::fs::read_dir(h.join(".venvs")) {
        for e in rd.flatten() {
            let p = e.path().join("bin/python");
            if p.exists() {
                cands.push(p.to_string_lossy().to_string());
            }
        }
    }
    cands.push("/usr/bin/python3".into());
    cands.push("python3".into());
    cands.into_iter().find(|c| has_easyocr(c))
}

/// Görüntüdeki metni tanır (arka planda çağrılmalı — EasyOCR yüklemesi yavaştır).
pub fn recognize(img: &RgbaImage, lang: &str) -> Result<OcrResult, String> {
    let py = find_python().ok_or_else(|| {
        "EasyOCR bulunamadı (pip install easyocr ya da EA_OCR_PYTHON=/yol/python).".to_string()
    })?;
    let dir = crate::config::cache_dir().join("ocr");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let png = dir.join(format!("ocr-{}.png", std::process::id()));
    img.save(&png).map_err(|e| format!("görüntü yazılamadı: {e}"))?;
    let out = Command::new(&py)
        .args(["-c", HELPER])
        .arg(&png)
        .arg(lang)
        .env_remove("PYTHONPATH")
        .env_remove("PYTHONHOME")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("OCR başlatılamadı: {e}"))?;
    let _ = std::fs::remove_file(&png);
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let tail: String = err.lines().rev().take(3).collect::<Vec<_>>().join(" | ");
        return Err(format!("OCR hatası: {tail}"));
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let json_part = stdout.trim();
    let v: serde_json::Value = serde_json::from_str(json_part).map_err(|e| format!("OCR çıktısı okunamadı: {e}"))?;
    let mut words = Vec::new();
    for it in v.as_array().into_iter().flatten() {
        let a = it.as_array().cloned().unwrap_or_default();
        if a.len() < 6 {
            continue;
        }
        let n = |i: usize| a[i].as_f64().unwrap_or(0.0);
        words.push(Word {
            x0: n(0).round() as i32,
            y0: n(1).round() as i32,
            x1: n(2).round() as i32,
            y1: n(3).round() as i32,
            text: a[4].as_str().unwrap_or("").to_string(),
            conf: n(5) as f32,
        });
    }
    let lines = lines_from_boxes(&words);
    let text = full_text(&lines);
    let table = table_tsv(&words, &lines);
    let redactions = redaction_boxes(&lines);
    Ok(OcrResult { words, lines, text, table, redactions, lang: lang.to_string() })
}

/// Kelimeleri satırlara birleştirir (dikey örtüşmeye göre).
pub fn lines_from_boxes(words: &[Word]) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    for w in words {
        let cy = (w.y0 + w.y1) as f32 / 2.0;
        let mut best: Option<usize> = None;
        let mut best_d = f32::MAX;
        for (i, l) in lines.iter().enumerate() {
            let lh = (l.y1 - l.y0).max(1) as f32;
            let d = (cy - (l.y0 + l.y1) as f32 / 2.0).abs();
            if d < lh * 0.6 && d < best_d {
                best_d = d;
                best = Some(i);
            }
        }
        match best {
            Some(i) => {
                let l = &mut lines[i];
                l.x0 = l.x0.min(w.x0);
                l.x1 = l.x1.max(w.x1);
                l.y0 = l.y0.min(w.y0);
                l.y1 = l.y1.max(w.y1);
                l.text.push(' ');
                l.text.push_str(&w.text);
            }
            None => lines.push(Line { x0: w.x0, y0: w.y0, x1: w.x1, y1: w.y1, text: w.text.clone() }),
        }
    }
    lines.sort_by_key(|l| (l.y0 / 8, l.x0));
    lines
}

pub fn full_text(lines: &[Line]) -> String {
    lines.iter().map(|l| l.text.trim().to_string()).collect::<Vec<_>>().join("\n")
}

/// Tablo çıkarımı: aynı satırdaki kelimeleri sütunlara böler, TSV üretir.
pub fn table_tsv(words: &[Word], lines: &[Line]) -> String {
    if lines.is_empty() {
        return String::new();
    }
    // sütun sınırları: tüm kelime x merkezlerinin kümelenmesi (kaba ızgara)
    let mut centers: Vec<i32> = words.iter().map(|w| (w.x0 + w.x1) / 2).collect();
    centers.sort_unstable();
    let mut cols: Vec<i32> = Vec::new();
    for c in centers {
        if cols.last().map(|l| (c - l).abs() > 120).unwrap_or(true) {
            cols.push(c);
        }
    }
    let ncol = cols.len().max(1);
    let mut rows: Vec<Vec<String>> = Vec::new();
    for l in lines {
        let mut cells = vec![String::new(); ncol];
        let mut lw: Vec<&Word> = words.iter().filter(|w| w.y0 >= l.y0 && w.y1 <= l.y1).collect();
        lw.sort_by_key(|w| w.x0);
        for w in lw {
            let c = (w.x0 + w.x1) / 2;
            let idx = cols
                .iter()
                .enumerate()
                .min_by_key(|(_, cx)| (c - **cx).abs())
                .map(|(i, _)| i)
                .unwrap_or(0);
            if !cells[idx].is_empty() {
                cells[idx].push(' ');
            }
            cells[idx].push_str(&w.text);
        }
        if cells.iter().any(|c| !c.is_empty()) {
            rows.push(cells);
        }
    }
    rows.iter().map(|r| r.join("\t")).collect::<Vec<_>>().join("\n")
}

/// E-posta / telefon benzeri satırların kutuları (gizleme için).
pub fn redaction_boxes(lines: &[Line]) -> Vec<[i32; 4]> {
    let mut out = Vec::new();
    for l in lines {
        let t = l.text.to_lowercase();
        let has_at = t.contains('@') && t.contains('.');
        let digits: Vec<char> = l.text.chars().filter(|c| c.is_ascii_digit()).collect();
        let phone_like = digits.len() >= 7 && digits.len() <= 16;
        if has_at || phone_like {
            out.push([l.x0, l.y0, l.x1, l.y1]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(x0: i32, y0: i32, x1: i32, y1: i32, t: &str) -> Word {
        Word { x0, y0, x1, y1, text: t.into(), conf: 0.9 }
    }

    #[test]
    fn lines_group_and_text() {
        let ws = vec![
            w(10, 10, 40, 28, "Merhaba"),
            w(46, 12, 90, 29, "dünya"),
            w(12, 60, 100, 80, "İletişim: a@b.com"),
        ];
        let ls = lines_from_boxes(&ws);
        assert_eq!(ls.len(), 2);
        assert_eq!(ls[0].text, "Merhaba dünya");
        assert_eq!(full_text(&ls), "Merhaba dünya\nİletişim: a@b.com");
        assert_eq!(redaction_boxes(&ls).len(), 1);
    }

    #[test]
    fn table_has_tabs() {
        let ws = vec![w(0, 0, 30, 20, "Ad"), w(300, 0, 340, 20, "Fiyat"), w(0, 40, 30, 60, "Elma"), w(300, 40, 340, 60, "12")];
        let ls = lines_from_boxes(&ws);
        let t = table_tsv(&ws, &ls);
        assert!(t.contains('\t'));
        assert!(t.lines().count() >= 2);
    }
}
