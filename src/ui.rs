//! Arayüz altyapısı: SVG ikon önbelleği (resvg) + Python sürümünün QSS'i ile aynı
//! görünümde düğme / araç düğmesi / açılır liste / onay kutusu / menü / yazı alanı.

use crate::icons;
use crate::theme::{self, Palette};
use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Vec2};
use std::collections::HashMap;
use std::sync::Arc;

// --------------------------------------------------------------------------- yazı tipleri

pub fn font(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

/// Sistemdeki Inter (Python sürümünün de kullandığı yazı tipi) + kalın aile.
pub fn install_fonts(ctx: &egui::Context) {
    let home = crate::config::home_dir();
    let inter = [
        home.join(".local/share/fonts/inter/Inter-Variable.ttf"),
        "/usr/share/fonts/truetype/inter/Inter-Variable.ttf".into(),
        "/usr/share/fonts/inter/Inter-Variable.ttf".into(),
    ]
    .into_iter()
    .find(|p| p.exists());
    let bold_c = [
        "/usr/share/fonts/truetype/ubuntu/Ubuntu-B.ttf".to_string(),
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf".to_string(),
    ]
    .into_iter()
    .find(|p| std::path::Path::new(p).exists());
    let fallback = [
        "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf".to_string(),
        "/usr/share/fonts/truetype/cantarell/Cantarell-Regular.ttf".to_string(),
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf".to_string(),
    ]
    .into_iter()
    .find(|p| std::path::Path::new(p).exists());

    let mut fonts = egui::FontDefinitions::default();
    if let Some(p) = inter.or_else(|| fallback.clone().map(std::path::PathBuf::from)) {
        if let Ok(bytes) = std::fs::read(&p) {
            fonts.font_data.insert("inter".into(), Arc::new(egui::FontData::from_owned(bytes)));
            fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "inter".into());
        }
    }
    if let Some(p) = bold_c.or(fallback) {
        if let Ok(bytes) = std::fs::read(&p) {
            fonts.font_data.insert("bold".into(), Arc::new(egui::FontData::from_owned(bytes)));
            fonts
                .families
                .insert(FontFamily::Name("bold".into()), vec!["bold".into(), "inter".into()]);
        }
    }
    // İkonik glifler için (müzik, klasör vb.) egui'nin varsayılan emoji ailesi korunur.
    ctx.set_fonts(fonts);
}

// --------------------------------------------------------------------------- ikonlar

fn render_svg(svg: &str, px: u32) -> Option<egui::ColorImage> {
    let opt = resvg::usvg::Options::default();
    let tree = resvg::usvg::Tree::from_str(svg, &opt, &resvg::usvg::Resolvers::default()).ok()?;
    let ts = tree.size();
    let w = ts.width().max(1.0);
    let scale = px as f32 / w;
    let mut pm = resvg::tiny_skia::Pixmap::new(px, px)?;
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut pm.as_mut());
    let pixels: Vec<Color32> = pm
        .pixels()
        .iter()
        .map(|q| Color32::from_rgba_premultiplied(q.red(), q.green(), q.blue(), q.alpha()))
        .collect();
    Some(egui::ColorImage::new([px as usize, px as usize], pixels))
}

#[derive(Default)]
pub struct Icons {
    cache: HashMap<(String, String, u32), TextureHandle>,
    app: Option<TextureHandle>,
    thumbs: HashMap<String, TextureHandle>,
}

impl Icons {
    pub fn new() -> Self {
        Self::default()
    }

    fn phys(&self, ctx: &egui::Context, px: f32) -> u32 {
        let ppp = ctx.pixels_per_point().max(1.0);
        (px * ppp).round().max(8.0) as u32
    }

    pub fn icon(&mut self, ctx: &egui::Context, name: &str, color: Color32, px: f32) -> TextureHandle {
        let phys = self.phys(ctx, px);
        let hex = format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b());
        let key = (name.to_string(), hex.clone(), phys);
        if let Some(t) = self.cache.get(&key) {
            return t.clone();
        }
        let svg = icons::svg(name, &hex, 1.9);
        let tex = match render_svg(&svg, phys) {
            Some(img) => ctx.load_texture(format!("ic-{name}-{phys}"), img, TextureOptions::LINEAR),
            None => ctx.load_texture("ic-fallback", egui::ColorImage::example(), TextureOptions::LINEAR),
        };
        self.cache.insert(key, tex.clone());
        tex
    }

    /// Uygulama simgesi (gradyanlı SVG).
    pub fn app_icon(&mut self, ctx: &egui::Context, px: f32) -> TextureHandle {
        let phys = self.phys(ctx, px);
        if let Some(t) = &self.app {
            if t.resolution()[0] == phys as usize {
                return t.clone();
            }
        }
        let tex = match render_svg(icons::APP_SVG, phys) {
            Some(img) => ctx.load_texture("app-icon", img, TextureOptions::LINEAR),
            None => ctx.load_texture("app-icon", egui::ColorImage::example(), TextureOptions::LINEAR),
        };
        self.app = Some(tex.clone());
        tex
    }

    /// Diskten küçük resim (önce `max_w x max_h` sınırına küçültülür; 2x ölçek).
    pub fn thumb(&mut self, ctx: &egui::Context, path: &str, max_w: u32, max_h: u32) -> Option<TextureHandle> {
        let key = path.to_string();
        if let Some(t) = self.thumbs.get(&key) {
            return Some(t.clone());
        }
        let bytes = std::fs::read(path).ok()?;
        let im = image::load_from_memory(&bytes).ok()?;
        let (tw, th) = (max_w * 2, max_h * 2);
        let small = im.thumbnail(tw, th).to_rgba8();
        let pixels: Vec<Color32> = small
            .pixels()
            .map(|q| Color32::from_rgba_premultiplied(q.0[0], q.0[1], q.0[2], q.0[3]))
            .collect();
        let img = egui::ColorImage::new([small.width() as usize, small.height() as usize], pixels);
        let tex = ctx.load_texture(format!("thumb-{}", self.thumbs.len()), img, TextureOptions::LINEAR);
        self.thumbs.insert(key, tex.clone());
        Some(tex)
    }

    /// Bir dosya listeden çıkınca önbelleği tazele (silinenler düşer).
    pub fn keep_thumbs(&mut self, paths: &[String]) {
        self.thumbs.retain(|k, _| paths.iter().any(|p| p == k));
    }
}

/// Pencere simgesi (dock/taskbar için düz RGBA).
pub fn app_icon_data(px: u32) -> Option<egui::IconData> {
    let img = render_svg(icons::APP_SVG, px)?;
    let mut rgba = Vec::with_capacity((px * px * 4) as usize);
    for c in img.pixels().iter() {
        let a = c.a();
        if a == 0 {
            rgba.extend_from_slice(&[0, 0, 0, 0]);
        } else {
            let f = 255.0 / a as f32;
            rgba.extend_from_slice(&[
                (c.r() as f32 * f).min(255.0) as u8,
                (c.g() as f32 * f).min(255.0) as u8,
                (c.b() as f32 * f).min(255.0) as u8,
                a,
            ]);
        }
    }
    Some(egui::IconData { rgba, width: px, height: px })
}

/// Uygulama simgesini PNG olarak yazar (kurulum / .desktop için).
/// Uygulama simgesini düz (premultiplied olmayan) RGBA baytları olarak döndürür.
pub fn app_icon_rgba(px: u32) -> Option<Vec<u8>> {
    let img = render_svg(icons::APP_SVG, px)?;
    let mut out = Vec::with_capacity((px * px * 4) as usize);
    for c in img.pixels() {
        let a = c.a();
        let (r, g, b) = if a == 0 {
            (0, 0, 0)
        } else {
            let f = 255.0 / a as f32;
            ((c.r() as f32 * f).min(255.0) as u8, (c.g() as f32 * f).min(255.0) as u8, (c.b() as f32 * f).min(255.0) as u8)
        };
        out.extend_from_slice(&[r, g, b, a]);
    }
    Some(out)
}

pub fn app_icon_png(px: u32, path: &std::path::Path) -> Result<(), String> {
    let img = render_svg(icons::APP_SVG, px).ok_or_else(|| "simge çizilemedi".to_string())?;
    let mut buf = image::RgbaImage::new(px, px);
    for (i, c) in img.pixels().iter().enumerate() {
        let a = c.a();
        let (r, g, b) = if a == 0 {
            (0, 0, 0)
        } else {
            let f = 255.0 / a as f32;
            ((c.r() as f32 * f).min(255.0) as u8, (c.g() as f32 * f).min(255.0) as u8, (c.b() as f32 * f).min(255.0) as u8)
        };
        let x = (i as u32) % px;
        let y = (i as u32) / px;
        buf.put_pixel(x, y, image::Rgba([r, g, b, a]));
    }
    buf.save(path).map_err(|e| e.to_string())
}

// --------------------------------------------------------------------------- ölçü / biçim

pub const BTN_H: f32 = 34.0;

pub fn elide_middle(ctx: &egui::Context, text: &str, f: FontId, max_w: f32) -> String {
    let width = |s: &str| ctx.fonts_mut(|fm| fm.layout_no_wrap(s.to_string(), f.clone(), Color32::WHITE).size().x);
    if width(text) <= max_w {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut keep = chars.len();
    while keep > 4 {
        keep -= 1;
        let left = keep / 2 + keep % 2;
        let right = keep - left;
        let cand: String = chars[..left].iter().collect::<String>() + "…" + &chars[chars.len() - right..].iter().collect::<String>();
        if width(&cand) <= max_w {
            return cand;
        }
    }
    "…".into()
}

// --------------------------------------------------------------------------- düğmeler

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Normal,
    Accent,
    Flat,
}

#[derive(Clone, Copy, Default)]
pub struct BtnState {
    pub checked: bool,
    pub enabled: bool,
}

impl BtnState {
    pub fn on() -> Self {
        Self { checked: false, enabled: true }
    }
    pub fn checked(c: bool) -> Self {
        Self { checked: c, enabled: true }
    }
    pub fn disabled() -> Self {
        Self { checked: false, enabled: false }
    }
}

/// `QPushButton`: ikon (18) + metin, yükseklik 34, köşe 6.
pub fn button(ui: &mut egui::Ui, ic: &mut Icons, p: &Palette, icon: Option<&str>, text: &str, kind: Kind, st: BtnState) -> egui::Response {
    let ctx = ui.ctx().clone();
    let text_col = if !st.enabled {
        p.disabled()
    } else if kind == Kind::Accent {
        p.accent_text()
    } else {
        p.text()
    };
    let icon_col = if !st.enabled {
        p.disabled()
    } else if kind == Kind::Accent {
        p.accent_text()
    } else {
        p.icon()
    };
    let has_icon = icon.is_some();
    let icon_sz = if has_icon { 18.0 } else { 0.0 };
    let galley = ctx.fonts_mut(|f| {
        f.layout_no_wrap(text.to_string(), if kind == Kind::Accent { font(13.5) } else { font(13.0) }, text_col)
    });
    let gap = if has_icon && !text.is_empty() { 6.0 } else { 0.0 };
    let w = 24.0 + icon_sz + gap + galley.size().x;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w.max(BTN_H), BTN_H), if st.enabled { Sense::click() } else { Sense::hover() });
    let hovered = resp.hovered() && st.enabled;
    let down = resp.is_pointer_button_down_on() && st.enabled;
    let (fill, stroke_c) = match kind {
        Kind::Accent => (
            if !st.enabled { p.disabled_bg() } else if down { p.accent_pressed() } else if hovered { p.accent_pressed() } else { p.accent() },
            if st.enabled { p.accent() } else { p.border() },
        ),
        Kind::Flat => {
            let bg = if st.checked { p.surface3() } else if down { p.pressed() } else if hovered { p.hover() } else { Color32::TRANSPARENT };
            let bd = if st.checked { p.border_strong() } else { Color32::TRANSPARENT };
            (bg, bd)
        }
        Kind::Normal => {
            if !st.enabled {
                (p.disabled_bg(), p.border())
            } else if down {
                (p.pressed(), p.border_strong())
            } else if hovered {
                (p.surface3(), p.border_strong())
            } else {
                (p.surface2(), p.border())
            }
        }
    };
    let painter = ui.painter().clone();
    painter.rect(rect, CornerRadius::same(6), fill, Stroke::new(1.0, stroke_c), StrokeKind::Inside);
    let mut x = rect.left() + (rect.width() - (icon_sz + gap + galley.size().x)) / 2.0;
    if let Some(name) = icon {
        let it = ic.icon(&ctx, name, icon_col, icon_sz);
        let ir = Rect::from_center_size(Pos2::new(x + icon_sz / 2.0, rect.center().y), Vec2::splat(icon_sz));
        painter.image(it.id(), ir, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        x += icon_sz + gap;
    }
    let ty = rect.center().y - galley.size().y / 2.0;
    painter.galley(Pos2::new(x, ty), galley, text_col);
    resp
}

/// `QToolButton`: yalnız ikon; yuvarlatılmış kutu; seçiliyken çerçeveli zemin.
pub fn tool_button(ui: &mut egui::Ui, ic: &mut Icons, p: &Palette, icon: &str, size: f32, tip: &str, st: BtnState) -> egui::Response {
    let ctx = ui.ctx().clone();
    let side = size + 12.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(side), if st.enabled { Sense::click() } else { Sense::hover() });
    let hovered = resp.hovered() && st.enabled;
    let down = resp.is_pointer_button_down_on() && st.enabled;
    let fill = if !st.enabled {
        Color32::TRANSPARENT
    } else if st.checked {
        p.surface3()
    } else if down {
        p.pressed()
    } else if hovered {
        p.hover()
    } else {
        Color32::TRANSPARENT
    };
    let bd = if st.checked && st.enabled { p.border_strong() } else { Color32::TRANSPARENT };
    let painter = ui.painter().clone();
    painter.rect(rect, CornerRadius::same(6), fill, Stroke::new(1.0, bd), StrokeKind::Inside);
    let col = if st.enabled { p.icon() } else { p.disabled() };
    let t = ic.icon(&ctx, icon, col, size);
    let ir = Rect::from_center_size(rect.center(), Vec2::splat(size));
    painter.image(t.id(), ir, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
    if tip.is_empty() {
        resp
    } else {
        resp.on_hover_text(tip)
    }
}

/// `QFrame[VLine]`: 1×22 ayırıcı.
pub fn vline(ui: &mut egui::Ui, p: &Palette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(1.0, 22.0), Sense::hover());
    ui.painter().rect_filled(rect, 0, p.border());
}

/// Yatay ayırıcı çizgi (`QFrame[hline]`).
pub fn hline(ui: &mut egui::Ui, p: &Palette) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0, p.border());
}

/// Kart / çubuk zemini (`QFrame[bar|card]`): surface + kenarlık + 10 köşe.
pub fn card<R>(ui: &mut egui::Ui, p: &Palette, margin: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .fill(p.surface())
        .stroke(Stroke::new(1.0, p.border()))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::same(margin as i8))
        .show(ui, |ui| add(ui))
        .inner
}

/// `QComboBox`: solda 18px ikon, metin, sağda ok; genişlik sabit, yükseklik 32.
pub fn combo(ui: &mut egui::Ui, ic: &mut Icons, p: &Palette, icon: Option<&str>, text: &str, width: f32, open: bool, st: BtnState) -> egui::Response {
    let ctx = ui.ctx().clone();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 32.0), if st.enabled { Sense::click() } else { Sense::hover() });
    let hovered = resp.hovered() && st.enabled;
    let fill = if !st.enabled {
        Color32::TRANSPARENT
    } else if open {
        p.surface3()
    } else if hovered {
        p.hover()
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter().clone();
    painter.rect_filled(rect, CornerRadius::same(6), fill);
    let col = if st.enabled { p.text() } else { p.disabled() };
    let mut x = rect.left() + 10.0;
    if let Some(name) = icon {
        let t = ic.icon(&ctx, name, if st.enabled { p.icon() } else { p.disabled() }, 18.0);
        let ir = Rect::from_center_size(Pos2::new(x + 9.0, rect.center().y), Vec2::splat(18.0));
        painter.image(t.id(), ir, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        x += 18.0 + 6.0;
    }
    let avail = rect.right() - 24.0 - x;
    let shown = elide_middle(&ctx, text, font(13.0), avail);
    let g = ctx.fonts_mut(|f| f.layout_no_wrap(shown, font(13.0), col));
    let ty = rect.center().y - g.size().y / 2.0;
    painter.galley(Pos2::new(x, ty), g, col);
    // aşağı ok
    let ax = rect.right() - 15.0;
    let ay = rect.center().y;
    let sc = Stroke::new(1.6, if st.enabled { p.icon() } else { p.disabled() });
    painter.line_segment([Pos2::new(ax - 4.0, ay - 2.0), Pos2::new(ax, ay + 2.5)], sc);
    painter.line_segment([Pos2::new(ax, ay + 2.5), Pos2::new(ax + 4.0, ay - 2.0)], sc);
    resp
}

/// Açılır liste / menü satırı (28px, hover surface3). Metin satır dışına taşmaz:
/// sığmazsa ortadan kısaltılır ve satır dikdörtgenine kırpılır.
pub fn menu_item(ui: &mut egui::Ui, ic: &mut Icons, p: &Palette, label: &str, icon: Option<&str>, checked: bool, enabled: bool, width: f32) -> egui::Response {
    let ctx = ui.ctx().clone();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 28.0), if enabled { Sense::click() } else { Sense::hover() });
    let hovered = resp.hovered() && enabled;
    let fill = if hovered { p.surface3() } else { Color32::TRANSPARENT };
    let painter = ui.painter().clone();
    painter.rect_filled(rect.shrink2(Vec2::new(0.0, 0.0)), CornerRadius::same(4), fill);
    let col = if enabled { p.text() } else { p.text3() };
    let mut x = rect.left() + 10.0;
    if checked {
        let t = ic.icon(&ctx, "check", p.accent(), 14.0);
        let ir = Rect::from_center_size(Pos2::new(x + 9.0, rect.center().y), Vec2::splat(14.0));
        painter.image(t.id(), ir, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
    }
    x += 20.0;
    if let Some(name) = icon {
        let t = ic.icon(&ctx, name, if enabled { p.icon() } else { p.text3() }, 16.0);
        let ir = Rect::from_center_size(Pos2::new(x + 8.0, rect.center().y), Vec2::splat(16.0));
        painter.image(t.id(), ir, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
    }
    x += 24.0;
    let max_w = (rect.right() - 8.0 - x).max(8.0);
    let shown = elide_middle(&ctx, label, font(13.0), max_w);
    let g = ctx.fonts_mut(|f| f.layout_no_wrap(shown, font(13.0), col));
    let ty = rect.center().y - g.size().y / 2.0;
    let clipped = painter.with_clip_rect(rect.intersect(ui.clip_rect()));
    clipped.galley(Pos2::new(x, ty), g, col);
    resp
}

pub fn menu_sep(ui: &mut egui::Ui, p: &Palette, width: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 1.0), Sense::hover());
    ui.painter().rect_filled(Rect::from_min_max(rect.min + Vec2::new(8.0, 0.0), rect.max - Vec2::new(8.0, 0.0)), 0, p.border());
    ui.add_space(4.0);
}

/// Menü çerçevesi (surface, kenarlık, 8 köşe, 4 iç boşluk).
pub fn menu_frame(ui: &mut egui::Ui, p: &Palette, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(p.surface())
        .stroke(Stroke::new(1.0, p.border()))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::same(4))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(0.0, 2.0);
            add(ui);
        });
}

/// Menü çerçevesinin gereken genişliği: menüdeki TÜM etiketler kısaltmadan sığsın.
/// (sol 10 + onay sütunu 20 + ikon sütunu 24 + metin + sağ 8) + çerçeve payı 10.
pub fn menu_fit_width(ctx: &egui::Context, labels: &[&str], min_w: f32) -> f32 {
    let mut tw: f32 = 0.0;
    for l in labels {
        let t = ctx.fonts_mut(|f| f.layout_no_wrap((*l).to_string(), font(13.0), Color32::WHITE)).size().x;
        tw = tw.max(t);
    }
    (tw + 10.0 + 20.0 + 24.0 + 8.0 + 10.0).max(min_w).ceil()
}

/// Kenar tutamak payı (piksel): bu bant içindeki işaretçi pencereyi o kenardan boyutlandırır.
pub const EDGE: f32 = 7.0;

/// İşaretçi `rect` kenar bandında mı? (başlık çubuğu sürüklemesini bastırmak için de kullanılır.)
pub fn in_resize_zone(rect: Rect, pos: Pos2) -> bool {
    rect.contains(pos)
        && (pos.x - rect.left() < EDGE
            || rect.right() - pos.x < EDGE
            || pos.y - rect.top() < EDGE
            || rect.bottom() - pos.y < EDGE)
}

/// Dekorasyonsuz pencereler için dört kenar + dört köşe boyutlandırma:
/// imleç hangi yöndeyse o yönün imleci gösterilir ve basınca o yöne `BeginResize` gider.
pub fn edge_resize(ctx: &egui::Context, rect: Rect) {
    if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
        return;
    }
    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else { return };
    if !rect.contains(pos) {
        return;
    }
    let left = pos.x - rect.left() < EDGE;
    let right = rect.right() - pos.x < EDGE;
    let top = pos.y - rect.top() < EDGE;
    let bottom = rect.bottom() - pos.y < EDGE;
    if !(left || right || top || bottom) {
        return;
    }
    use egui::viewport::ResizeDirection as D;
    let (dir, cursor) = match (left, right, top, bottom) {
        (true, _, true, _) => (D::NorthWest, egui::CursorIcon::ResizeNwSe),
        (_, true, true, _) => (D::NorthEast, egui::CursorIcon::ResizeNeSw),
        (true, _, _, true) => (D::SouthWest, egui::CursorIcon::ResizeNeSw),
        (_, true, _, true) => (D::SouthEast, egui::CursorIcon::ResizeNwSe),
        (true, _, _, _) => (D::West, egui::CursorIcon::ResizeHorizontal),
        (_, true, _, _) => (D::East, egui::CursorIcon::ResizeHorizontal),
        (_, _, true, _) => (D::North, egui::CursorIcon::ResizeVertical),
        _ => (D::South, egui::CursorIcon::ResizeVertical),
    };
    ctx.set_cursor_icon(cursor);
    let pressed = ctx.input(|i| i.pointer.any_pressed() && i.pointer.primary_down());
    if pressed {
        if std::env::var("EA_RS_DEBUG_EDGE").is_ok() {
            let vi = ctx.input(|i| i.viewport().clone());
            crate::log::log_event(&format!("edge.press pos={:?} dir={:?} rect={:?} inner={:?}", pos, dir, rect, vi.inner_rect));
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
    }
}

/// `QCheckBox`: 18px kutu + etiket.
pub fn checkbox(ui: &mut egui::Ui, ic: &mut Icons, p: &Palette, label: &str, checked: bool) -> egui::Response {
    let ctx = ui.ctx().clone();
    let g = ctx.fonts_mut(|f| f.layout_no_wrap(label.to_string(), font(13.0), p.text()));
    let w = 18.0 + 8.0 + g.size().x;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 22.0), Sense::click());
    let painter = ui.painter().clone();
    let box_r = Rect::from_min_size(Pos2::new(rect.left(), rect.center().y - 9.0), Vec2::splat(18.0));
    if checked {
        painter.rect(box_r, CornerRadius::same(4), p.accent(), Stroke::new(1.0, p.accent()), StrokeKind::Inside);
        let t = ic.icon(&ctx, "check", p.accent_text(), 12.0);
        painter.image(t.id(), box_r.shrink(3.0), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
    } else {
        painter.rect(box_r, CornerRadius::same(4), p.input(), Stroke::new(1.0, p.border_strong()), StrokeKind::Inside);
    }
    let ty = rect.center().y - g.size().y / 2.0;
    painter.galley(Pos2::new(box_r.right() + 8.0, ty), g, p.text());
    resp
}

/// Yazı alanı (`QLineEdit`): input zemini, kenarlık, 6 köşe, 6×8 iç boşluk.
pub fn text_field(ui: &mut egui::Ui, p: &Palette, value: &mut String, width: f32, hint: &str) -> egui::Response {
    let resp = egui::Frame::new()
        .fill(p.input())
        .stroke(Stroke::new(1.0, p.border()))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(value)
                    .frame(egui::Frame::NONE)
                    .margin(egui::Margin::ZERO)
                    .font(font(13.0))
                    .text_color(p.text())
                    .desired_width(width)
                    .hint_text(egui::RichText::new(hint).color(p.text3()).size(13.0)),
            )
        })
        .inner;
    resp
}

/// Kart içi başlık satırı (`head`).
pub fn head(ui: &mut egui::Ui, p: &Palette, size: f32, text: &str) {
    ui.label(egui::RichText::new(text).font(bold(size)).color(p.text()));
}

pub fn dim_label(ui: &mut egui::Ui, p: &Palette, text: &str) {
    ui.label(egui::RichText::new(text).font(font(12.0)).color(p.text3()));
}

/// Renkli ikon+metin düğmesi olmadan sade tıklanabilir bağlantı görünümü.
pub fn tooltip_color(p: &Palette) -> Color32 {
    theme::color(p.text)
}

#[allow(dead_code)]
pub fn accent_alpha(p: &Palette, a: u8) -> Color32 {
    theme::color_alpha(p.accent, a)
}

#[cfg(test)]
mod resize_tests {
    use super::*;

    #[test]
    fn edge_zones_map_to_directions() {
        let r = Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0));
        assert!(in_resize_zone(r, Pos2::new(2.0, 150.0)));
        assert!(in_resize_zone(r, Pos2::new(398.0, 150.0)));
        assert!(in_resize_zone(r, Pos2::new(200.0, 2.0)));
        assert!(in_resize_zone(r, Pos2::new(200.0, 298.0)));
        assert!(in_resize_zone(r, Pos2::new(2.0, 2.0)));
        assert!(!in_resize_zone(r, Pos2::new(200.0, 150.0)));
        assert!(!in_resize_zone(r, Pos2::new(-5.0, 150.0)));
    }

    /// Kenara basınca egui o yöne BeginResize gönderir (pencere boyutlandırma).
    #[test]
    fn pressing_edge_sends_begin_resize() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0));
        let mut run = |events: Vec<egui::Event>, t: f64| -> egui::FullOutput {
            let ri = egui::RawInput { screen_rect: Some(screen), time: Some(t), events, ..Default::default() };
            let mut out = ctx.run_ui(ri, |ui| {
                edge_resize(ui.ctx(), screen);
            });
            out.textures_delta.clear();
            out
        };
        run(vec![egui::Event::PointerMoved(Pos2::new(399.0, 150.0))], 0.0);
        let out = run(
            vec![egui::Event::PointerButton {
                pos: Pos2::new(399.0, 150.0),
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
            0.02,
        );
        let mut found: Option<String> = None;
        for v in out.viewport_output.values() {
            for c in &v.commands {
                if let egui::ViewportCommand::BeginResize(d) = c {
                    found = Some(format!("{d:?}"));
                }
            }
        }
        assert_eq!(found.as_deref(), Some("East"), "sağ kenar Doğu yönünde boyutlandırma istemeli");
    }
}


#[cfg(test)]
mod width_tests {
    use super::*;

    #[test]
    fn menu_width_fits_every_label() {
        // Menü genişliği etiketlerin tamamını kısaltmadan göstermeli:
        // öğe genişliği (w-10) >= metin + sol 10 + onay 20 + ikon 24 + sağ 8
        let ctx = egui::Context::default();
        let labels = ["Dikdörtgen bölge seç ve kaydet", "Pencere seç ve kaydet", "Tam ekranı kaydet", "‹ Geri"];
        let w = menu_fit_width(&ctx, &labels, 210.0);
        for l in labels {
            let tw = ctx.fonts_mut(|f| f.layout_no_wrap(l.to_string(), font(13.0), Color32::WHITE)).size().x;
            assert!(tw + 10.0 + 20.0 + 24.0 + 8.0 <= w - 10.0 + 0.01, "{l}: metin {tw} sığmıyor (genişlik {w})");
        }
        // dar menüde (eski 210) uzun etiket kesilirdi
        let tw_long = ctx.fonts_mut(|f| f.layout_no_wrap("Dikdörtgen bölge seç ve kaydet".to_string(), font(13.0), Color32::WHITE)).size().x;
        assert!(tw_long + 62.0 > 200.0, "test etiketi eski 210 px'e sığmamalı");
    }
}
