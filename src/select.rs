//! Seçim katmanı (tam ekran saydam katman) + geri sayım hapı.
//!
//! Ekran karartılmaz; masaüstü canlı görünür. Üstte yüzen araç çubuğu (Dikdörtgen / Serbest /
//! Pencere / Tam ekran + Hızlı işaretle), artı çizgisi, seçim çerçevesi, boyut etiketi, büyüteç.
//! Pencere modu: GNOME köprüsü → XWayland (x11rb) → görüntüden kenar kestirimi (detect.rs).

use crate::config::mode_label;
use crate::detect::Detector;
use crate::gnome::WindowInfo;
use crate::theme::Palette;
use crate::ui::{self, BtnState, Icons};
use crate::winlist;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Stroke, TextureHandle, Vec2};
use image::RgbaImage;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};

#[derive(Clone, Debug)]
pub enum Selection {
    Rect([i32; 4]),
    Poly(Vec<[i32; 2]>),
}

pub struct SelectOverlay {
    pub mode: String,
    pub img: Option<Arc<RgbaImage>>,
    rx: Option<Receiver<Result<RgbaImage, String>>>,
    pub err: Option<String>,
    pub start: Option<Pos2>,
    pub cur: Pos2,
    pub down: bool,
    pub poly: Vec<Pos2>,
    pub finished: Option<Selection>,
    pub cancelled: bool,
    pub windows: Vec<WindowInfo>,
    pub hover_rect: Option<[i32; 4]>,
    win_level: usize,
    det: Option<Arc<Detector>>,
    last_win_poll: std::time::Instant,
    tex: Option<TextureHandle>,
    last_tex: std::time::Instant,
    pub palette: Palette,
    pub quick: bool,
    logged: bool,
    bg_tex: Option<TextureHandle>,
}

impl SelectOverlay {
    pub fn new(mode: &str, palette: Palette) -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(crate::gnome::grab_screen());
        });
        Self {
            mode: mode.to_string(),
            img: None,
            rx: Some(rx),
            err: None,
            start: None,
            cur: Pos2::ZERO,
            down: false,
            poly: Vec::new(),
            finished: None,
            cancelled: false,
            windows: vec![],
            hover_rect: None,
            win_level: 0,
            det: None,
            last_win_poll: std::time::Instant::now() - std::time::Duration::from_secs(5),
            tex: None,
            last_tex: std::time::Instant::now() - std::time::Duration::from_secs(5),
            palette,
            quick: false,
            logged: false,
            bg_tex: None,
        }
    }

    /// Ekran görüntüsü hazır alınmışken katmanı kurar (senkron yakalama; Python ile aynı).
    pub fn new_with(mode: &str, palette: Palette, img: Result<image::RgbaImage, String>) -> Self {
        let mut s = Self::new(mode, palette);
        // arka plan iş parçacığını bekleme: sonucu doğrudan koy
        s.rx = None;
        match img {
            Ok(im) => s.img = Some(Arc::new(im)),
            Err(e) => s.err = Some(e),
        }
        s
    }

    /// Görüntü pikseli (ekran koordinatı; pikseller).
    fn pixel(&self, x: i32, y: i32) -> Option<[u8; 4]> {
        let img = self.img.as_ref()?;
        if x < 0 || y < 0 || x as u32 >= img.width() || y as u32 >= img.height() {
            return None;
        }
        Some(img.get_pixel(x as u32, y as u32).0)
    }

    fn poll_image(&mut self) {
        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(Ok(img)) => {
                    self.img = Some(Arc::new(img));
                    self.rx = None;
                }
                Ok(Err(e)) => {
                    self.err = Some(e);
                    self.rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.rx = None;
                }
            }
        }
    }

    fn gsize(&self, ppp: f32) -> Vec2 {
        match &self.img {
            Some(img) => Vec2::new(img.width() as f32 / ppp, img.height() as f32 / ppp),
            None => Vec2::new(1920.0, 1080.0),
        }
    }

    /// Pencere modu adayları: imlecin altındaki pencereler (üstteki önce) ya da görüntü kestirimi.
    fn window_candidates(&mut self, px: i32, py: i32) -> Vec<[i32; 4]> {
        let mut out: Vec<[i32; 4]> = vec![];
        let mut wins: Vec<&WindowInfo> = self
            .windows
            .iter()
            .filter(|w| px >= w.x && px < w.x + w.w && py >= w.y && py < w.y + w.h)
            .collect();
        wins.sort_by_key(|w| -w.stack);
        for w in wins {
            let rc = [w.x.max(0), w.y.max(0), w.w, w.h];
            if rc[2] < 64 || rc[3] < 64 {
                continue;
            }
            if out.iter().any(|o| (rc[0] - o[0]).abs() <= 6 && (rc[1] - o[1]).abs() <= 6 && (rc[2] - o[2]).abs() <= 6 && (rc[3] - o[3]).abs() <= 6) {
                continue;
            }
            out.push(rc);
        }
        if !out.is_empty() {
            return out;
        }
        if self.det.is_none() {
            if let Some(img) = &self.img {
                let wins = self.windows.clone();
                self.det = Some(Arc::new(Detector::new(img, wins)));
            }
        }
        match &self.det {
            Some(d) => d.candidates(px, py),
            None => vec![],
        }
    }

    /// Katmanı çizer ve sonucu döndürür (Some → katman kapanır).
    pub fn draw(&mut self, ui: &mut egui::Ui, ic: &mut Icons) -> Option<Result<Selection, ()>> {
        self.poll_image();
        let ctx = ui.ctx().clone();
        let ppp = ctx.pixels_per_point();
        let size = self.gsize(ppp);
        let p = self.palette;
        let accent = p.accent();
        let hint_bg = Color32::from_rgba_unmultiplied(0x20, 0x20, 0x20, 240);

        // pencere boyutu ekranın tamamı olsun
        let cur_size = ui.max_rect().size();
        if (cur_size - size).length() > 2.0 {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
        }

        let ptr = ctx
            .input(|i| i.pointer.hover_pos().or_else(|| i.pointer.latest_pos()))
            .unwrap_or_else(|| Pos2::new(size.x / 2.0, size.y / 2.0));
        self.cur = ptr;
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let secondary = ctx.input(|i| i.pointer.secondary_clicked());
        let primary_pressed = ctx.input(|i| i.pointer.primary_pressed());
        let primary_released = ctx.input(|i| i.pointer.primary_released());

        if esc || secondary {
            return Some(Err(()));
        }

        // ---- üstte yüzen araç çubuğu (Python sürümündeki OverlayToolbar ile aynı) ----
        let bar_w = 640.0f32;
        let bar_pos = Pos2::new(((size.x - bar_w) / 2.0).max(8.0), 22.0);
        let mut new_mode: Option<String> = None;
        let bar_rect: Rect;
        let area = egui::Area::new(egui::Id::unique("ea-sel-toolbar")).order(egui::Order::Foreground).fixed_pos(bar_pos).show(&ctx, |ui| {
            egui::Frame::new()
                .fill(p.surface())
                .stroke(Stroke::new(1.0, p.border_strong()))
                .corner_radius(egui::CornerRadius::same(10))
                .inner_margin(egui::Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(4.0, 0.0);
                    ui.horizontal(|ui| {
                        for (m, icon, tip) in [
                            ("rect", "rect", "Dikdörtgen"),
                            ("freeform", "freeform", "Serbest biçimli"),
                            ("window", "window", "Pencere"),
                            ("full", "full", "Tam ekran"),
                        ] {
                            if ui::tool_button(ui, ic, &p, icon, 22.0, tip, BtnState::checked(self.mode == m)).clicked() && self.mode != m {
                                new_mode = Some(m.to_string());
                            }
                        }
                        ui::vline(ui, &p);
                        let quick_lbl = "Hızlı işaretle";
                        let quick_txt = format!(" {quick_lbl}");
                        if ui::button(ui, ic, &p, Some("highlighter"), &quick_txt, ui::Kind::Flat, BtnState::checked(self.quick)).clicked() {
                            self.quick = !self.quick;
                        }
                        ui::vline(ui, &p);
                        ui.label(egui::RichText::new("Seçmek için sürükleyin · Esc iptal").font(ui::font(13.0)).color(p.text3()));
                    });
                });
        });
        bar_rect = area.response.rect;
        if let Some(m) = new_mode {
            self.mode = m;
            self.win_level = 0;
            self.hover_rect = None;
            self.poly.clear();
            self.start = None;
            self.down = false;
            if self.mode == "full" {
                return Some(Ok(Selection::Rect([0, 0, size.x.round() as i32, size.y.round() as i32])));
            }
        }
        let over_bar = bar_rect.contains(ptr);
        let primary_pressed = primary_pressed && !over_bar;
        let primary_released = primary_released && !over_bar;

        match self.mode.as_str() {
            "full" => {
                if self.img.is_some() {
                    return Some(Ok(Selection::Rect([0, 0, size.x.round() as i32, size.y.round() as i32])));
                }
            }
            "window" => {
                let (px, py) = ((ptr.x * ppp) as i32, (ptr.y * ppp) as i32);
                if self.last_win_poll.elapsed() > std::time::Duration::from_millis(250) || self.hover_rect.is_none() {
                    self.last_win_poll = std::time::Instant::now();
                    self.windows = winlist::list_windows(true);
                    let cands = self.window_candidates(px, py);
                    self.hover_rect = if cands.is_empty() {
                        None
                    } else {
                        Some(cands[self.win_level.min(cands.len() - 1)])
                    };
                }
                if self.hover_rect.is_none() && self.img.is_some() {
                    let cands = self.window_candidates(px, py);
                    self.hover_rect = if cands.is_empty() { None } else { Some(cands[self.win_level.min(cands.len() - 1)]) };
                }
                // Tab / Shift+Tab: iç içe pencereler arasında gez
                let tab = ctx.input(|i| i.key_pressed(egui::Key::Tab));
                let back = ctx.input(|i| i.modifiers.shift);
                if tab {
                    let cands = self.window_candidates(px, py);
                    let n = cands.len();
                    if n > 0 {
                        let step: isize = if back { -1 } else { 1 };
                        self.win_level = ((self.win_level as isize + step).rem_euclid(n as isize)) as usize;
                        self.hover_rect = Some(cands[self.win_level]);
                    }
                }
                let enter = ctx.input(|i| i.key_pressed(egui::Key::Enter));
                if (primary_pressed || enter) && !over_bar {
                    if let Some(r) = self.hover_rect {
                        return Some(Ok(Selection::Rect(r)));
                    }
                }
            }
            "freeform" => {
                if primary_pressed {
                    self.poly.clear();
                    self.poly.push(ptr);
                    self.down = true;
                } else if self.down && ctx.input(|i| i.pointer.primary_down()) {
                    if self.poly.last().map(|l| (*l - ptr).length()).unwrap_or(9.0) > 1.5 {
                        self.poly.push(ptr);
                    }
                } else if self.down && primary_released {
                    self.down = false;
                    if self.poly.len() >= 3 {
                        let pts: Vec<[i32; 2]> = self
                            .poly
                            .iter()
                            .map(|q| [(q.x * ppp).round() as i32, (q.y * ppp).round() as i32])
                            .collect();
                        return Some(Ok(Selection::Poly(pts)));
                    }
                    self.poly.clear();
                }
            }
            _ => {
                // rect: sürükle-bırak ya da tıkla-tıkla
                if primary_pressed {
                    match self.start {
                        None => {
                            self.start = Some(ptr);
                            self.down = true;
                        }
                        Some(s) => {
                            let r = Rect::from_two_pos(s, ptr);
                            if r.width() >= 3.0 && r.height() >= 3.0 {
                                return Some(Ok(Selection::Rect([
                                    (r.min.x * ppp).round() as i32,
                                    (r.min.y * ppp).round() as i32,
                                    (r.width() * ppp).round() as i32,
                                    (r.height() * ppp).round() as i32,
                                ])));
                            }
                            self.start = Some(ptr);
                            self.down = true;
                        }
                    }
                } else if self.down && primary_released {
                    self.down = false;
                    if let Some(s) = self.start {
                        let r = Rect::from_two_pos(s, ptr);
                        if r.width() >= 6.0 && r.height() >= 6.0 {
                            return Some(Ok(Selection::Rect([
                                (r.min.x * ppp).round() as i32,
                                (r.min.y * ppp).round() as i32,
                                (r.width() * ppp).round() as i32,
                                (r.height() * ppp).round() as i32,
                            ])));
                        }
                    }
                }
            }
        }

        // ---------- çizim ----------
        if !self.logged {
            self.logged = true;
            crate::log::log_event(&format!("select.paint mode={} size={:.0}x{:.0} img={} ppp={:.2} bar={:.0},{:.0} maxrect={:.0}x{:.0}", self.mode, size.x, size.y, self.img.is_some(), ppp, bar_pos.x, bar_pos.y, ui.max_rect().width(), ui.max_rect().height()));
        }
        let painter = ui.painter().clone();
        let full = Rect::from_min_size(Pos2::ZERO, size);
        // donmuş ekran görüntüsü (Python: p.drawImage(self.rect(), self.img))
        if self.bg_tex.is_none() {
            if let Some(img) = &self.img {
                let mut px = Vec::with_capacity((img.width() * img.height()) as usize);
                for p in img.pixels() {
                    px.push(Color32::from_rgba_unmultiplied(p.0[0], p.0[1], p.0[2], p.0[3]));
                }
                let ci = egui::ColorImage::new([img.width() as usize, img.height() as usize], px);
                self.bg_tex = Some(ctx.load_texture("sel-bg", ci, egui::TextureOptions::LINEAR));
            }
        }
        if let Some(t) = &self.bg_tex {
            painter.image(t.id(), full, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        } else {
            painter.rect_filled(full, 0.0, Color32::from_rgb(0x18, 0x18, 0x18));
            painter.text(full.center(), Align2::CENTER_CENTER, "Ekran görüntüsü hazırlanıyor…", FontId::proportional(15.0), Color32::WHITE);
        }

        // büyüteç için doku (10 fps sınırı)
        if self.img.is_some() && self.last_tex.elapsed() > std::time::Duration::from_millis(60) {
            self.last_tex = std::time::Instant::now();
            let (ix, iy) = ((ptr.x * ppp) as i32, (ptr.y * ppp) as i32);
            if let Some(tex_img) = self.build_loupe(ix, iy) {
                match &mut self.tex {
                    Some(t) => t.set(tex_img, egui::TextureOptions::NEAREST),
                    None => self.tex = Some(ctx.load_texture("loupe", tex_img, egui::TextureOptions::NEAREST)),
                }
            }
        }

        match self.mode.as_str() {
            "window" => {
                if let Some(r) = self.hover_rect {
                    let wr = Rect::from_min_size(Pos2::new(r[0] as f32 / ppp, r[1] as f32 / ppp), Vec2::new(r[2] as f32 / ppp, r[3] as f32 / ppp));
                    painter.rect_filled(wr, 0.0, Color32::from_rgba_unmultiplied(0x60, 0xcd, 0xff, 30));
                    painter.rect_stroke(wr, 0.0, Stroke::new(2.0, accent), egui::StrokeKind::Outside);
                    for c in [wr.left_top(), wr.right_top(), wr.left_bottom(), wr.right_bottom()] {
                        painter.circle_filled(c, 4.0, accent);
                    }
                    self.chip(&ctx, wr.left_top() + Vec2::new(0.0, -30.0), &format!("Pencere  {} × {}", r[2], r[3]), hint_bg, Color32::WHITE);
                }
            }
            "full" => {
                self.chip(&ctx, full.center_bottom() - Vec2::new(0.0, 46.0), "Tam ekran alınıyor…", hint_bg, Color32::WHITE);
            }
            "freeform" => {
                if self.poly.len() >= 2 {
                    let pts: Vec<Pos2> = self.poly.clone();
                    painter.add(egui::Shape::line(pts.clone(), Stroke::new(2.0, accent)));
                    if let Some(first) = pts.first() {
                        let a = *pts.last().unwrap();
                        let b = *first;
                        painter.line_segment([a, b], Stroke::new(1.0, accent.gamma_multiply(0.6)));
                    }
                }
                self.crosshair(&painter, size, ptr, accent, true);
                self.size_chip(&ctx, ptr, format!("Serbest biçimli"), hint_bg);
            }
            _ => {
                self.crosshair(&painter, size, ptr, accent, true);
                if let Some(s) = self.start {
                    let r = Rect::from_two_pos(s, self.cur);
                    painter.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(0x60, 0xcd, 0xff, 24));
                    painter.rect_stroke(r, 0.0, Stroke::new(2.0, accent), egui::StrokeKind::Outside);
                    for c in [r.left_top(), r.right_top(), r.left_bottom(), r.right_bottom()] {
                        painter.circle_filled(c, 4.0, accent);
                    }
                    let (w, h) = (r.width() * ppp, r.height() * ppp);
                    let label = format!("{}  ·  {} × {}", mode_label(&self.mode), w.round() as i32, h.round() as i32);
                    let ty = if r.bottom() + 30.0 < size.y { r.bottom() + 8.0 } else { r.bottom() - 30.0 };
                    self.chip(&ctx, Pos2::new(r.left(), ty), &label, hint_bg, Color32::WHITE);
                }
            }
        }

        // Büyüteç: imlecin sağında/altında
        if let Some(t) = &self.tex {
            let side = 150.0;
            let mut lx = ptr.x + 26.0;
            let mut ly = ptr.y + 26.0;
            if lx + side + 40.0 > size.x {
                lx = ptr.x - 26.0 - side - 40.0;
            }
            if ly + side + 40.0 > size.y {
                ly = ptr.y - side - 26.0;
            }
            let lrect = Rect::from_min_size(Pos2::new(lx.max(0.0), ly.max(0.0)), Vec2::splat(side));
            painter.rect_filled(lrect.expand(2.0), 10.0, Color32::from_rgba_unmultiplied(0x1e, 0x1e, 0x1e, 235));
            painter.image(t.id(), lrect.shrink(2.0), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
            painter.rect_stroke(lrect.expand(2.0), 10.0, Stroke::new(1.0, Color32::from_white_alpha(70)), egui::StrokeKind::Inside);
            let c = lrect.center();
            painter.rect_stroke(Rect::from_center_size(c, Vec2::splat(13.0)), 0.0, Stroke::new(1.0, accent), egui::StrokeKind::Inside);

            let (ix, iy) = ((ptr.x * ppp) as i32, (ptr.y * ppp) as i32);
            if let Some(px) = self.pixel(ix, iy) {
                let cap = format!("{ix}, {iy} · #{:02X}{:02X}{:02X}", px[0], px[1], px[2]);
                self.chip(&ctx, Pos2::new(lrect.left() - 2.0, lrect.bottom() + 10.0), &cap, hint_bg, Color32::WHITE);
            }
        }

        ctx.request_repaint_after(std::time::Duration::from_millis(16));
        None
    }

    fn crosshair(&self, painter: &egui::Painter, size: Vec2, ptr: Pos2, accent: Color32, _dashed: bool) {
        let thin = Stroke::new(1.0, accent.gamma_multiply(0.55));
        painter.line_segment([Pos2::new(0.0, ptr.y), Pos2::new(size.x, ptr.y)], thin);
        painter.line_segment([Pos2::new(ptr.x, 0.0), Pos2::new(ptr.x, size.y)], thin);
    }

    fn chip(&self, ctx: &egui::Context, pos: Pos2, text: &str, bg: Color32, fg: Color32) {
        let galley = ctx.fonts_mut(|f| f.layout_no_wrap(text.to_string(), FontId::proportional(12.5), fg));
        let size = galley.size() + Vec2::new(16.0, 8.0);
        let screen = ctx.content_rect();
        let mut pnt = pos;
        if pnt.x + size.x > screen.right() {
            pnt.x = screen.right() - size.x - 4.0;
        }
        if pnt.x < 0.0 {
            pnt.x = 0.0;
        }
        if pnt.y + size.y > screen.bottom() {
            pnt.y = screen.bottom() - size.y - 4.0;
        }
        if pnt.y < 0.0 {
            pnt.y = 0.0;
        }
        let r = Rect::from_min_size(pnt, size);
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("chip")));
        painter.rect_filled(r, 6.0, bg);
        painter.galley(r.min + Vec2::new(8.0, 4.0), galley, fg);
    }

    fn size_chip(&self, ctx: &egui::Context, ptr: Pos2, text: String, bg: Color32) {
        self.chip(ctx, ptr + Vec2::new(18.0, 18.0), &text, bg, Color32::WHITE);
    }

    /// Büyüteç için 22×22 piksel alanı 150×150'ye büyütür.
    fn build_loupe(&self, ix: i32, iy: i32) -> Option<egui::ColorImage> {
        let _img = self.img.as_ref()?;
        let n: i32 = 22;
        let mut px = Vec::with_capacity((n * n) as usize);
        for dy in -n / 2..n / 2 {
            for dx in -n / 2..n / 2 {
                let c = self.pixel(ix + dx, iy + dy).unwrap_or([0, 0, 0, 255]);
                px.push(Color32::from_rgba_unmultiplied(c[0], c[1], c[2], 255));
            }
        }
        Some(egui::ColorImage::new([n as usize, n as usize], px))
    }
}

/// Seçimi görüntüye uygular: dikdörtgen kırpar, serbest biçimde dışını saydamlar.
pub fn crop_selection(img: &RgbaImage, sel: &Selection) -> Option<RgbaImage> {
    match sel {
        Selection::Rect([x, y, w, h]) => {
            let (iw, ih) = (img.width() as i32, img.height() as i32);
            let x0 = (*x).clamp(0, iw);
            let y0 = (*y).clamp(0, ih);
            let x1 = (*x + *w).clamp(0, iw);
            let y1 = (*y + *h).clamp(0, ih);
            if x1 - x0 < 2 || y1 - y0 < 2 {
                return None;
            }
            Some(image::imageops::crop_imm(img, x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32).to_image())
        }
        Selection::Poly(pts) => {
            if pts.len() < 3 {
                return None;
            }
            let x0 = pts.iter().map(|p| p[0]).min()?;
            let x1 = pts.iter().map(|p| p[0]).max()?;
            let y0 = pts.iter().map(|p| p[1]).min()?;
            let y1 = pts.iter().map(|p| p[1]).max()?;
            let (iw, ih) = (img.width() as i32, img.height() as i32);
            let (x0, y0) = (x0.clamp(0, iw - 1), y0.clamp(0, ih - 1));
            let (x1, y1) = (x1.clamp(0, iw - 1), y1.clamp(0, ih - 1));
            let (w, h) = ((x1 - x0 + 1) as u32, (y1 - y0 + 1) as u32);
            if w < 2 || h < 2 {
                return None;
            }
            let mut out = image::imageops::crop_imm(img, x0 as u32, y0 as u32, w, h).to_image();
            for y in 0..h {
                for x in 0..w {
                    let px = (x as i32 + x0) as f32 + 0.5;
                    let py = (y as i32 + y0) as f32 + 0.5;
                    if !point_in_poly(px, py, pts) {
                        out.get_pixel_mut(x, y).0[3] = 0;
                    }
                }
            }
            Some(out)
        }
    }
}

fn point_in_poly(x: f32, y: f32, pts: &[[i32; 2]]) -> bool {
    let mut inside = false;
    let n = pts.len();
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = (pts[i][0] as f32, pts[i][1] as f32);
        let (xj, yj) = (pts[j][0] as f32, pts[j][1] as f32);
        if ((yi > y) != (yj > y)) && (x < (xj - xi) * (y - yi) / (yj - yi) + xi) {
            inside = !inside;
        }
        j = i;
    }
    inside
}

// ---------------------------------------------------------------------------
// Geri sayım hapı: ekranı kaplamayan, saydam, girdi geçirgen küçük pencere.
// ---------------------------------------------------------------------------

pub struct Countdown {
    pub seconds_left: f64,
    pub text: String,
    pub total: i32,
    pub palette: Palette,
    pub finished: bool,
    last: std::time::Instant,
}

impl Countdown {
    pub fn new(seconds: i32, palette: Palette) -> Self {
        Self {
            seconds_left: seconds as f64,
            text: "Ekran alıntısı için hazırlanıyor…".into(),
            total: seconds,
            palette,
            finished: false,
            last: std::time::Instant::now(),
        }
    }

    pub fn tick(&mut self) {
        let now = std::time::Instant::now();
        let dt = (now - self.last).as_secs_f64();
        self.last = now;
        if dt > 0.0 && dt < 2.0 {
            self.seconds_left -= dt;
        }
        if self.seconds_left <= 0.0 {
            self.finished = true;
        }
    }

    pub fn draw(&mut self, ui: &mut egui::Ui) {
        self.tick();
        let p = self.palette;
        let ctx = ui.ctx().clone();
        let rect = Rect::from_min_size(Pos2::ZERO, ui.available_size());
        let painter = ui.painter().clone();
        // Saydam zemin: yalnızca hap çizilir (Python: WA_TranslucentBackground + 18 köşe).
        let s = p.surface();
        let bg = Color32::from_rgba_unmultiplied(s.r(), s.g(), s.b(), 232);
        let b = p.border_strong();
        let bd = Color32::from_rgba_unmultiplied(b.r(), b.g(), b.b(), 200);
        painter.rect(rect, egui::CornerRadius::same(18), bg, Stroke::new(1.0, bd), egui::StrokeKind::Inside);
        // Dairesel ilerleme + kalan saniye: çap 46, sol boşluk 14 → merkez (37, 32).
        let d = 46.0_f32;
        let cx = 14.0 + d / 2.0;
        let cy = rect.height() / 2.0;
        painter.circle_stroke(Pos2::new(cx, cy), d / 2.0, Stroke::new(4.0, p.border()));
        let frac = (self.seconds_left / self.total.max(1) as f64).clamp(0.0, 1.0) as f32;
        if frac > 0.002 {
            let r = d / 2.0 - 1.0;
            let steps = ((72.0 * frac).ceil() as usize).max(3);
            let mut pts = Vec::with_capacity(steps + 1);
            for i in 0..=steps {
                // 12 yönünden saat yönünde (Python: drawArc(90°, -360°·frac))
                let a = std::f32::consts::FRAC_PI_2 - frac * std::f32::consts::TAU * (i as f32 / steps as f32);
                pts.push(Pos2::new(cx + r * a.cos(), cy - r * a.sin()));
            }
            let col = p.accent();
            painter.circle_filled(pts[0], 2.0, col);
            painter.circle_filled(*pts.last().unwrap(), 2.0, col);
            painter.add(egui::Shape::line(pts, Stroke::new(4.0, col)));
        }
        // kalan saniye — kalın 20, hapın ortasında
        let num = (self.seconds_left.ceil() as i32).max(1);
        let g = ctx.fonts_mut(|f| f.layout_no_wrap(format!("{num}"), crate::ui::bold(20.0), p.text()));
        let gs = g.size();
        painter.galley(Pos2::new(cx - gs.x / 2.0, cy - gs.y / 2.0), g, p.text());
        // metinler: "Ekran alıntısı" (kalın 13) + açıklama (11, ikincil renk)
        let tx = cx + d / 2.0 + 12.0;
        let g1 = ctx.fonts_mut(|f| f.layout_no_wrap("Ekran alıntısı".to_string(), crate::ui::bold(13.0), p.text()));
        painter.galley(Pos2::new(tx, 22.0 - g1.size().y / 2.0), g1, p.text());
        let max_w = (rect.width() - tx - 10.0).max(40.0);
        let shown = crate::ui::elide_middle(&ctx, &self.text, crate::ui::font(11.0), max_w);
        let g2 = ctx.fonts_mut(|f| f.layout_no_wrap(shown, crate::ui::font(11.0), p.text2()));
        painter.galley(Pos2::new(tx, 41.0 - g2.size().y / 2.0), g2, p.text2());
        ctx.request_repaint_after(std::time::Duration::from_millis(33));
    }
}

/// "Mükemmel ekran görüntüsü": kenarlardaki boşluğu içerik sınırına kırpar (detect::content_bbox).
pub fn trim_content(img: &RgbaImage) -> RgbaImage {
    let (w, h) = (img.width() as i32, img.height() as i32);
    if w < 16 || h < 16 {
        return img.clone();
    }
    let b = crate::detect::content_bbox(img, [0, 0, w, h]);
    if b[0] == 0 && b[1] == 0 && b[2] == w && b[3] == h {
        return img.clone();
    }
    crop_selection(img, &Selection::Rect(b)).unwrap_or_else(|| img.clone())
}

/// Tek renkli boşlukları kırpar (yedek yöntem; content_bbox sonuç vermezse).
pub fn trim_uniform(img: &RgbaImage) -> RgbaImage {
    let (w, h) = (img.width(), img.height());
    if w < 8 || h < 8 {
        return img.clone();
    }
    let corner = img.get_pixel(0, 0).0;
    let row_uniform = |y: u32| (0..w).all(|x| img.get_pixel(x, y).0 == corner);
    let col_uniform = |x: u32| (0..h).all(|y| img.get_pixel(x, y).0 == corner);
    let mut x0 = 0;
    while x0 < w && col_uniform(x0) {
        x0 += 1;
    }
    let mut x1 = w;
    while x1 > x0 && col_uniform(x1 - 1) {
        x1 -= 1;
    }
    let mut y0 = 0;
    while y0 < h && row_uniform(y0) {
        y0 += 1;
    }
    let mut y1 = h;
    while y1 > y0 && row_uniform(y1 - 1) {
        y1 -= 1;
    }
    let (cw, ch) = (x1.saturating_sub(x0), y1.saturating_sub(y0));
    if cw < w / 6 || ch < h / 6 || cw == 0 || ch == 0 {
        return img.clone();
    }
    image::imageops::crop_imm(img, x0, y0, cw, ch).to_image()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_img() -> RgbaImage {
        let mut im = RgbaImage::from_pixel(40, 30, image::Rgba([10, 10, 10, 255]));
        for y in 8..22 {
            for x in 6..34 {
                im.put_pixel(x, y, image::Rgba([200, 50, 50, 255]));
            }
        }
        im
    }

    #[test]
    fn trim_uniform_crops_borders() {
        let im = test_img();
        let t = trim_uniform(&im);
        assert_eq!((t.width(), t.height()), (28, 14));
    }

    #[test]
    fn trim_uniform_keeps_uniform_image() {
        let im = RgbaImage::from_pixel(20, 20, image::Rgba([1, 2, 3, 255]));
        let t = trim_uniform(&im);
        assert_eq!((t.width(), t.height()), (20, 20));
    }

    #[test]
    fn crop_rect_and_poly() {
        let im = test_img();
        let c = crop_selection(&im, &Selection::Rect([6, 8, 28, 14])).unwrap();
        assert_eq!((c.width(), c.height()), (28, 14));
        let p = crop_selection(&im, &Selection::Poly(vec![[6, 8], [34, 8], [34, 22], [6, 22]])).unwrap();
        assert_eq!((p.width(), p.height()), (29, 15));
        assert_eq!(p.get_pixel(0, 0).0[3], 255);
        assert_eq!(p.get_pixel(28, 0).0[3], 0);
        assert!(crop_selection(&im, &Selection::Rect([0, 0, 1, 1])).is_none());
    }
}
