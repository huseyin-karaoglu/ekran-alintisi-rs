//! Ana pencere: mod seçimi, gecikme, mükemmel ekran görüntüsü, son alıntılar.
//! (Rust sürümü — ilk iskelet: çerçevesiz Fluent pencere, "Yeni" menüsü, mod/gecikme seçimi.)

use crate::config::{MODE_ORDER, Settings, mode_label};
use crate::theme::{self, Palette};
use eframe::egui::{self, Color32, CornerRadius, RichText, Stroke};

pub struct HomeApp {
    pub settings: Settings,
    pub palette: Palette,
    pub new_menu_open: bool,
    pub status: String,
    first_frame: bool,
    /// EA_RS_SHOT=<dosya.png> ise 3. kareden sonra pencerenin kendi görüntüsünü kaydedip kapanır (doğrulama).
    shot_path: Option<String>,
    frames: u32,
    shot_requested: bool,
}

impl HomeApp {
    pub fn new(cc: &eframe::CreationContext<'_>, settings: Settings) -> Self {
        install_fonts(&cc.egui_ctx);
        let palette = theme::resolve(&settings.get_str("theme"));
        theme::apply_style(&cc.egui_ctx, &palette);
        Self {
            settings,
            palette,
            new_menu_open: false,
            status: "Hazır".into(),
            first_frame: true,
            shot_path: std::env::var("EA_RS_SHOT").ok(),
            frames: 0,
            shot_requested: false,
        }
    }

    fn title_bar(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let p = self.palette;
        ui.horizontal(|ui| {
            // sürükleme alanı + uygulama simgesi + ad
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::click_and_drag());
            ui.painter().rect_filled(rect, CornerRadius::same(6), p.accent());
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "▣",
                egui::FontId::proportional(15.0),
                p.accent_text(),
            );
            if resp.drag_started() {
                ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
            let title = ui.label(RichText::new("Ekran Alıntısı").size(14.0).strong().color(p.text()));
            if title.interact(egui::Sense::drag()).drag_started() {
                ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("✕").on_hover_text("Kapat").clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                if ui.button("—").on_hover_text("Simge durumuna küçült").clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
                if ui.button("⚙ Ayarlar").clicked() {
                    self.status = "Ayarlar penceresi henüz taşınmadı".into();
                }
            });
        });
    }

    fn new_button(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let p = self.palette;
        let btn = egui::Button::new(RichText::new("Yeni  ▾").size(14.0).strong().color(p.accent_text()))
            .fill(p.accent())
            .corner_radius(CornerRadius::same(6));
        if ui.add(btn).on_hover_text("Yeni yakalama (menü)").clicked() {
            self.new_menu_open = !self.new_menu_open;
        }
        if self.new_menu_open {
            let mut clicked: Option<&'static str> = None;
            let mut open = true;
            egui::Window::new("yeni_menu")
                .title_bar(false)
                .resizable(false)
                .collapsible(false)
                .fixed_size([220.0, 0.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.set_min_width(220.0);
                    for (label, action) in [
                        ("Dikdörtgen alıntı", "rect"),
                        ("Serbest biçimli alıntı", "freeform"),
                        ("Pencere alıntısı", "window"),
                        ("Tam ekran alıntısı", "full"),
                        ("Renk seçici", "color"),
                    ] {
                        if ui.add(egui::Button::new(label).frame(false)).clicked() {
                            clicked = Some(action);
                        }
                    }
                    ui.separator();
                    for (label, action) in [
                        ("Ekran kaydı · Dikdörtgen bölge", "video:rect"),
                        ("Ekran kaydı · Tam ekran", "video:full"),
                    ] {
                        if ui.add(egui::Button::new(label).frame(false)).clicked() {
                            clicked = Some(action);
                        }
                    }
                });
            if !open {
                self.new_menu_open = false;
            }
            if let Some(action) = clicked {
                self.new_menu_open = false;
                self.start(action);
            }
        }
    }

    fn start(&mut self, action: &str) {
        if action == "color" {
            self.status = "Renk seçici (canlı kod göstergesi) henüz taşınmadı".into();
        } else if let Some(mode) = action.strip_prefix("video:") {
            self.status = format!("Ekran kaydı ({}) henüz taşınmadı", mode_label(mode));
        } else {
            self.status = format!("{} yakalama henüz taşınmadı", mode_label(action));
        }
    }

    fn mode_row(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let cur = self.settings.get_str("mode");
        ui.horizontal_wrapped(|ui| {
            for m in MODE_ORDER {
                let selected = cur == m;
                let btn = egui::Button::new(
                    RichText::new(mode_label(m)).color(if selected { p.accent_text() } else { p.text() }),
                )
                .fill(if selected { p.accent() } else { p.surface2() })
                .stroke(Stroke::new(1.0, if selected { p.accent() } else { p.border() }))
                .corner_radius(CornerRadius::same(6));
                if ui.add(btn).clicked() {
                    self.settings.set_str("mode", m);
                    self.settings.save();
                    self.status = format!("Mod: {}", mode_label(m));
                }
            }
        });
    }

    fn options_row(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        ui.horizontal_wrapped(|ui| {
            // gecikme
            ui.label("Gecikme:");
            let delays = [0i64, 1, 3, 5, 10];
            let cur = self.settings.get_i64("delay");
            let cur_label = if cur == 0 { "Kapalı".to_string() } else { format!("{cur} sn") };
            egui::ComboBox::from_id_salt("delay_combo")
                .selected_text(cur_label)
                .show_ui(ui, |ui| {
                    for d in delays {
                        let label = if d == 0 { "Kapalı".to_string() } else { format!("{d} sn") };
                        if ui.selectable_label(cur == d, label).clicked() {
                            self.settings.set_i64("delay", d);
                            self.settings.save();
                        }
                    }
                });
            ui.separator();
            let mut perfect = self.settings.get_bool("perfect");
            if ui.checkbox(&mut perfect, "Mükemmel ekran görüntüsü").changed() {
                self.settings.set_bool("perfect", perfect);
                self.settings.save();
            }
            let mut quick = self.settings.get_bool("quick_mark");
            if ui.checkbox(&mut quick, "Hızlı işaretleme").changed() {
                self.settings.set_bool("quick_mark", quick);
                self.settings.save();
            }
            ui.separator();
            ui.label(RichText::new("Renk seçici: Super+Shift+C").color(p.text3()));
        });
    }

    fn recent_list(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        ui.label(RichText::new("Son ekran alıntıları").strong().color(p.text2()));
        let recent = self.settings.recent();
        if recent.is_empty() {
            ui.label(RichText::new("Henüz alıntı yok").color(p.text3()));
            return;
        }
        egui::ScrollArea::vertical().max_height(160.0).show(ui, |ui| {
            for path in recent.iter().take(12) {
                let name = std::path::Path::new(path)
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| path.clone());
                if ui.selectable_label(false, name).on_hover_text(path).clicked() {
                    self.status = format!("Aç: {path}");
                }
            }
        });
    }
}

impl HomeApp {
    /// `EA_RS_SHOT=<yol.png>` ile pencerenin kendi çizimini kaydeder (ekran görüntüsü aracına
    /// ihtiyaç duymadan görsel doğrulama; kullanıcı isteği dışında hep kapalı).
    fn maybe_self_shot(&mut self, ctx: &egui::Context) {
        let Some(path) = self.shot_path.clone() else { return };
        self.frames += 1;
        if self.frames < 3 || self.shot_requested {
            ctx.request_repaint();
            return;
        }
        self.shot_requested = true;
        let ctx2 = ctx.clone();
        ctx.request_screenshot(move |img| {
            let [w, h] = img.size();
            let mut buf: Vec<u8> = Vec::with_capacity(w * h * 4);
            for p in img.pixels() {
                buf.extend_from_slice(&[p.r(), p.g(), p.b(), p.a()]);
            }
            if let Some(rgba) = image::RgbaImage::from_raw(w as u32, h as u32, buf) {
                let _ = rgba.save(&path);
            }
            ctx2.send_viewport_cmd(egui::ViewportCommand::Close);
        });
        ctx.request_repaint();
    }
}

impl eframe::App for HomeApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let p = self.palette;
        if self.first_frame {
            self.first_frame = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(0.0, 0.0)));
        }
        // çerçevesiz pencerede kenar çizgisi + iç boşluk
        let root = egui::Frame::new()
            .fill(p.bg())
            .stroke(Stroke::new(1.0, p.border()))
            .inner_margin(12.0);
        root.show(ui, |ui| {
            self.title_bar(&ctx, ui);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                self.new_button(&ctx, ui);
                ui.label(RichText::new(&self.status).color(p.text3()));
            });
            ui.add_space(10.0);
            self.mode_row(ui);
            ui.add_space(6.0);
            self.options_row(ui);
            ui.add_space(10.0);
            ui.separator();
            self.recent_list(ui);
            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                ui.label(RichText::new("Ekran Alıntısı · Rust sürümü").color(p.text3()));
            });
        });
        self.maybe_self_shot(&ctx);
    }
}

/// Sistemde bulunan ilk Türkçe destekli yazı tipini egui'ye ekler.
pub fn install_fonts(ctx: &egui::Context) {
    let candidates = [
        "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf",
        "/usr/share/fonts/truetype/cantarell/Cantarell-Regular.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
    ];
    let mut fonts = egui::FontDefinitions::default();
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("tr".to_string(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, "tr".to_string());
            ctx.set_fonts(fonts);
            return;
        }
    }
}

/// Renk yardımcıları (önizleme/katman kodlarında kullanılır).
pub fn with_alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}
