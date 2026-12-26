//! Düzenleyici pencere: tuval, araç çubuğu, açıklama araçları, kırpma, kaydet/kopyala.

use crate::config::{self, Settings};
use crate::fileio;
use crate::theme::Palette;
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Stroke, Vec2};
use image::{Rgba, RgbaImage};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Pen,
    Highlighter,
    Rect,
    Ellipse,
    Arrow,
    Redact,
    Text,
    Crop,
}

impl Tool {
    pub fn label(&self) -> &'static str {
        match self {
            Tool::Pen => "Kalem",
            Tool::Highlighter => "Vurgulayıcı",
            Tool::Rect => "Dikdörtgen",
            Tool::Ellipse => "Elips",
            Tool::Arrow => "Ok",
            Tool::Redact => "Redaksiyon",
            Tool::Text => "Metin",
            Tool::Crop => "Kırp",
        }
    }
    pub const ALL: [Tool; 8] = [
        Tool::Pen,
        Tool::Highlighter,
        Tool::Rect,
        Tool::Ellipse,
        Tool::Arrow,
        Tool::Redact,
        Tool::Text,
        Tool::Crop,
    ];
}

#[derive(Clone, Debug)]
pub enum Shape {
    Stroke { pts: Vec<Pos2>, color: [u8; 4], width: f32, hl: bool },
    Rect { a: Pos2, b: Pos2, color: [u8; 4], width: f32, fill: Option<[u8; 4]> },
    Ellipse { a: Pos2, b: Pos2, color: [u8; 4], width: f32 },
    Arrow { a: Pos2, b: Pos2, color: [u8; 4], width: f32 },
    Text { pos: Pos2, text: String, color: [u8; 4], size: f32 },
}

fn shift_shape(s: &mut Shape, dx: f32, dy: f32) {
    let d = Vec2::new(dx, dy);
    match s {
        Shape::Stroke { pts, .. } => pts.iter_mut().for_each(|p| *p += d),
        Shape::Rect { a, b, .. } | Shape::Ellipse { a, b, .. } | Shape::Arrow { a, b, .. } => {
            *a += d;
            *b += d;
        }
        Shape::Text { pos, .. } => *pos += d,
    }
}

fn shape_bbox(s: &Shape) -> (f32, f32, f32, f32) {
    match s {
        Shape::Stroke { pts, width, .. } => {
            let x0 = pts.iter().map(|p| p.x).fold(f32::MAX, f32::min) - width;
            let x1 = pts.iter().map(|p| p.x).fold(f32::MIN, f32::max) + width;
            let y0 = pts.iter().map(|p| p.y).fold(f32::MAX, f32::min) - width;
            let y1 = pts.iter().map(|p| p.y).fold(f32::MIN, f32::max) + width;
            (x0, y0, x1, y1)
        }
        Shape::Rect { a, b, width, .. } | Shape::Ellipse { a, b, width, .. } | Shape::Arrow { a, b, width, .. } => (
            a.x.min(b.x) - width,
            a.y.min(b.y) - width,
            a.x.max(b.x) + width,
            a.y.max(b.y) + width,
        ),
        Shape::Text { pos, text, size, .. } => {
            let w = text.chars().count() as f32 * size * 0.6;
            (pos.x, pos.y, pos.x + w, pos.y + size * 1.3)
        }
    }
}

// --- rasterleştirme (dışa aktarma için) ------------------------------------

fn blend_px(img: &mut RgbaImage, x: i32, y: i32, c: [u8; 4]) {
    if x < 0 || y < 0 || x as u32 >= img.width() || y as u32 >= img.height() {
        return;
    }
    let a = c[3] as f32 / 255.0;
    if a <= 0.0 {
        return;
    }
    let p = img.get_pixel_mut(x as u32, y as u32);
    for i in 0..3 {
        p.0[i] = ((1.0 - a) * p.0[i] as f32 + a * c[i] as f32).round().clamp(0.0, 255.0) as u8;
    }
    p.0[3] = 255;
}

fn draw_disc(img: &mut RgbaImage, cx: f32, cy: f32, r: f32, c: [u8; 4]) {
    let r2 = r * r;
    let x0 = (cx - r).floor() as i32;
    let x1 = (cx + r).ceil() as i32;
    let y0 = (cy - r).floor() as i32;
    let y1 = (cy + r).ceil() as i32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            if dx * dx + dy * dy <= r2 {
                blend_px(img, x, y, c);
            }
        }
    }
}

fn draw_line(img: &mut RgbaImage, a: Pos2, b: Pos2, width: f32, c: [u8; 4]) {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len = (dx * dx + dy * dy).sqrt();
    let steps = (len * 1.5).ceil().max(1.0) as i32;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        draw_disc(img, a.x + dx * t, a.y + dy * t, width / 2.0, c);
    }
}

fn flatten(base: &RgbaImage, shapes: &[Shape]) -> RgbaImage {
    let mut img = base.clone();
    for s in shapes {
        match s {
            Shape::Stroke { pts, color, width, .. } => {
                for w in pts.windows(2) {
                    draw_line(&mut img, w[0], w[1], *width, *color);
                }
                if pts.len() == 1 {
                    draw_disc(&mut img, pts[0].x, pts[0].y, *width / 2.0, *color);
                }
            }
            Shape::Rect { a, b, color, width, fill } => {
                let r = Rect::from_two_pos(*a, *b);
                if let Some(f) = fill {
                    let x0 = r.min.x.floor() as i32;
                    let y0 = r.min.y.floor() as i32;
                    let x1 = r.max.x.ceil() as i32;
                    let y1 = r.max.y.ceil() as i32;
                    for y in y0..y1 {
                        for x in x0..x1 {
                            blend_px(&mut img, x, y, *f);
                        }
                    }
                }
                draw_line(&mut img, r.left_top(), r.right_top(), *width, *color);
                draw_line(&mut img, r.right_top(), r.right_bottom(), *width, *color);
                draw_line(&mut img, r.right_bottom(), r.left_bottom(), *width, *color);
                draw_line(&mut img, r.left_bottom(), r.left_top(), *width, *color);
            }
            Shape::Ellipse { a, b, color, width } => {
                let r = Rect::from_two_pos(*a, *b);
                let (cx, cy) = ((r.min.x + r.max.x) / 2.0, (r.min.y + r.max.y) / 2.0);
                let (rx, ry) = (r.width() / 2.0, r.height() / 2.0);
                let steps = ((rx + ry) * 2.0).ceil().max(24.0) as i32;
                let mut prev = Pos2::new(cx + rx, cy);
                for i in 1..=steps {
                    let t = i as f32 / steps as f32 * std::f32::consts::TAU;
                    let p = Pos2::new(cx + rx * t.cos(), cy + ry * t.sin());
                    draw_line(&mut img, prev, p, *width, *color);
                    prev = p;
                }
            }
            Shape::Arrow { a, b, color, width } => {
                draw_line(&mut img, *a, *b, *width, *color);
                let ang = (b.y - a.y).atan2(b.x - a.x);
                let hl = (width * 4.0).max(10.0);
                for da in [2.6_f32, -2.6_f32] {
                    let p = Pos2::new(b.x + hl * (ang + da).cos(), b.y + hl * (ang + da).sin());
                    draw_line(&mut img, *b, p, *width, *color);
                }
            }
            Shape::Text { pos, text, color, size } => {
                draw_text(&mut img, *pos, text, *color, *size);
            }
        }
    }
    img
}

fn font_path() -> Option<&'static str> {
    [
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    ]
    .into_iter()
    .find(|p| std::path::Path::new(p).exists())
}

fn draw_text(img: &mut RgbaImage, pos: Pos2, text: &str, color: [u8; 4], size: f32) {
    let Some(fp) = font_path() else { return };
    let Ok(data) = std::fs::read(fp) else { return };
    let Ok(font) = fontdue::Font::from_bytes(data, fontdue::FontSettings::default()) else { return };
    let px = size.max(8.0);
    let mut x = pos.x;
    let baseline = pos.y + px;
    for ch in text.chars() {
        let (m, bitmap) = font.rasterize(ch, px);
        let x0 = (x + m.xmin as f32).round() as i32;
        let y0 = (baseline - m.ymin as f32 - m.height as f32).round() as i32;
        for (i, cov) in bitmap.iter().enumerate() {
            if *cov == 0 {
                continue;
            }
            let gx = x0 + (i % m.width) as i32;
            let gy = y0 + (i / m.width) as i32;
            let c = [color[0], color[1], color[2], (color[3] as u32 * *cov as u32 / 255) as u8];
            blend_px(img, gx, gy, c);
        }
        x += m.advance_width;
    }
}

// --- düzenleyici ------------------------------------------------------------

pub struct Editor {
    pub img: RgbaImage,
    pub shapes: Vec<Shape>,
    redo: Vec<(RgbaImage, Vec<Shape>)>,
    undo_stack: Vec<(RgbaImage, Vec<Shape>)>,
    tex: Option<egui::TextureHandle>,
    pub tool: Tool,
    pub color: [u8; 4],
    pub width: f32,
    pub palette: Palette,
    pub settings: Settings,
    pub status: String,
    drawing: Option<Shape>,
    down: bool,
    pub text_pos: Option<Pos2>,
    pub text_buf: String,
    pub crop_rect: Option<(Pos2, Pos2)>,
    pub zoom: f32,
    pub pan: Vec2,
    zoom_init: bool,
    pub close: bool,
    pub saved_path: Option<String>,
    pub ocr_open: bool,
    pub ocr_status: String,
    ocr_result: Option<crate::ocr::OcrResult>,
    ocr_rx: Option<std::sync::mpsc::Receiver<Result<crate::ocr::OcrResult, String>>>,
    pub menu_pos: Option<Pos2>,
    menu_frame: u64,
    visual_frame: u64,
    pub visual_pos: Option<Pos2>,
    pub want_settings: bool,
    pub new_snip: bool,
}

impl Editor {
    pub fn new(img: RgbaImage, palette: Palette, settings: Settings) -> Self {
        Self {
            img,
            shapes: vec![],
            redo: vec![],
            undo_stack: vec![],
            tex: None,
            tool: Tool::Pen,
            color: [232, 17, 35, 255],
            width: 4.0,
            palette,
            settings,
            status: String::new(),
            drawing: None,
            down: false,
            text_pos: None,
            text_buf: String::new(),
            crop_rect: None,
            zoom: 1.0,
            pan: Vec2::ZERO,
            zoom_init: false,
            close: false,
            saved_path: None,
            ocr_open: false,
            ocr_status: String::new(),
            ocr_result: None,
            ocr_rx: None,
            menu_pos: None,
            menu_frame: 0,
            visual_frame: 0,
            visual_pos: None,
            want_settings: false,
            new_snip: false,
        }
    }

    /// Görüntüyü ve şekilleri 90° döndürür (Python `_rotate`).
    pub fn rotate(&mut self, cw: bool) {
        self.push_undo();
        let (w, h) = (self.img.width(), self.img.height());
        let mut out = RgbaImage::new(h, w);
        for y in 0..h {
            for x in 0..w {
                let px = *self.img.get_pixel(x, y);
                if cw {
                    out.put_pixel(h - 1 - y, x, px);
                } else {
                    out.put_pixel(y, w - 1 - x, px);
                }
            }
        }
        let map = |q: Pos2| -> Pos2 {
            if cw {
                Pos2::new(h as f32 - q.y, q.x)
            } else {
                Pos2::new(q.y, w as f32 - q.x)
            }
        };
        for sh in &mut self.shapes {
            match sh {
                Shape::Stroke { pts, .. } => { for q in pts.iter_mut() { *q = map(*q); } }
                Shape::Rect { a, b, .. } | Shape::Ellipse { a, b, .. } | Shape::Arrow { a, b, .. } => { *a = map(*a); *b = map(*b); }
                Shape::Text { pos, .. } => { *pos = map(*pos); }
            }
        }
        self.img = out;
        self.tex = None;
        self.status = if cw { "Sağa döndürüldü".into() } else { "Sola döndürüldü".into() };
    }

    fn start_ocr(&mut self) {
        if self.ocr_rx.is_some() {
            return;
        }
        self.ocr_status = "Metin tanınıyor… (cihaz üstü OCR)".into();
        let flat = self.flatten();
        let lang = self.settings.get_str("ocr_lang");
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(crate::ocr::recognize(&flat, &lang));
        });
        self.ocr_rx = Some(rx);
    }

    fn poll_ocr(&mut self) {
        let Some(rx) = &self.ocr_rx else { return };
        match rx.try_recv() {
            Ok(Ok(res)) => {
                self.ocr_status = if res.lines.is_empty() {
                    "Metin bulunamadı.".to_string()
                } else {
                    format!("{} satır, {} kelime tanındı (dil: {}).", res.lines.len(), res.words.len(), res.lang)
                };
                self.ocr_result = Some(res);
                self.ocr_rx = None;
            }
            Ok(Err(e)) => {
                self.ocr_status = e;
                self.ocr_rx = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.ocr_rx = None;
            }
        }
    }

    fn ocr_panel(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        egui::Frame::new().fill(p.surface2()).corner_radius(CornerRadius::same(8)).inner_margin(8.0).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new("OCR").strong());
                ui.label(egui::RichText::new(&self.ocr_status).color(p.text2()));
                let has = self.ocr_result.as_ref().map(|r| !r.text.is_empty()).unwrap_or(false);
                if ui.add_enabled(has, egui::Button::new("Tümünü kopyala")).clicked() {
                    if let Some(r) = &self.ocr_result {
                        match fileio::copy_text(&r.text) {
                            Ok(()) => {
                                self.status = "Tüm metin panoya kopyalandı".into();
                            }
                            Err(e) => self.status = format!("Kopyalanamadı: {e}"),
                        }
                    }
                }
                let has_table = self.ocr_result.as_ref().map(|r| !r.table.is_empty()).unwrap_or(false);
                if ui.add_enabled(has_table, egui::Button::new("Tabloyu kopyala (TSV)")).clicked() {
                    if let Some(r) = &self.ocr_result {
                        let _ = fileio::copy_text(&r.table);
                        self.status = "Tablo panoya kopyalandı (TSV — Excel/Word'e yapıştırın)".into();
                    }
                }
                let nred = self.ocr_result.as_ref().map(|r| r.redactions.len()).unwrap_or(0);
                if ui.add_enabled(nred > 0, egui::Button::new(format!("E-posta/telefonu gizle ({nred})"))).clicked() {
                    if let Some(r) = &self.ocr_result {
                        let boxes = r.redactions.clone();
                        if !boxes.is_empty() {
                            self.push_undo();
                            for b in boxes {
                                self.shapes.push(Shape::Rect {
                                    a: Pos2::new(b[0] as f32, b[1] as f32),
                                    b: Pos2::new(b[2] as f32, b[3] as f32),
                                    color: [0, 0, 0, 255],
                                    width: 0.0,
                                    fill: Some([0, 0, 0, 255]),
                                });
                            }
                            self.tex = None;
                            self.status = format!("{nred} alan gizlendi (siyahla kapatıldı)");
                        }
                    }
                }
                if ui.button("Kapat").clicked() {
                    self.ocr_open = false;
                }
            });
            if let Some(r) = &self.ocr_result {
                egui::ScrollArea::vertical().max_height(110.0).show(ui, |ui| {
                    ui.add(egui::Label::new(egui::RichText::new(&r.text).monospace()).wrap());
                });
            }
        });
        ui.add_space(4.0);
    }

    fn do_undo(&mut self) {
        if let Some((img, shapes)) = self.undo_stack.pop() {
            let cur_img = std::mem::replace(&mut self.img, img);
            let cur_shapes = std::mem::replace(&mut self.shapes, shapes);
            self.redo.push((cur_img, cur_shapes));
            self.tex = None;
            self.zoom_init = false;
            self.saved_path = None;
        }
    }

    fn do_redo(&mut self) {
        if let Some((img, shapes)) = self.redo.pop() {
            let cur_img = std::mem::replace(&mut self.img, img);
            let cur_shapes = std::mem::replace(&mut self.shapes, shapes);
            self.undo_stack.push((cur_img, cur_shapes));
            self.tex = None;
            self.zoom_init = false;
            self.saved_path = None;
        }
    }

    fn push_undo(&mut self) {
        self.undo_stack.push((self.img.clone(), self.shapes.clone()));
        if self.undo_stack.len() > 30 {
            self.undo_stack.remove(0);
        }
        self.redo.clear();
    }

    /// Otomatik adla kaydet (kapatırken otomatik kaydetme için).
    pub fn save_now(&mut self) {
        self.save(None);
    }

    pub fn flatten(&self) -> RgbaImage {
        flatten(&self.img, &self.shapes)
    }

    fn save(&mut self, path: Option<std::path::PathBuf>) {
        let flat = self.flatten();
        let path = path.unwrap_or_else(|| fileio::auto_save_path(&self.settings, ".png"));
        let url = if self.settings.get_bool("html_add_url") { Some(fileio::url_for(&path)) } else { None };
        match fileio::save_image(&path, &flat, url.as_deref()) {
            Ok(()) => {
                self.settings.add_recent(&path.to_string_lossy());
                self.status = format!("Kaydedildi: {}", path.to_string_lossy());
                self.saved_path = Some(path.to_string_lossy().to_string());
                if self.settings.get_bool("copy_to_clipboard") {
                    let _ = fileio::copy_image(&flat);
                }
            }
            Err(e) => self.status = format!("Kaydedilemedi: {e}"),
        }
    }

    pub fn draw(&mut self, ui: &mut egui::Ui, ic: &mut crate::ui::Icons) -> bool {
        let p = self.palette;
        let ctx = ui.ctx().clone();
        if self.tex.is_none() {
            self.tex = Some(tex_from_image(&ctx, &self.img));
        }
        let popup_open = self.menu_pos.is_some() || self.visual_pos.is_some();
        // dekorasyonsuz pencere: dört kenar/köşeden boyutlandırma
        crate::ui::edge_resize(&ctx, ctx.content_rect());
        // kök kare
        egui::Frame::new().fill(p.bg()).stroke(Stroke::new(1.0, p.border())).inner_margin(0.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);
            // ---- başlık çubuğu (38 px) ----
            let avail = ui.available_rect_before_wrap();
            let tb = Rect::from_min_size(avail.min, Vec2::new(avail.width(), 38.0));
            let drag = ui.interact(tb, egui::Id::unique("ea-ed-title"), egui::Sense::click_and_drag());
            let ptr_now = ctx.input(|i| i.pointer.hover_pos()).unwrap_or(Pos2::ZERO);
            if drag.drag_started() && !crate::ui::in_resize_zone(ctx.content_rect(), ptr_now) {
                ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
            if drag.double_clicked() {
                let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
            }
            ui.allocate_ui_with_layout(Vec2::new(avail.width(), 38.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 0.0);
                ui.add_space(12.0);
                let ai = ic.app_icon(&ctx, 18.0);
                let (ir, ir_resp) = ui.allocate_exact_size(Vec2::splat(18.0), egui::Sense::click());
                ui.painter().image(ai.id(), ir, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                let menu_open = self.menu_pos.is_some() || self.visual_pos.is_some();
                let ir_resp = if menu_open { ir_resp } else { ir_resp.on_hover_text("Uygulama menüsü") };
                if ir_resp.clicked() {
                    self.menu_pos = Some(ir.left_bottom() + Vec2::new(0.0, 4.0));
                    self.menu_frame = ctx.cumulative_frame_nr();
                }
                ui.label(egui::RichText::new("Ekran alıntısı").font(crate::ui::bold(14.0)).color(p.text()));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(2.0, 0.0);
                    if crate::ui::tool_button(ui, ic, &p, "close", 16.0, "Kapat", crate::ui::BtnState::on()).clicked() {
                        self.close = true;
                    }
                    if crate::ui::tool_button(ui, ic, &p, "max", 14.0, "Ekranı kapla", crate::ui::BtnState::on()).clicked() {
                        let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
                    }
                    if crate::ui::tool_button(ui, ic, &p, "min", 16.0, "Simge durumuna küçült", crate::ui::BtnState::on()).clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                    }
                    ui.add_space(4.0);
                });
            });

            // ---- araç çubuğu (kart) ----
            egui::Frame::new().inner_margin(egui::Margin { left: 12, right: 12, top: 6, bottom: 0 }).show(ui, |ui| {
                egui::Frame::new()
                    .fill(p.surface())
                    .stroke(Stroke::new(1.0, p.border()))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(3.0, 4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(3.0, 0.0);
                            if crate::ui::button(ui, ic, &p, Some("new"), "Yeni", crate::ui::Kind::Accent, crate::ui::BtnState::on())
                                .on_hover_text("Yeni yakalama: aynı modda")
                                .clicked()
                            {
                                self.new_snip = true;
                            }
                            crate::ui::vline(ui, &p);
                            for (t, icon, tip) in [
                                (Tool::Pen, "pen", "Kalem"),
                                (Tool::Highlighter, "highlighter", "Vurgulayıcı"),
                                (Tool::Rect, "shapes", "Dikdörtgen"),
                                (Tool::Ellipse, "emoji", "Elips"),
                                (Tool::Arrow, "rotate", "Ok"),
                                (Tool::Redact, "redact", "Redaksiyon"),
                                (Tool::Text, "text", "Metin"),
                                (Tool::Crop, "crop", "Kırp"),
                            ] {
                                let sel = self.tool == t;
                                if crate::ui::tool_button(ui, ic, &p, icon, 24.0, tip, crate::ui::BtnState::checked(sel)).clicked() {
                                    self.tool = t;
                                }
                            }
                            crate::ui::vline(ui, &p);
                            if crate::ui::tool_button(ui, ic, &p, "scan", 24.0, "Metin eylemleri (OCR)", crate::ui::BtnState::checked(self.ocr_open)).clicked() {
                                self.ocr_open = !self.ocr_open;
                                if self.ocr_open && self.ocr_result.is_none() {
                                    self.start_ocr();
                                }
                            }
                            if crate::ui::tool_button(ui, ic, &p, "undo", 24.0, "Geri al (Ctrl+Z)", crate::ui::BtnState::on()).clicked() {
                                self.do_undo();
                            }
                            if crate::ui::tool_button(ui, ic, &p, "redo", 24.0, "Yinele (Ctrl+Shift+Z)", crate::ui::BtnState::on()).clicked() {
                                self.do_redo();
                            }
                            // sağa yaslanmış öğeler
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(3.0, 0.0);
                                if crate::ui::button(ui, ic, &p, Some("save"), "Kaydet", crate::ui::Kind::Accent, crate::ui::BtnState::on())
                                    .on_hover_text("Kaydet (Ctrl+S)")
                                    .clicked()
                                {
                                    self.save(None);
                                }
                                if crate::ui::button(ui, ic, &p, Some("saveas"), "Farklı kaydet", crate::ui::Kind::Flat, crate::ui::BtnState::on())
                                    .on_hover_text("Farklı kaydet (Ctrl+Shift+S)")
                                    .clicked()
                                {
                                    let dir = std::path::PathBuf::from(self.settings.snips_dir());
                                    let nm = config::unique_path(&dir, &config::timestamp_name(&self.settings.get_str("name_prefix"), ".png", &config::formatted_now::local_now()));
                                    self.save(Some(nm));
                                }
                                if crate::ui::button(ui, ic, &p, Some("copy"), "Kopyala", crate::ui::Kind::Flat, crate::ui::BtnState::on())
                                    .on_hover_text("Panoya kopyala (Ctrl+C)")
                                    .clicked()
                                {
                                    match fileio::copy_image(&self.flatten()) {
                                        Ok(()) => self.status = "Panoya kopyalandı".into(),
                                        Err(e) => self.status = format!("Kopyalanamadı: {e}"),
                                    }
                                }
                                let vresp = crate::ui::button(ui, ic, &p, Some("lens"), "Görsel ara", crate::ui::Kind::Flat, crate::ui::BtnState::on());
                                let vresp = if self.visual_pos.is_some() { vresp } else { vresp.on_hover_text("Görselden ara (Google Lens · Yandex · Bing · DuckDuckGo)") };
                                if vresp.clicked() {
                                    self.visual_pos = Some(vresp.rect.left_bottom() + Vec2::new(0.0, 2.0));
                                    self.visual_frame = ctx.cumulative_frame_nr();
                                }
                                // hızlı renk paleti + kalınlık
                                crate::ui::vline(ui, &p);
                                ui.add(egui::Slider::new(&mut self.width, 1.0..=24.0).show_value(false));
                                for c in [[255u8, 255, 255, 255], [0, 0, 0, 255], [96, 205, 255, 255], [255, 241, 0, 255], [232, 17, 35, 255]] {
                                    let (r, resp) = ui.allocate_exact_size(Vec2::splat(18.0), egui::Sense::click());
                                    ui.painter().rect_filled(r, 4.0, Color32::from_rgb(c[0], c[1], c[2]));
                                    if self.color == c {
                                        ui.painter().rect_stroke(r.expand(1.0), 4.0, Stroke::new(2.0, p.accent()), egui::StrokeKind::Outside);
                                    }
                                    if resp.clicked() {
                                        self.color = c;
                                    }
                                }
                            });
                        });
                    });
            });

            if !self.status.is_empty() {
                egui::Frame::new().inner_margin(egui::Margin { left: 16, right: 16, top: 4, bottom: 0 }).show(ui, |ui| {
                    crate::ui::dim_label(ui, &p, &self.status);
                });
            }

            // OCR: arka plan sonucu + panel
            self.poll_ocr();
            if self.ocr_open {
                if self.ocr_rx.is_some() {
                    ctx.request_repaint_after(std::time::Duration::from_millis(150));
                }
                self.ocr_panel(ui);
            }

            // metin girişi
            if let Some(tp) = self.text_pos {
                ui.horizontal(|ui| {
                    ui.label("Metin:");
                    let resp = ui.add(egui::TextEdit::singleline(&mut self.text_buf).desired_width(260.0));
                    resp.request_focus();
                    if ui.button("Ekle").clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        if !self.text_buf.trim().is_empty() {
                            self.push_undo();
                            self.shapes.push(Shape::Text {
                                pos: tp,
                                text: self.text_buf.clone(),
                                color: self.color,
                                size: (self.width * 6.0).clamp(14.0, 96.0),
                            });
                        }
                        self.text_pos = None;
                        self.text_buf.clear();
                    }
                    if ui.button("Vazgeç").clicked() {
                        self.text_pos = None;
                        self.text_buf.clear();
                    }
                });
            }

            // kırpma onayı
            if let Some((a, b)) = self.crop_rect {
                ui.horizontal(|ui| {
                    let r = Rect::from_two_pos(a, b);
                    ui.label(format!("Kırpma: {:.0} × {:.0} px", r.width(), r.height()));
                    if ui.button("Kırpmayı uygula").clicked() {
                        self.apply_crop(r);
                    }
                    if ui.button("Vazgeç").clicked() {
                        self.crop_rect = None;
                    }
                });
            }

            // ---- tuval ----
            let avail = ui.available_size();
            let (canvas_rect, resp) = ui.allocate_exact_size(avail, egui::Sense::click_and_drag());
            let painter = ui.painter_at(canvas_rect);
            painter.rect_filled(canvas_rect, 6.0, p.canvas_bg());
            let (iw, ih) = (self.img.width() as f32, self.img.height() as f32);
            if !self.zoom_init {
                self.zoom_init = true;
                let fit = ((canvas_rect.width() - 24.0) / iw).min((canvas_rect.height() - 24.0) / ih).min(1.0);
                self.zoom = fit.clamp(0.05, 4.0);
            }
            let mut zoom = self.zoom;
            let origin = canvas_rect.center() - Vec2::new(iw * zoom / 2.0, ih * zoom / 2.0) + self.pan;
            let zoom_c = zoom;
            let to_screen = move |pt: Pos2| origin + Vec2::new(pt.x * zoom_c, pt.y * zoom_c);
            let to_img = move |pt: Pos2| Pos2::new((pt.x - origin.x) / zoom_c, (pt.y - origin.y) / zoom_c);

            if let Some(t) = &self.tex {
                let img_rect = Rect::from_min_size(origin, Vec2::new(iw * zoom, ih * zoom));
                painter.image(t.id(), img_rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
            }

            // şekiller
            let draw_shape = |painter: &egui::Painter, s: &Shape| match s {
                Shape::Stroke { pts, color, width, .. } => {
                    let c = Color32::from_rgba_unmultiplied(color[0], color[1], color[2], color[3]);
                    let sp: Vec<Pos2> = pts.iter().map(|q| to_screen(*q)).collect();
                    painter.add(egui::Shape::line(sp, Stroke::new(*width * zoom_c, c)));
                }
                Shape::Rect { a, b, color, width, fill } => {
                    let r = Rect::from_two_pos(to_screen(*a), to_screen(*b));
                    if let Some(f) = fill {
                        painter.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(f[0], f[1], f[2], f[3]));
                    }
                    painter.rect_stroke(
                        r,
                        0.0,
                        Stroke::new(*width * zoom_c, Color32::from_rgb(color[0], color[1], color[2])),
                        egui::StrokeKind::Middle,
                    );
                }
                Shape::Ellipse { a, b, color, width } => {
                    let r = Rect::from_two_pos(to_screen(*a), to_screen(*b));
                    painter.add(egui::Shape::ellipse_stroke(
                        r.center(),
                        r.size() / 2.0,
                        Stroke::new(*width * zoom_c, Color32::from_rgb(color[0], color[1], color[2])),
                    ));
                }
                Shape::Arrow { a, b, color, width } => {
                    let (sa, sb) = (to_screen(*a), to_screen(*b));
                    let st = Stroke::new(*width * zoom_c, Color32::from_rgb(color[0], color[1], color[2]));
                    painter.line_segment([sa, sb], st);
                    let ang = (sb.y - sa.y).atan2(sb.x - sa.x);
                    let hl = (*width * 4.0).max(10.0) * zoom_c;
                    for da in [2.6_f32, -2.6_f32] {
                        let p = Pos2::new(sb.x + hl * (ang + da).cos(), sb.y + hl * (ang + da).sin());
                        painter.line_segment([sb, p], st);
                    }
                }
                Shape::Text { pos, text, color, size } => {
                    let sp = to_screen(*pos);
                    painter.text(
                        sp,
                        Align2::LEFT_TOP,
                        text,
                        FontId::proportional(size * zoom_c),
                        Color32::from_rgb(color[0], color[1], color[2]),
                    );
                }
            };
            for s in &self.shapes {
                draw_shape(&painter, s);
            }
            if let Some(s) = &self.drawing {
                draw_shape(&painter, s);
            }
            if let Some((a, b)) = self.crop_rect {
                let r = Rect::from_two_pos(to_screen(a), to_screen(b));
                painter.rect_stroke(r, 0.0, Stroke::new(2.0, p.accent()), egui::StrokeKind::Middle);
            }

            // etkileşim
            let ppp_hint = (iw * zoom, ih * zoom);
            let _ = ppp_hint;
            let zoom_delta = ctx.input(|i| i.zoom_delta());
            if resp.hovered() && (zoom_delta - 1.0).abs() > 0.001 {
                zoom = (zoom * zoom_delta).clamp(0.05, 8.0);
                self.zoom = zoom;
            }
            let ptr_img = resp.interact_pointer_pos().map(to_img);
            let pressed = resp.is_pointer_button_down_on() && ctx.input(|i| i.pointer.primary_pressed());
            let released = ctx.input(|i| i.pointer.primary_released());
            let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));

            if esc && !popup_open {
                if self.text_pos.is_some() {
                    self.text_pos = None;
                    self.text_buf.clear();
                } else if self.crop_rect.is_some() {
                    self.crop_rect = None;
                } else if self.close {
                    // zaten kapanıyor
                } else {
                    self.close = true;
                }
            }
            if pressed {
                if let Some(pt) = ptr_img {
                    match self.tool {
                        Tool::Text => {
                            self.text_pos = Some(pt);
                            self.text_buf.clear();
                        }
                        Tool::Crop => {
                            self.crop_rect = Some((pt, pt));
                        }
                        Tool::Pen | Tool::Highlighter => {
                            let col = if self.tool == Tool::Highlighter {
                                [255, 241, 0, 120]
                            } else {
                                self.color
                            };
                            let w = if self.tool == Tool::Highlighter { 18.0 } else { self.width };
                            self.drawing = Some(Shape::Stroke { pts: vec![pt], color: col, width: w, hl: self.tool == Tool::Highlighter });
                            self.down = true;
                        }
                        Tool::Rect | Tool::Redact | Tool::Ellipse | Tool::Arrow => {
                            self.drawing = Some(match self.tool {
                                Tool::Rect => Shape::Rect { a: pt, b: pt, color: self.color, width: self.width, fill: None },
                                Tool::Redact => Shape::Rect { a: pt, b: pt, color: [0, 0, 0, 255], width: 1.0, fill: Some([0, 0, 0, 255]) },
                                Tool::Ellipse => Shape::Ellipse { a: pt, b: pt, color: self.color, width: self.width },
                                _ => Shape::Arrow { a: pt, b: pt, color: self.color, width: self.width },
                            });
                            self.down = true;
                        }
                    }
                }
            } else if self.down {
                if let Some(pt) = ptr_img {
                    match (&mut self.drawing, self.tool) {
                        (Some(Shape::Stroke { pts, .. }), _) => pts.push(pt),
                        (Some(Shape::Rect { b, .. }), _) => *b = pt,
                        (Some(Shape::Ellipse { b, .. }), _) => *b = pt,
                        (Some(Shape::Arrow { b, .. }), _) => *b = pt,
                        _ => {}
                    }
                    if self.tool == Tool::Crop {
                        if let Some((_, b)) = &mut self.crop_rect {
                            *b = pt;
                        }
                    }
                }
            }
            if released && self.down {
                self.down = false;
                if let Some(s) = self.drawing.take() {
                    // çok küçük şekilleri atla
                    let keep = match &s {
                        Shape::Stroke { pts, .. } => pts.len() > 1,
                        Shape::Rect { a, b, .. } | Shape::Ellipse { a, b, .. } | Shape::Arrow { a, b, .. } => {
                            (a.x - b.x).abs() > 2.0 || (a.y - b.y).abs() > 2.0
                        }
                        _ => true,
                    };
                    if keep {
                        self.push_undo();
                        self.shapes.push(s);
                    }
                }
            }

            // kısayollar
            if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S)) {
                self.save(None);
            }
            if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::C)) {
                let _ = fileio::copy_image(&self.flatten());
                self.status = "Panoya kopyalandı".into();
            }
            if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Z)) {
                if ctx.input(|i| i.modifiers.shift) {
                    self.do_redo();
                } else {
                    self.do_undo();
                }
            }
            if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Y)) {
                self.do_redo();
            }
        });
        // ---- uygulama menüsü (başlık simgesi) ----
        if let Some(pos) = self.menu_pos {
            let mut act: Option<&'static str> = None;
            let scr = ctx.content_rect();
            let fit = crate::ui::menu_fit_width(
                &ctx,
                &["Sağa döndür", "Sola döndür", "Harici düzenleyicide aç", "Kaydedildiği klasörü aç", "Ayarlar"],
                220.0,
            );
            let pos = Pos2::new(pos.x.min((scr.right() - fit - 10.0).max(scr.left() + 4.0)), pos.y.min((scr.bottom() - 60.0).max(scr.top() + 4.0)));
            let area = egui::Area::new(egui::Id::unique("ea-ed-menu")).order(egui::Order::Foreground).fixed_pos(pos).show(&ctx, |ui| {
                crate::ui::menu_frame(ui, &p, |ui| {
                    let w = fit - 10.0;
                    if crate::ui::menu_item(ui, ic, &p, "Sağa döndür", Some("rotate"), false, true, w).clicked() {
                        act = Some("rot_r");
                    }
                    if crate::ui::menu_item(ui, ic, &p, "Sola döndür", Some("rotate_l"), false, true, w).clicked() {
                        act = Some("rot_l");
                    }
                    crate::ui::menu_sep(ui, &p, w);
                    let has_saved = self.saved_path.is_some();
                    if crate::ui::menu_item(ui, ic, &p, "Harici düzenleyicide aç", Some("external"), false, has_saved, w).clicked() {
                        act = Some("external");
                    }
                    if crate::ui::menu_item(ui, ic, &p, "Kaydedildiği klasörü aç", Some("folder"), false, true, w).clicked() {
                        act = Some("folder");
                    }
                    crate::ui::menu_sep(ui, &p, w);
                    if crate::ui::menu_item(ui, ic, &p, "Ayarlar", Some("settings"), false, true, w).clicked() {
                        act = Some("settings");
                    }
                });
            });
            let rect = area.response.rect;
            if let Some(a) = act {
                self.menu_pos = None;
                match a {
                    "rot_r" => self.rotate(true),
                    "rot_l" => self.rotate(false),
                    "external" => {
                        if let Some(sp) = &self.saved_path {
                            let _ = std::process::Command::new("xdg-open").arg(sp).spawn();
                        }
                    }
                    "folder" => {
                        let dir = self
                            .saved_path
                            .as_ref()
                            .and_then(|sp| std::path::Path::new(sp).parent().map(|d| d.to_path_buf()))
                            .unwrap_or_else(|| std::path::PathBuf::from(self.settings.snips_dir()));
                        let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
                    }
                    "settings" => self.want_settings = true,
                    _ => {}
                }
            } else {
                let pointer = ctx.input(|i| i.pointer.interact_pos()).unwrap_or(Pos2::ZERO);
                let fresh = ctx.cumulative_frame_nr() <= self.menu_frame;
                let clicked_out = !fresh && ctx.input(|i| i.pointer.any_click()) && !rect.contains(pointer);
                if clicked_out || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.menu_pos = None;
                }
            }
        }
        // ---- görselden arama menüsü ----
        if let Some(pos) = self.visual_pos {
            let engines: [(&str, &str, &str); 4] = [
                ("Google Lens", "lens", "https://lens.google.com/"),
                ("Yandex Görseller", "search", "https://yandex.ru/images/"),
                ("Bing Görseller", "search", "https://www.bing.com/images"),
                ("DuckDuckGo", "search", "https://duckduckgo.com/"),
            ];
            let mut chosen: Option<&str> = None;
            let scr = ctx.content_rect();
            let labels: Vec<&str> = engines.iter().map(|(l, _, _)| *l).collect();
            let fit = crate::ui::menu_fit_width(&ctx, &labels, 200.0);
            let vis_w = fit - 10.0;
            let pos = Pos2::new(pos.x.min((scr.right() - fit - 10.0).max(scr.left() + 4.0)), pos.y.min((scr.bottom() - 60.0).max(scr.top() + 4.0)));
            let area = egui::Area::new(egui::Id::unique("ea-ed-visual")).order(egui::Order::Foreground).fixed_pos(pos).show(&ctx, |ui| {
                crate::ui::menu_frame(ui, &p, |ui| {
                    for (label, icon, url) in engines {
                        if crate::ui::menu_item(ui, ic, &p, label, Some(icon), false, true, vis_w).clicked() {
                            chosen = Some(url);
                        }
                    }
                });
            });
            let rect = area.response.rect;
            if let Some(url) = chosen {
                self.visual_pos = None;
                match fileio::copy_image(&self.flatten()) {
                    Ok(()) => self.status = format!("Görüntü panoda — {url} açılıyor (Ctrl+V ile de yükleyebilirsiniz)"),
                    Err(e) => self.status = format!("Pano hatası: {e}"),
                }
                let _ = std::process::Command::new("xdg-open").arg(url).spawn();
            } else {
                let pointer = ctx.input(|i| i.pointer.interact_pos()).unwrap_or(Pos2::ZERO);
                let fresh = ctx.cumulative_frame_nr() <= self.visual_frame;
                let clicked_out = !fresh && ctx.input(|i| i.pointer.any_click()) && !rect.contains(pointer);
                if clicked_out || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.visual_pos = None;
                }
            }
        }
        self.close
    }

    fn apply_crop(&mut self, r: Rect) {
        let x0 = r.min.x.floor().clamp(0.0, self.img.width() as f32 - 1.0) as u32;
        let y0 = r.min.y.floor().clamp(0.0, self.img.height() as f32 - 1.0) as u32;
        let x1 = r.max.x.ceil().clamp(1.0, self.img.width() as f32) as u32;
        let y1 = r.max.y.ceil().clamp(1.0, self.img.height() as f32) as u32;
        if x1 <= x0 + 1 || y1 <= y0 + 1 {
            self.crop_rect = None;
            return;
        }
        self.push_undo();
        self.img = image::imageops::crop_imm(&self.img, x0, y0, x1 - x0, y1 - y0).to_image();
        for s in &mut self.shapes {
            shift_shape(s, -(x0 as f32), -(y0 as f32));
        }
        self.shapes.retain(|s| {
            let (a, b, c, d) = shape_bbox(s);
            c > 0.0 && d > 0.0 && a < (x1 - x0) as f32 && b < (y1 - y0) as f32
        });
        self.crop_rect = None;
        self.tex = None;
        self.zoom_init = false;
        self.pan = Vec2::ZERO;
    }
}

pub fn tex_from_image(ctx: &egui::Context, img: &RgbaImage) -> egui::TextureHandle {
    let [w, h] = [img.width() as usize, img.height() as usize];
    let mut px = Vec::with_capacity(w * h);
    for p in img.pixels() {
        px.push(Color32::from_rgba_unmultiplied(p.0[0], p.0[1], p.0[2], p.0[3]));
    }
    ctx.load_texture(
        "editor-img",
        egui::ColorImage::new([w, h], px),
        egui::TextureOptions::LINEAR,
    )
}

/// Görüntüyü verilen konumda gösteren küçük yardımcı (video sonuç/önizleme penceresi için).
#[allow(dead_code)]
pub fn draw_static_image(ui: &mut egui::Ui, tex: &egui::TextureHandle, max: Vec2) -> Rect {
    let size = Vec2::new(tex.resolution()[0] as f32, tex.resolution()[1] as f32);
    let scale = (max.x / size.x).min(max.y / size.y).min(1.0);
    let out = Vec2::new(size.x * scale, size.y * scale);
    let (r, _) = ui.allocate_exact_size(out, egui::Sense::hover());
    ui.painter().image(tex.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
    r
}

#[allow(dead_code)]
pub fn blank_img(w: u32, h: u32) -> RgbaImage {
    RgbaImage::from_pixel(w, h, Rgba([32, 32, 32, 255]))
}
