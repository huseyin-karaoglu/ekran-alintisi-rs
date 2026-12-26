//! Saydam renk seçici katmanı: imlecin yanında anlık kod göstergesi.
//!
//! Açılışta tek bir sessiz kare alınır (arka planda). Katman "hazır" olana dek hiçbir
//! şey çizmez (alınan kareye kendi nişangâhı yazılmasın); sonra nişangâh + kod hapı
//! görünür, imleç gizlenir. Devam eden yakalama yoktur → gnome-shell CPU'su taban düzeyinde.

use crate::config::Settings;
use crate::gnome;
use crate::theme::Palette;
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Stroke, Vec2};
use image::RgbaImage;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};

pub struct LivePicker {
    pub fmt: String,
    img: Option<Arc<RgbaImage>>,
    rx: Option<Receiver<Result<RgbaImage, String>>>,
    pub armed: bool,
    pub err: Option<String>,
    pub picked: Option<String>,
    pub cancelled: bool,
    pub palette: Palette,
    armed_at: Option<std::time::Instant>,
    last_paint: std::time::Instant,
    bg_tex: Option<egui::TextureHandle>,
    logged: bool,
}

pub fn fmt_text(fmt: &str, r: u8, g: u8, b: u8) -> String {
    match fmt {
        "RGB" => format!("{r}, {g}, {b}"),
        "HSL" => {
            let (rf, gf, bf) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
            let max = rf.max(gf).max(bf);
            let min = rf.min(gf).min(bf);
            let l = (max + min) / 2.0;
            let (h, s) = if (max - min).abs() < 1e-6 {
                (0.0, 0.0)
            } else {
                let d = max - min;
                let s = d / (1.0 - (2.0 * l - 1.0).abs());
                let h = if max == rf {
                    ((gf - bf) / d) % 6.0
                } else if max == gf {
                    (bf - rf) / d + 2.0
                } else {
                    (rf - gf) / d + 4.0
                };
                (h * 60.0, s)
            };
            let h = if h < 0.0 { h + 360.0 } else { h };
            format!("{:.0}°, {:.0}%, {:.0}%", h, s * 100.0, l * 100.0)
        }
        _ => format!("#{r:02X}{g:02X}{b:02X}"),
    }
}

pub fn next_fmt(fmt: &str) -> &'static str {
    match fmt {
        "HEX" => "RGB",
        "RGB" => "HSL",
        _ => "HEX",
    }
}

impl LivePicker {
    pub fn new(settings: &Settings, palette: Palette) -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(gnome::grab_screen());
        });
        let fmt = match settings.get_str("color_fmt").as_str() {
            "RGB" | "HSL" | "HEX" => settings.get_str("color_fmt"),
            _ => "HEX".into(),
        };
        Self {
            fmt,
            img: None,
            rx: Some(rx),
            armed: false,
            err: None,
            picked: None,
            cancelled: false,
            palette,
            armed_at: None,
            last_paint: std::time::Instant::now(),
            bg_tex: None,
            logged: false,
        }
    }

    /// Ekran görüntüsü hazır alınmışken seçiciyi kurar (donmuş kare; Python "loupe" yolu).
    pub fn new_with(settings: &Settings, palette: Palette, img: Result<image::RgbaImage, String>) -> Self {
        let mut s = Self::new(settings, palette);
        s.rx = None;
        match img {
            Ok(im) => {
                s.img = Some(Arc::new(im));
                s.armed = true;
                s.armed_at = Some(std::time::Instant::now());
            }
            Err(e) => s.err = Some(e),
        }
        s
    }

    pub fn color_at(&self, x: i32, y: i32) -> Option<(u8, u8, u8)> {
        let img = self.img.as_ref()?;
        if x < 0 || y < 0 || x as u32 >= img.width() || y as u32 >= img.height() {
            return None;
        }
        let p = img.get_pixel(x as u32, y as u32).0;
        Some((p[0], p[1], p[2]))
    }

    pub fn draw(&mut self, ui: &mut egui::Ui, _ic: &mut crate::ui::Icons) -> Option<Result<String, ()>> {
        // kare hazır mı?
        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(Ok(img)) => {
                    self.img = Some(Arc::new(img));
                    self.rx = None;
                    self.armed = true;
                    self.armed_at = Some(std::time::Instant::now());
                }
                Ok(Err(e)) => {
                    self.err = Some(e);
                    self.rx = None;
                    return Some(Err(()));
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.rx = None;
                    return Some(Err(()));
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let ctx = ui.ctx().clone();
        let ppp = ctx.pixels_per_point();
        // pencere boyutu: görüntünün kapladığı alan (yoksa ekran)
        let size = match &self.img {
            Some(img) => Vec2::new(img.width() as f32 / ppp, img.height() as f32 / ppp),
            None => ctx.content_rect().size(),
        };

        if !self.armed {
            if let Some(t) = self.armed_at {
                if t.elapsed() > std::time::Duration::from_secs(3) {
                    return Some(Err(()));
                }
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(30));
            return None;
        }
        if let Some(t) = self.armed_at {
            if t.elapsed() > std::time::Duration::from_secs(180) {
                return Some(Err(()));
            }
        }

        // imleç gizli
        ctx.set_cursor_icon(egui::CursorIcon::None);
        let ptr = ctx.input(|i| i.pointer.hover_pos()).unwrap_or(Pos2::new(size.x / 2.0, size.y / 2.0));
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let click = ctx.input(|i| i.pointer.primary_clicked());
        let key_c = ctx.input(|i| i.key_pressed(egui::Key::C));
        let arrows = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowLeft),
                i.key_pressed(egui::Key::ArrowRight),
                i.key_pressed(egui::Key::ArrowUp),
                i.key_pressed(egui::Key::ArrowDown),
            )
        });
        let _ = arrows;
        if esc {
            return Some(Err(()));
        }
        if key_c {
            self.fmt = next_fmt(&self.fmt).to_string();
            ui.memory_mut(|m| {
                // ayarı çağıran taraf kaydeder; burada sinyal için picked boş kalır
                m.data.insert_temp(egui::Id::unique("ea_fmt_changed"), self.fmt.clone());
            });
        }
        let (ix, iy) = ((ptr.x * ppp) as i32, (ptr.y * ppp) as i32);
        let col = self.color_at(ix, iy);
        if click {
            if let Some((r, g, b)) = col {
                self.picked = Some(fmt_text(&self.fmt, r, g, b));
                return Some(Ok(fmt_text(&self.fmt, r, g, b)));
            }
        }

        if !self.logged {
            self.logged = true;
            crate::log::log_event(&format!("pick.paint size={:.0}x{:.0} img={} maxrect={:.0}x{:.0} clip={:.0}x{:.0} content={:.0}x{:.0} outer={:?}", size.x, size.y, self.img.is_some(), ui.max_rect().width(), ui.max_rect().height(), ui.clip_rect().width(), ui.clip_rect().height(), ctx.content_rect().width(), ctx.content_rect().height(), ctx.input(|i| i.viewport().outer_rect)));
        }
        // ---------- çizim: donmuş kare + nişangâh + kod hapı ----------
        let full = Rect::from_min_size(Pos2::ZERO, size);
        if self.bg_tex.is_none() {
            if let Some(img) = &self.img {
                let mut px = Vec::with_capacity((img.width() * img.height()) as usize);
                for q in img.pixels() {
                    px.push(Color32::from_rgba_unmultiplied(q.0[0], q.0[1], q.0[2], q.0[3]));
                }
                let ci = egui::ColorImage::new([img.width() as usize, img.height() as usize], px);
                self.bg_tex = Some(ctx.load_texture("pick-bg", ci, egui::TextureOptions::LINEAR));
            }
        }
        let painter = ui.painter();
        if let Some(t) = &self.bg_tex {
            painter.image(t.id(), full, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        } else {
            painter.rect_filled(full, 0.0, Color32::from_rgb(0x18, 0x18, 0x18));
        }
        // büyüteç (imlecin 11 px çevresi, 12× yakınlaştırma)
        {
            use eframe::egui::Color32 as C;
            let n: i32 = 22;
            let mut lpx: Vec<C> = Vec::with_capacity((n * n) as usize);
            for dy in -n / 2..n / 2 {
                for dx in -n / 2..n / 2 {
                    let c = self.color_at(ix + dx, iy + dy).map(|(r, g, b)| C::from_rgb(r, g, b)).unwrap_or(C::from_gray(40));
                    lpx.push(c);
                }
            }
            let li = egui::ColorImage::new([n as usize, n as usize], lpx);
            let lt = ctx.load_texture("pick-loupe", li, egui::TextureOptions::NEAREST);
            let side = 96.0;
            let mut lrect = Rect::from_min_size(ptr + Vec2::new(28.0, 28.0), Vec2::splat(side));
            if lrect.right() > size.x - 4.0 {
                lrect = lrect.translate(Vec2::new(-side - 56.0, 0.0));
            }
            if lrect.bottom() > size.y - 4.0 {
                lrect = lrect.translate(Vec2::new(0.0, -side - 56.0));
            }
            painter.rect_filled(lrect.expand(3.0), 8.0, C::from_rgba_unmultiplied(0x1e, 0x1e, 0x1e, 240));
            painter.image(lt.id(), lrect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), C::WHITE);
            let acc0 = self.palette.accent();
            painter.rect_stroke(Rect::from_center_size(lrect.center(), Vec2::splat(10.0)), 0.0, Stroke::new(1.0, acc0), egui::StrokeKind::Inside);
        }
        let accent = self.palette.accent();
        // dış çember
        painter.circle_stroke(ptr, 19.0, Stroke::new(2.0, Color32::from_black_alpha(180)));
        painter.circle_stroke(ptr, 18.0, Stroke::new(1.5, Color32::WHITE));
        painter.line_segment([ptr - Vec2::new(26.0, 0.0), ptr - Vec2::new(12.0, 0.0)], Stroke::new(1.5, Color32::WHITE));
        painter.line_segment([ptr + Vec2::new(12.0, 0.0), ptr + Vec2::new(26.0, 0.0)], Stroke::new(1.5, Color32::WHITE));
        painter.line_segment([ptr - Vec2::new(0.0, 26.0), ptr - Vec2::new(0.0, 12.0)], Stroke::new(1.5, Color32::WHITE));
        painter.line_segment([ptr + Vec2::new(0.0, 12.0), ptr + Vec2::new(0.0, 26.0)], Stroke::new(1.5, Color32::WHITE));

        if let Some((r, g, b)) = col {
            let txt = fmt_text(&self.fmt, r, g, b);
            let rgb_txt = format!("{r}, {g}, {b}");
            let hint = format!("Tıkla: kopyala · C: biçim ({}) · Esc", self.fmt);
            let bg = Color32::from_rgba_unmultiplied(0x20, 0x20, 0x20, 240);
            let fg = Color32::WHITE;
            let font_big = FontId::proportional(15.0);
            let font_small = FontId::proportional(11.5);
            let g1 = ctx.fonts_mut(|f| f.layout_no_wrap(txt.clone(), font_big.clone(), fg));
            let g2 = ctx.fonts_mut(|f| f.layout_no_wrap(rgb_txt.clone(), font_small.clone(), Color32::from_gray(200)));
            let g3 = ctx.fonts_mut(|f| f.layout_no_wrap(hint, font_small, Color32::from_gray(170)));
            let sw = 26.0;
            let w = (sw + 8.0 + g1.size().x.max(g2.size().x).max(g3.size().x) + 20.0).max(190.0);
            let h = 16.0 + g1.size().y + g2.size().y + g3.size().y + 20.0;
            let mut pos = ptr + Vec2::new(30.0, 22.0);
            if pos.x + w > size.x - 6.0 {
                pos.x = ptr.x - w - 30.0;
            }
            if pos.y + h > size.y - 6.0 {
                pos.y = ptr.y - h - 22.0;
            }
            let r_rect = Rect::from_min_size(Pos2::new(pos.x.max(4.0), pos.y.max(4.0)), Vec2::new(w, h));
            painter.rect_filled(r_rect, 10.0, bg);
            painter.rect_stroke(r_rect, 10.0, Stroke::new(1.0, Color32::from_white_alpha(40)), egui::StrokeKind::Inside);
            // renk örneği
            let sw_rect = Rect::from_min_size(r_rect.min + Vec2::new(10.0, 10.0), Vec2::splat(sw));
            painter.rect_filled(sw_rect, 6.0, Color32::from_rgb(r, g, b));
            painter.rect_stroke(sw_rect, 6.0, Stroke::new(1.0, Color32::from_white_alpha(120)), egui::StrokeKind::Inside);
            let mut y = r_rect.min.y + 8.0;
            let x = r_rect.min.x + 10.0 + sw + 8.0;
            painter.galley(Pos2::new(x, y), g1, fg);
            y += 18.0;
            painter.galley(Pos2::new(x, y), g2, Color32::WHITE);
            y += 16.0;
            painter.galley(Pos2::new(x, y), g3, Color32::WHITE);
            // nişangâh içi renk noktası
            painter.circle_filled(ptr, 3.0, Color32::from_rgb(r, g, b));
            painter.circle_stroke(ptr, 3.0, Stroke::new(1.0, accent));
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(20));
        None
    }
}
