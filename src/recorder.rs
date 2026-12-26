//! Ekran kaydı: GNOME Screencast (webm) → ffmpeg ile seçilen biçime dönüştürme + denetim çubuğu.
//!
//! Kayıt `ScreencastArea` ile bölgeye (ya da tam ekrana) başlatılır; durdurunca webm
//! ffmpeg ile istenen kapsayıcıya çevrilir (mp4 H.264, webm, mkv, mov, avi).
//! Duraklat/Devam et: Python sürümündeki gibi segmentlere bölünür (her duraklatmada
//! GNOME oturumu kapanır, devam edince yenisi açılır); durdurunca segmentler concat edilir.

use crate::audio;
use crate::config::Settings;
use crate::gnome;
use crate::theme::Palette;
use crate::ui::{self, BtnState, Icons};
use eframe::egui::{self, Align, Color32, FontId, Layout, Pos2, Rect, Sense, Stroke, Vec2};
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub struct Recorder {
    pub cast: Option<gnome::Cast>,
    pub audio: Option<audio::AudioRec>,
    pub webm: String,
    pub area: Option<(i32, i32, i32, i32)>,
    pub fps: i32,
    pub audio_source: String,
    pub dir: PathBuf,
    pub started: Instant,
    pub accum: Duration,
    pub paused: bool,
    seg_webms: Vec<String>,
    seg_wavs: Vec<Vec<PathBuf>>,
    pub palette: Palette,
    pub done: bool, // kayıt durduruldu, sonuç hazır
    pub saved: Option<PathBuf>,
    pub discarded: bool,
    pub error: Option<String>,
    pub status: String,
    /// Gerçekten kaydedilen alan (tam ekranda çubuk için alt şerit ayrıldığında kısalır).
    pub rec_area: (i32, i32, i32, i32),
    /// Denetim çubuğu penceresinin ekran dikdörtgeni (x, y, w, h).
    pub bar_rect: (i32, i32, i32, i32),
    /// Çubuk "Başlıyor… 3-2-1" geri sayımında mı (kayıt henüz başlamadı).
    pub in_countdown: bool,
    cd_started: Instant,
}

fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

#[derive(Clone, Copy)]
enum BarBtn {
    Pause,
    Stop,
    Cancel,
}

/// Denetim çubuğunun gereken boyutu (px) — Python `recbar_ui` hapıyla aynı düzen.
pub fn bar_size(ctx: &egui::Context) -> (f32, f32) {
    let w_of = |s: &str, f: FontId| ctx.fonts_mut(|fm| fm.layout_no_wrap(s.to_string(), f, Color32::WHITE).size().x);
    let title = w_of("Kaydediliyor", ui::bold(14.0)).max(w_of("Duraklatıldı", ui::bold(14.0))).max(w_of("Başlıyor…", ui::bold(14.0)));
    let time = 54.0_f32.max(w_of("00:00", FontId::new(17.0, egui::FontFamily::Monospace)));
    let dims = w_of("0000×0000", ui::font(12.0));
    let bw = |lbl: &str| 12.0 + 14.0 + 5.0 + w_of(lbl, ui::bold(13.0)) + 12.0;
    let b1 = bw("Duraklat").max(bw("Devam et"));
    let b2 = bw("Durdur");
    let b3 = bw("Sonlandır");
    let w = 14.0 + 12.0 + 8.0 + title + 8.0 + time + 8.0 + dims + 8.0 + b1 + 8.0 + b2 + 8.0 + b3 + 12.0;
    (w.ceil(), 46.0)
}

/// GNOME çalışma alanı (`_NET_WORKAREA`) — mutter pencereleri bu alanın içinde tutar:
/// üst çubuk (32 px) düşülür; alttan da bir miktar boşluk kalır. Çubuk bu sınırların
/// dışına istenirse WM onu geri iter (gözlem: 1026 → 989).
pub fn workarea() -> Option<(i32, i32, i32, i32)> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};
    let (conn, screen_num) = x11rb::connect(None).ok()?;
    let root = conn.setup().roots[screen_num].root;
    let atom = conn.intern_atom(false, b"_NET_WORKAREA").ok()?.reply().ok()?.atom;
    let reply = conn.get_property(false, root, atom, AtomEnum::CARDINAL, 0, 4).ok()?.reply().ok()?;
    let vals: Vec<u32> = reply.value32()?.collect();
    if vals.len() >= 4 {
        Some((vals[0] as i32, vals[1] as i32, vals[2] as i32, vals[3] as i32))
    } else {
        None
    }
}

/// Python `recbar_ui.place_rects` portu: çubuğu kaydedilen alanın DIŞINA yerleştirir
/// (alt → üst → sağ → sol). Sığmazsa (tam ekran) alttan ince bir bant ayrılır; kayıt alanı
/// o kadar kısalır, çubuk bu boşlukta durur — böylece çubuk videoya girmez.
/// Döner: (çubuk dikdörtgeni, kayıt alanı).
pub fn place_rects(region: (i32, i32, i32, i32), screen: (i32, i32, i32, i32), bw: i32, bh: i32) -> ((i32, i32, i32, i32), (i32, i32, i32, i32)) {
    const GAP: i32 = 10;
    const EDGE: i32 = 6;
    const BAND: i32 = 16;
    let (x, y, w, h) = region;
    let (sx, sy, sw, sh) = screen;
    let (lo_x, lo_y) = (sx + EDGE, sy + EDGE);
    let (hi_x, hi_y) = (sx + sw - EDGE, sy + sh - EDGE);
    let clamp_x = |cx: i32| cx.max(lo_x).min(hi_x - bw);
    let cx0 = clamp_x(x + (w - bw) / 2);
    let cy0 = (y + (h - bh) / 2).clamp(lo_y, hi_y - bh);
    let cands = [(cx0, y + h + GAP), (cx0, y - bh - GAP), (x + w + GAP, cy0), (x - bw - GAP, cy0)];
    for (bx, by) in cands {
        if bx >= lo_x && by >= lo_y && bx + bw <= hi_x && by + bh <= hi_y {
            return ((bx, by, bw, bh), (x, y, w, h));
        }
    }
    let band = bh + BAND;
    if h - band >= 120 {
        let rec = (x, y, w, h - band);
        // bant, yerleşim sınırlarının (workarea) altına taşmasın: mutter taşan yeri geri iter
        let by = (y + h - band + (band - bh) / 2).min(hi_y - bh);
        if by >= rec.1 + rec.3 {
            return ((cx0, by, bw, bh), rec);
        }
        // bant sığmadıysa kayıt alanını çubuğun hemen üstünde bitir (çubuk kayda girmez)
        let rh = (by - y).max(120);
        return ((cx0, by, bw, bh), (x, y, w, rh));
    }
    ((cx0, y + h - bh - 6, bw, bh), (x, y, w, h))
}

impl Recorder {
    /// Kaydı başlatır (webm'e yazar).
    pub fn start(area: Option<(i32, i32, i32, i32)>, fps: i32, palette: Palette, audio_source: &str) -> Result<Self, String> {
        let dir = crate::config::cache_dir().join("kayit").join(format!(
            "{}",
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        Ok(Self {
            webm: String::new(),
            cast: None,
            audio: None,
            area,
            fps,
            audio_source: audio_source.to_string(),
            dir,
            started: Instant::now(),
            accum: Duration::ZERO,
            paused: false,
            seg_webms: vec![],
            seg_wavs: vec![],
            palette,
            done: false,
            saved: None,
            discarded: false,
            error: None,
            status: "Kaydediliyor".into(),
            rec_area: area.unwrap_or((0, 0, 0, 0)),
            bar_rect: (0, 0, 0, 0),
            in_countdown: true, // Python: bar "Başlıyor… 3-2-1" → kayıt
            cd_started: Instant::now(),
        })
    }

    /// Geri sayım bitti: GNOME screencast + ses kaydını başlatır.
    fn begin_cast(&mut self) -> Result<(), String> {
        let template = self.dir.join("rec0").to_string_lossy().to_string();
        let cast = gnome::cast_start(&template, self.fps, self.area, gnome::REC_PIPE, true)?;
        let audio = audio::start(&self.audio_source, &self.dir.clone(), "0");
        self.webm = cast.webm.clone();
        self.cast = Some(cast);
        self.audio = audio;
        self.started = Instant::now();
        self.in_countdown = false;
        Ok(())
    }

    pub fn elapsed_secs(&self) -> i64 {
        let d = if self.paused { self.accum } else { self.accum + self.started.elapsed() };
        d.as_secs() as i64
    }

    pub fn elapsed(&self) -> f64 {
        let d = if self.paused { self.accum } else { self.accum + self.started.elapsed() };
        d.as_secs_f64()
    }

    pub fn state_label(&self) -> &'static str {
        if self.paused {
            "Duraklatıldı"
        } else {
            "Kaydediliyor"
        }
    }

    /// Süren segmenti kapatır (webm + ses dosyaları tamamlanır).
    fn close_segment(&mut self, wait: bool) {
        if let Some(c) = self.cast.take() {
            gnome::cast_stop(&c);
        }
        if wait {
            let deadline = Instant::now() + Duration::from_secs(3);
            while Instant::now() < deadline {
                if let Ok(md) = std::fs::metadata(&self.webm) {
                    if md.len() > 2000 {
                        break;
                    }
                }
                std::thread::sleep(Duration::from_millis(60));
            }
            std::thread::sleep(Duration::from_millis(250));
        } else {
            std::thread::sleep(Duration::from_millis(250));
        }
        let wavs = match self.audio.take() {
            Some(rec) => audio::stop(rec),
            None => vec![],
        };
        self.seg_webms.push(self.webm.clone());
        self.seg_wavs.push(wavs);
    }

    pub fn pause(&mut self) {
        if self.paused {
            return;
        }
        self.close_segment(true);
        self.accum += self.started.elapsed();
        self.paused = true;
    }

    pub fn resume(&mut self) {
        if !self.paused {
            return;
        }
        let n = self.seg_webms.len();
        let template = self.dir.join(format!("rec{n}")).to_string_lossy().to_string();
        match gnome::cast_start(&template, self.fps, self.area, gnome::REC_PIPE, true) {
            Ok(c) => {
                self.webm = c.webm.clone();
                self.cast = Some(c);
                self.audio = audio::start(&self.audio_source, &self.dir.clone(), &n.to_string());
                self.started = Instant::now();
                self.paused = false;
            }
            Err(e) => {
                self.error = Some(e);
            }
        }
    }

    pub fn toggle_pause(&mut self) {
        if self.paused {
            self.resume();
        } else {
            self.pause();
        }
    }

    fn concat_list(&self, files: &[String], list_name: &str) -> Option<PathBuf> {
        let list = self.dir.join(list_name);
        let mut body = String::new();
        for f in files {
            body.push_str(&format!("file '{}'\n", f.replace('\'', "'\\''")));
        }
        std::fs::write(&list, body).ok()?;
        Some(list)
    }

    fn ffconcat(&self, files: &[String], out: &PathBuf, list_name: &str) -> Result<(), String> {
        if files.len() == 1 {
            if files[0] != out.to_string_lossy() {
                std::fs::copy(&files[0], out).map_err(|e| e.to_string())?;
            }
            return Ok(());
        }
        let list = self.concat_list(files, list_name).ok_or_else(|| "concat listesi yazılamadı".to_string())?;
        let args: Vec<String> = vec![
            "-y".into(),
            "-loglevel".into(),
            "error".into(),
            "-f".into(),
            "concat".into(),
            "-safe".into(),
            "0".into(),
            "-i".into(),
            list.to_string_lossy().to_string(),
            "-c".into(),
            "copy".into(),
            out.to_string_lossy().to_string(),
        ];
        match gnome::run_timeout("ffmpeg", &args, Duration::from_secs(300)) {
            Ok((0, _, _)) => Ok(()),
            Ok((_, _, err)) => Err(format!("ffmpeg concat: {}", err.trim())),
            Err(e) => Err(e),
        }
    }

    /// Kaydı durdurur ve ffmpeg ile son biçime çevirir.
    pub fn stop_and_save(&mut self, settings: &Settings) {
        if self.in_countdown {
            // henüz kayıt başlamadı → kaydedilecek bir şey yok
            self.discard();
            return;
        }
        if !self.paused {
            self.close_segment(true);
        }
        let video_in: String = if self.seg_webms.len() > 1 {
            let out = self.dir.join("joined.webm");
            let files = self.seg_webms.clone();
            match self.ffconcat(&files, &out, "vlist.txt") {
                Ok(()) => out.to_string_lossy().to_string(),
                Err(e) => {
                    self.error = Some(e);
                    self.done = true;
                    return;
                }
            }
        } else if let Some(w) = self.seg_webms.first() {
            w.clone()
        } else {
            self.webm.clone()
        };

        // ses: her segmentte aynı sayıda kaynak varsa birleştir
        let counts: Vec<usize> = self.seg_wavs.iter().map(|w| w.len()).collect();
        let n_src = counts.first().copied().unwrap_or(0);
        let mut wav_ins: Vec<PathBuf> = vec![];
        if n_src > 0 && counts.iter().all(|c| *c == n_src) {
            for src_i in 0..n_src {
                let files: Vec<String> = self
                    .seg_wavs
                    .iter()
                    .map(|w| w[src_i].to_string_lossy().to_string())
                    .collect();
                let out = self.dir.join(format!("joined_a{src_i}.wav"));
                if files.len() > 1 {
                    match self.ffconcat(&files, &out, &format!("alist{src_i}.txt")) {
                        Ok(()) => wav_ins.push(out),
                        Err(e) => {
                            self.error = Some(e);
                            self.done = true;
                            return;
                        }
                    }
                } else {
                    wav_ins.push(PathBuf::from(&files[0]));
                }
            }
        }

        let fmt = match settings.get_str("video_format").as_str() {
            "webm" | "mkv" | "mov" | "avi" | "mp4" => settings.get_str("video_format"),
            _ => "mp4".into(),
        };
        let dir_out = settings.videos_dir();
        let now = crate::config::formatted_now::local_now();
        let prefix = settings.get_str("name_prefix");
        let name = crate::config::timestamp_name(&prefix, &format!(".{fmt}"), &now);
        let out = crate::config::unique_path(&dir_out, &name);
        let codec_args: Vec<&str> = match fmt.as_str() {
            "mp4" => vec!["-c:v", "libx264", "-preset", "veryfast", "-crf", "23", "-pix_fmt", "yuv420p", "-movflags", "+faststart"],
            "mov" => vec!["-c:v", "libx264", "-preset", "veryfast", "-crf", "23", "-pix_fmt", "yuv420p"],
            "mkv" => vec!["-c:v", "libx264", "-preset", "veryfast", "-crf", "23"],
            "avi" => vec!["-c:v", "mpeg4", "-q:v", "5"],
            _ => vec!["-c:v", "copy"],
        };
        let mut args: Vec<String> = vec!["-y".into(), "-loglevel".into(), "error".into(), "-i".into(), video_in.clone()];
        for w in &wav_ins {
            args.push("-i".into());
            args.push(w.to_string_lossy().to_string());
        }
        args.extend(codec_args.iter().map(|s| s.to_string()));
        if !wav_ins.is_empty() {
            let acodec = if fmt == "webm" { "libopus" } else { "aac" };
            if wav_ins.len() > 1 {
                let labels: String = (1..=wav_ins.len()).map(|i| format!("[{i}:a]")).collect();
                args.extend([
                    "-filter_complex".into(),
                    format!("{labels}amix=inputs={}:normalize=0[a]", wav_ins.len()),
                    "-map".into(),
                    "0:v".into(),
                    "-map".into(),
                    "[a]".into(),
                ]);
            } else {
                args.extend(["-map".into(), "0:v".into(), "-map".into(), "1:a".into()]);
            }
            args.extend(["-c:a".into(), acodec.into(), "-b:a".into(), "160k".into(), "-shortest".into()]);
        }
        args.push(out.to_string_lossy().to_string());
        match gnome::run_timeout("ffmpeg", &args, Duration::from_secs(600)) {
            Ok((0, _, _)) => {
                let _ = std::fs::remove_dir_all(&self.dir);
                self.saved = Some(out);
                self.done = true;
                self.status = "Kayıt kaydedildi".into();
            }
            Ok((_, _, err)) => {
                self.error = Some(format!("ffmpeg: {}", err.trim()));
                self.done = true;
            }
            Err(e) => {
                self.error = Some(e);
                self.done = true;
            }
        }
    }

    pub fn discard(&mut self) {
        if let Some(c) = self.cast.take() {
            gnome::cast_stop(&c);
        }
        if let Some(rec) = self.audio.take() {
            audio::stop(rec);
        }
        std::thread::sleep(Duration::from_millis(300));
        let _ = std::fs::remove_dir_all(&self.dir);
        self.discarded = true;
        self.done = true;
    }

    /// Denetim çubuğu — Python `recbar_ui.py` ile aynı düzen ve sıra:
    /// ● · kalın başlık · sabit aralıklı (mono) süre (dk:sn) · kaydedilen boyut … Duraklat
    /// (amber) · Durdur (kırmızı) · Sonlandır (çerçeveli). Çubuk kaydedilen alanın dışındadır.
    pub fn draw(&mut self, ui: &mut egui::Ui, ic: &mut Icons) {
        let rect = ui.max_rect();
        let painter = ui.painter().clone();
        // hap zeminine basıp sürükleyince pencere taşınır (Python: mousePressEvent + move)
        let bg = ui.interact(rect, egui::Id::unique("ea-recbar-drag"), Sense::click_and_drag());
        if bg.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        painter.rect_filled(rect, 16.0, rgba(26, 26, 30, 245));
        painter.rect_stroke(rect, 16.0, Stroke::new(1.0, rgba(255, 255, 255, 40)), egui::StrokeKind::Inside);
        let cy = rect.center().y;
        let mut x = rect.left() + 14.0;
        // geri sayım (Python: "Başlıyor…" + kalan 3/2/1) → 3 sn sonra kayıt başlar
        let counting = self.in_countdown;
        if counting && self.cd_started.elapsed() >= Duration::from_secs(3) {
            if let Err(e) = self.begin_cast() {
                self.error = Some(e.clone());
                self.done = true;
                self.status = "hata".into();
                crate::log::log_event(&format!("app.video hata: {e}"));
            } else {
                crate::log::log_event("app.video geri sayım bitti → kayıt başladı");
            }
        }
        let counting = self.in_countdown;
        // durum noktası (amber: sayaç/duraklatıldı, kırmızı: kayıt)
        let amber = Color32::from_rgb(0xff, 0xb9, 0x00);
        let dot_col = if counting || self.paused { amber } else { Color32::from_rgb(0xe8, 0x11, 0x23) };
        painter.circle_filled(Pos2::new(x + 5.0, cy), 5.0, dot_col);
        x += 12.0 + 8.0;
        // başlık — kalın 14, #f3f3f3
        let title_col = Color32::from_rgb(0xf3, 0xf3, 0xf3);
        let title = if counting { "Başlıyor…" } else { self.state_label() };
        let tg = ui.ctx().fonts_mut(|f| f.layout_no_wrap(title.to_string(), ui::bold(14.0), title_col));
        let tw = tg.size().x;
        painter.galley(Pos2::new(x, cy - tg.size().y / 2.0), tg, title_col);
        x += tw + 8.0;
        // süre — sabit aralıklı (mono) kalın 17, en az 54 px kutuda ortalanır: "0:12"
        // (geri sayımda tek hane: 3 · 2 · 1)
        let secs = self.elapsed_secs();
        let tstr = if counting {
            let left = (3.0 - self.cd_started.elapsed().as_secs_f32()).clamp(0.0, 3.0);
            format!("{}", (left.ceil() as i32).clamp(1, 3))
        } else {
            format!("{}:{:02}", secs / 60, secs % 60)
        };
        let tgal = ui.ctx().fonts_mut(|f| f.layout_no_wrap(tstr, FontId::new(17.0, egui::FontFamily::Monospace), Color32::WHITE));
        let tbox = 54.0_f32.max(tgal.size().x);
        painter.galley(Pos2::new(x + (tbox - tgal.size().x) / 2.0, cy - tgal.size().y / 2.0), tgal, Color32::WHITE);
        x += tbox + 8.0;
        // kaydedilen boyut — 12 px, #9d9d9d
        let dims_col = Color32::from_rgb(0x9d, 0x9d, 0x9d);
        let dgal = ui.ctx().fonts_mut(|f| f.layout_no_wrap(format!("{}×{}", self.rec_area.2, self.rec_area.3), ui::font(12.0), dims_col));
        painter.galley(Pos2::new(x, cy - dgal.size().y / 2.0), dgal, dims_col);
        // düğmeler sağdan: Sonlandır/Vazgeç · Durdur · Duraklat (görsel sıra: Duraklat, Durdur, Sonlandır)
        // Python: sayım sırasında Duraklat gizli, Durdur pasif, iptal düğmesi "Vazgeç" yazar.
        let cancel_lbl = if counting { "Vazgeç" } else { "Sonlandır" };
        let (r1, c1) = Self::bar_button(ui, &painter, ic, rect.right() - 12.0, cy, "close", cancel_lbl, BarBtn::Cancel, true);
        let (r2, c2) = Self::bar_button(ui, &painter, ic, r1, cy, "stop", "Durdur", BarBtn::Stop, !counting);
        let mut c3 = false;
        if !counting {
            let (pic, lbl) = if self.paused { ("play", "Devam et") } else { ("pause", "Duraklat") };
            let (_, c) = Self::bar_button(ui, &painter, ic, r2, cy, pic, lbl, BarBtn::Pause, true);
            c3 = c;
        }
        if c1 {
            self.status = "sonlandir".into();
        }
        if c2 {
            self.status = "durdur".into();
        }
        if c3 {
            self.status = "duraklat".into();
        }
        ui.ctx().request_repaint_after(Duration::from_millis(if counting { 50 } else { 200 }));
    }

    /// Sağ kenarı `right` olan hap düğmesi (köşe 12, ikon 14, yazı 13 kalın).
    /// (yeni sağ kenar, tıklandı mı) döndürür.
    fn bar_button(ui: &mut egui::Ui, painter: &egui::Painter, ic: &mut Icons, right: f32, cy: f32, icon: &str, label: &str, style: BarBtn, enabled: bool) -> (f32, bool) {
        let ctx = ui.ctx().clone();
        let tw = ctx.fonts_mut(|f| f.layout_no_wrap(label.to_string(), ui::bold(13.0), Color32::WHITE).size().x);
        let w = 12.0 + 14.0 + 5.0 + tw + 12.0;
        let h = 30.0;
        let r = Rect::from_min_size(Pos2::new(right - w, cy - h / 2.0), Vec2::new(w, h));
        let resp = ui.interact(r, egui::Id::unique(("ea-recbtn", label)), if enabled { Sense::click() } else { Sense::hover() });
        let hov = enabled && (resp.hovered() || resp.is_pointer_button_down_on());
        let (bg, bg_h, bd, bd_h, tc, tc_h) = match style {
            BarBtn::Pause => (
                rgba(255, 185, 0, 52),
                rgba(255, 185, 0, 92),
                rgba(255, 185, 0, 150),
                rgba(255, 185, 0, 150),
                Color32::from_rgb(0xff, 0xd1, 0x5c),
                Color32::from_rgb(0xff, 0xd1, 0x5c),
            ),
            BarBtn::Stop => (
                Color32::from_rgb(0xe8, 0x11, 0x23),
                Color32::from_rgb(0xff, 0x35, 0x42),
                Color32::from_rgb(0xe8, 0x11, 0x23),
                Color32::from_rgb(0xff, 0x35, 0x42),
                Color32::WHITE,
                Color32::WHITE,
            ),
            BarBtn::Cancel => (
                Color32::TRANSPARENT,
                rgba(232, 17, 35, 60),
                rgba(255, 255, 255, 34),
                Color32::from_rgb(0xe8, 0x11, 0x23),
                Color32::from_rgb(0xd9, 0xd9, 0xd9),
                Color32::WHITE,
            ),
        };
        let (bg, bd, tc) = if !enabled {
            (rgba(255, 255, 255, 10), rgba(255, 255, 255, 20), Color32::from_rgb(0x7a, 0x7a, 0x7a))
        } else if hov {
            (bg_h, bd_h, tc_h)
        } else {
            (bg, bd, tc)
        };
        painter.rect(r, egui::CornerRadius::same(12), bg, Stroke::new(1.0, bd), egui::StrokeKind::Inside);
        let ix = r.left() + 12.0;
        let it = ic.icon(&ctx, icon, tc, 14.0);
        painter.image(it.id(), Rect::from_center_size(Pos2::new(ix + 7.0, cy), Vec2::splat(14.0)), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        let g = ctx.fonts_mut(|f| f.layout_no_wrap(label.to_string(), ui::bold(13.0), tc));
        painter.galley(Pos2::new(ix + 14.0 + 5.0, cy - g.size().y / 2.0), g, tc);
        (r.left() - 8.0, enabled && resp.clicked())
    }
}

/// Kayıt sonuç penceresi: dosya yolu, Oynat / Klasörde göster / GIF oluştur / Kapat.
pub struct VideoResult {
    pub path: PathBuf,
    pub palette: Palette,
    pub status: String,
    pub close: bool,
}

impl VideoResult {
    pub fn new(path: PathBuf, palette: Palette) -> Self {
        Self { path, palette, status: String::new(), close: false }
    }

    pub fn draw(&mut self, ui: &mut egui::Ui, ic: &mut Icons) -> bool {
        let p = self.palette;
        let ctx = ui.ctx().clone();
        egui::Frame::new()
            .fill(p.bg())
            .stroke(Stroke::new(1.0, p.border()))
            .inner_margin(egui::Margin::same(0))
            .show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                // başlık çubuğu
                let avail = ui.available_rect_before_wrap();
                let drag = ui.interact(Rect::from_min_size(avail.min, Vec2::new(avail.width(), 38.0)), egui::Id::unique("ea-vr-title"), Sense::drag());
                if drag.drag_started() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                ui.allocate_ui_with_layout(Vec2::new(avail.width(), 38.0), Layout::left_to_right(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 0.0);
                    ui.add_space(10.0);
                    ui.label(egui::RichText::new("Ekran kaydı hazır").font(ui::bold(14.0)).color(p.text()));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui::tool_button(ui, ic, &p, "close", 16.0, "Kapat", BtnState::on()).clicked() {
                            self.close = true;
                        }
                    });
                });
                egui::Frame::new().inner_margin(egui::Margin { left: 16, right: 16, top: 4, bottom: 14 }).show(ui, |ui| {
                    ui::dim_label(ui, &p, &self.path.to_string_lossy());
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 0.0);
                        if ui::button(ui, ic, &p, Some("play"), "Oynat", ui::Kind::Accent, BtnState::on()).clicked() {
                            let _ = std::process::Command::new("xdg-open").arg(&self.path).spawn();
                        }
                        if ui::button(ui, ic, &p, Some("folder"), "Klasörde göster", ui::Kind::Normal, BtnState::on()).clicked() {
                            let dir = self.path.parent().map(|d| d.to_path_buf()).unwrap_or_default();
                            let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
                        }
                        if ui::button(ui, ic, &p, Some("gif"), "GIF oluştur", ui::Kind::Normal, BtnState::on()).clicked() {
                            self.status = gif_export(&self.path).unwrap_or_else(|e| format!("GIF hatası: {e}"));
                        }
                    });
                    if !self.status.is_empty() {
                        ui.add_space(8.0);
                        ui::dim_label(ui, &p, &self.status);
                    }
                });
            });
        self.close
    }
}

/// ffmpeg ile GIF üretir (palet tabanlı).
pub fn gif_export(video: &std::path::Path) -> Result<String, String> {
    let out = video.with_extension("gif");
    let filter = "fps=15,scale=trunc(iw/2)*2:trunc(ih/2)*2:flags=lanczos,split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse";
    let args: Vec<String> = vec![
        "-y".into(),
        "-loglevel".into(),
        "error".into(),
        "-i".into(),
        video.to_string_lossy().to_string(),
        "-vf".into(),
        filter.into(),
        out.to_string_lossy().to_string(),
    ];
    match gnome::run_timeout("ffmpeg", &args, Duration::from_secs(300)) {
        Ok((0, _, _)) => Ok(format!("GIF: {}", out.to_string_lossy())),
        Ok((_, _, err)) => Err(err.trim().to_string()),
        Err(e) => Err(e),
    }
}


#[cfg(test)]
mod place_tests {
    use super::place_rects;

    #[test]
    fn fullscreen_cuts_bottom_band() {
        // Tam ekran: alttan 62 px şerit ayrılır, çubuk o şeritte durur → kayda girmez
        let (bar, rec) = place_rects((0, 0, 1920, 1080), (0, 0, 1920, 1080), 560, 46);
        assert_eq!(rec, (0, 0, 1920, 1080 - 62));
        assert_eq!(bar.3, 46);
        assert!(bar.1 >= rec.1 + rec.3, "çubuk kayıt alanının üstüne binmemeli");
        assert!(bar.1 + bar.3 <= 1080);
    }

    #[test]
    fn fullscreen_respects_workarea() {
        // GNOME workarea: (0,32,1920,1003) → alt sınır 1035. Çubuk bu sınırın içinde kalmalı
        // ve kayıt alanı çubuğun üstünde bitmeli (mutter 1026'yı 989'a geri itiyordu).
        let (bar, rec) = place_rects((0, 0, 1920, 1080), (0, 32, 1920, 1003), 568, 46);
        assert!(bar.1 + bar.3 <= 32 + 1003, "çubuk workarea içinde olmalı: {bar:?}");
        assert!(bar.1 >= rec.1 + rec.3, "çubuk kayıt alanına girmemeli: {bar:?} {rec:?}");
        assert_eq!(rec, (0, 0, 1920, bar.1));
    }

    #[test]
    fn small_region_places_bar_below() {
        let (bar, rec) = place_rects((300, 200, 500, 300), (0, 0, 1920, 1080), 560, 46);
        assert_eq!(rec, (300, 200, 500, 300));
        assert_eq!(bar.1, 510); // 200 + 300 + 10
        assert!(bar.1 >= rec.1 + rec.3);
    }
}
