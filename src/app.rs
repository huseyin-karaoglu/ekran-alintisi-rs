//! Uygulama: ana pencere + çocuk pencereler (seçim katmanı, geri sayım, düzenleyici,
//! renk seçici, ayarlar, kayıt çubuğu, video sonucu) + tek örnek IPC.
//!
//! Ana pencere görünümü Python sürümündeki `app/home.py` ile aynıdır: başlık çubuğu,
//! araç çubuğu kartı (Yeni ▾ · mod · gecikme · profil · Mükemmel ekran görüntüsü · Renk seçici),
//! tanıtım görseli + başlık + alt yazı, "Son ekran alıntıları" küçük resimleri, durum çubuğu.

use crate::config::{self, Settings};
use crate::editor::Editor;
use crate::gnome;
use crate::log::log_event;
use crate::picker::LivePicker;
use crate::recorder::{self, Recorder, VideoResult};
use crate::select::{crop_selection, Countdown, SelectOverlay, Selection};
use crate::settings::SettingsWindow;
use crate::theme::{self, Palette};
use crate::ui::{self, BtnState, Icons, Kind};
use eframe::egui::FontId;
use crate::winlist;
use eframe::egui::{self, Align, Color32, CornerRadius, Layout, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MenuKind {
    New,
    NewVideo,
    NewWindows,
    NewDelay,
    Mode,
    Delay,
    Profile,
}

/// Gecikme geri sayımı bitince ne yapılacak (Python `_countdown_then(seconds, go)`).
#[derive(Clone)]
enum CdNext {
    Snip(String),
    Video(String),
    Color,
}

pub struct App {
    pub settings: Settings,
    pub palette: Palette,
    pub icons: Icons,
    pub status: String,
    first_frame: bool,
    pub menu: Option<(MenuKind, Pos2)>,
    menu_opened_frame: u64,
    // --- katmanlar ---
    pub select: Option<SelectOverlay>,
    pub countdown: Option<Countdown>,
    pending_video_select: bool,
    /// Geri sayım hapı kapandıktan sonra (kompozitör kaldırsın diye ~0,3 sn) yapılacak iş
    after_countdown: Option<(std::time::Instant, CdNext)>,
    cd_next: Option<CdNext>,
    pub editor: Option<Editor>,
    pub picker: Option<LivePicker>,
    pub settings_win: Option<SettingsWindow>,
    pub recorder: Option<Recorder>,
    pub video_result: Option<VideoResult>,
    screen_size: (i32, i32),
    bar_size: (f32, f32),
    /// Ana pencerenin bağlamı (tepsiye gizle/göster komutları için)
    ctx: Option<egui::Context>,
    /// Ana pencere tepsiye gizlendi mi (yakalama akışı sırasında ekranda durmasın)
    home_hidden: bool,
    pick_rx: Option<std::sync::mpsc::Receiver<Result<Option<(u8, u8, u8)>, String>>>,
    pub quit: bool,
    shot_path: Option<String>,
    frames: u32,
    shot_requested: bool,
    pub ipc_rx: Option<std::sync::mpsc::Receiver<String>>,
}

impl App {
    /// GNOME üst çubuğu yüksekliği (Python `availableGeometry().top()` ~32 px).
    const TOP_BAR_H: f32 = 32.0;

    pub fn new(cc: &eframe::CreationContext<'_>, settings: Settings, ipc_rx: Option<std::sync::mpsc::Receiver<String>>) -> Self {
        ui::install_fonts(&cc.egui_ctx);
        let palette = theme::resolve(&settings.get_str("theme"));
        theme::apply_style(&cc.egui_ctx, &palette);
        crate::ipc::set_wake_ctx(cc.egui_ctx.clone());
        if settings.get_bool("tray") {
            crate::tray::start();
        }
        Self {
            settings,
            palette,
            icons: Icons::new(),
            status: "Hazır".into(),
            first_frame: true,
            menu: None,
            menu_opened_frame: 0,
            select: None,
            countdown: None,
            pending_video_select: false,
            after_countdown: None,
            cd_next: None,
            editor: None,
            picker: None,
            settings_win: None,
            recorder: None,
            video_result: None,
            screen_size: (1920, 1080),
            bar_size: (560.0, 46.0),
            ctx: Some(cc.egui_ctx.clone()),
            home_hidden: false,
            pick_rx: None,
            quit: false,
            shot_path: std::env::var("EA_RS_SHOT").ok(),
            frames: 0,
            shot_requested: false,
            ipc_rx,
        }
    }

    // ---------------------------------------------------------------- eylemler

    /// Yakalama başlarken ana pencereyi tepsiye gizle (Windows Ekran Alıntısı Aracı gibi):
    /// pencere ekranda kalmaz, kayda/görüntüye girmez.
    fn hide_home(&mut self) {
        if self.home_hidden {
            return;
        }
        if let Some(ctx) = &self.ctx {
            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Visible(false));
            self.home_hidden = true;
            log_event("home.gizlendi (tepsi)");
        }
    }

    /// Yakalama akışı bitince (açık katman/pencere kalmadıysa) ana pencereyi geri göster.
    fn show_home(&mut self) {
        if !self.home_hidden {
            return;
        }
        if let Some(ctx) = &self.ctx {
            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
            self.home_hidden = false;
            log_event("home.gösterildi");
        }
    }

    /// Gecikme ayarı: >0 ise önce sayaç hapı ("Ekran alıntısı … hazırlanıyor…"), bitince `go`.
    fn countdown_then(&mut self, next: CdNext) -> bool {
        let delay = self.settings.get_i64("delay");
        if delay > 0 {
            self.countdown = Some(Countdown::new(delay as i32, self.palette));
            self.cd_next = Some(next);
            true
        } else {
            false
        }
    }

    pub fn start_snip(&mut self, mode: &str) {
        self.hide_home();
        let mode = mode.to_string();
        if !self.countdown_then(CdNext::Snip(mode.clone())) {
            self.open_select(&mode);
        }
    }

    fn open_select(&mut self, mode: &str) {
        log_event(&format!("app.select açıldı mod={mode}"));
        // Python ile aynı: tam ekran alıntı (hızlı işaretleme kapalıyken) katman açmadan
        // doğrudan yakalanır ve düzenleyicide açılır.
        if mode == "full" && !self.settings.get_bool("quick_mark") {
            match gnome::grab_screen() {
                Ok(mut img) => {
                    if self.settings.get_bool("perfect") {
                        img = crate::select::trim_content(&img);
                    }
                    log_event(&format!("app.select tamam {}x{}", img.width(), img.height()));
                    if self.settings.get_bool("copy_to_clipboard") {
                        let _ = crate::fileio::copy_image(&img);
                    }
                    self.open_editor(img);
                }
                Err(e) => self.status = format!("Ekran görüntüsü alınamadı: {e}"),
            }
            return;
        }
        // Ekran görüntüsünü katmanı açmadan önce al (donmuş kare)
        let img = if mode == "window" || mode == "rect" || mode == "freeform" || mode == "full" {
            gnome::grab_screen().map_err(|e| e.to_string())
        } else {
            Err("bilinmeyen mod".to_string())
        };
        self.select = Some(SelectOverlay::new_with(mode, self.palette, img));
    }

    pub fn start_color(&mut self) {
        self.hide_home();
        if !self.countdown_then(CdNext::Color) {
            self.color_now();
        }
    }

    fn color_now(&mut self) {
        let mode = self.settings.get_str("color_mode");
        log_event(&format!("app.color açıldı mod={mode}"));
        match mode.as_str() {
            "gnome" => {
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let res = gnome::pick_color(120);
                    let _ = tx.send(res);
                });
                self.pick_rx = Some(rx);
                self.status = "GNOME renk seçici açık…".into();
            }
            _ => {
                // saydam çocuk viewport bu kurulumda çizilmiyor → donmuş kareli opak seçici
                let img = gnome::grab_screen().map_err(|e| e.to_string());
                self.picker = Some(LivePicker::new_with(&self.settings, self.palette, img));
            }
        }
    }

    pub fn start_video(&mut self, mode: &str) {
        self.hide_home();
        let mode = mode.to_string();
        if !self.countdown_then(CdNext::Video(mode.clone())) {
            self.video_now(&mode);
        }
    }

    fn video_now(&mut self, mode: &str) {
        match mode {
            "full" => self.begin_recording(None),
            "window" => {
                self.pending_video_select = true;
                self.open_select("window");
            }
            _ => {
                self.pending_video_select = true;
                self.open_select("rect");
            }
        }
    }

    /// Açık pencerelerden birini doğrudan yakala (ekran görüntüsü → pencere dikdörtgenine kırp).
    fn snip_window_rect(&mut self, rect: [i32; 4]) {
        self.hide_home();
        match gnome::grab_screen() {
            Ok(img) => match crop_selection(&img, &Selection::Rect(rect)) {
                Some(c) => {
                    log_event(&format!("app.window alıntı {}x{}", c.width(), c.height()));
                    self.open_editor(c);
                }
                None => self.status = "Pencere alanı çok küçük".into(),
            },
            Err(e) => self.status = format!("Ekran görüntüsü alınamadı: {e}"),
        }
    }

    fn video_window_rect(&mut self, rect: [i32; 4]) {
        self.hide_home();
        log_event(&format!("app.video pencere {},{ } {}x{}", rect[0], rect[1], rect[2], rect[3]));
        self.begin_recording(Some((rect[0], rect[1], rect[2], rect[3])));
    }

    fn begin_recording(&mut self, area: Option<(i32, i32, i32, i32)>) {
        let fps = self.settings.get_i64("video_fps").clamp(10, 60) as i32;
        let audio_source = self.settings.get_str("audio_source");
        // Python `recbar_ui.place_rects` gibi: çubuk kaydedilen alanın DIŞINDA durur;
        // tam ekranda alttan bir şerit ayrılır (kayıt alanı kısalır, çubuk videoya girmez).
        let (sw, sh) = self.screen_size;
        let region = area.unwrap_or((0, 0, sw, sh));
        let (bw, bh) = (self.bar_size.0.round() as i32, self.bar_size.1.round() as i32);
        // mutter pencereleri workarea içinde tutar (üst çubuk + alt boşluk): sınırları ver
        let bounds = recorder::workarea().unwrap_or((0, 0, sw, sh));
        let (bar_rect, rec) = recorder::place_rects(region, bounds, bw, bh);
        match Recorder::start(Some(rec), fps, self.palette, &audio_source) {
            Ok(mut r) => {
                r.rec_area = rec;
                r.bar_rect = bar_rect;
                log_event(&format!("app.video kayıt başladı alan={rec:?} çubuk={bar_rect:?} fps={fps}"));
                self.status = "Kayıt başladı".into();
                self.recorder = Some(r);
            }
            Err(e) => {
                self.status = format!("Kayıt başlatılamadı: {e}");
                log_event(&format!("app.video hata: {e}"));
            }
        }
    }

    fn stop_recording(&mut self, save: bool) {
        if let Some(mut r) = self.recorder.take() {
            if save {
                r.stop_and_save(&self.settings);
                if let Some(path) = r.saved.clone() {
                    self.settings.add_recent(&path.to_string_lossy());
                    self.settings.save();
                    self.video_result = Some(VideoResult::new(path, self.palette));
                    self.status = "Kayıt kaydedildi".into();
                } else if let Some(e) = r.error {
                    self.status = format!("Kayıt hatası: {e}");
                }
            } else {
                r.discard();
                self.status = "Kayıt iptal edildi".into();
            }
        }
    }

    fn open_editor(&mut self, img: image::RgbaImage) {
        let mut ed = Editor::new(img, self.palette, self.settings.clone());
        if self.settings.get_bool("quick_mark") {
            ed.tool = crate::editor::Tool::Highlighter;
        }
        self.editor = Some(ed);
        self.status = "Düzenleyici açıldı".into();
    }

    pub fn open_path(&mut self, path: &str) {
        let p = std::path::Path::new(path);
        let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        match ext.as_str() {
            "png" | "jpg" | "jpeg" | "bmp" | "webp" | "tif" | "tiff" | "gif" => match image::open(p) {
                Ok(im) => self.open_editor(im.to_rgba8()),
                Err(e) => self.status = format!("Açılamadı: {e}"),
            },
            "mp4" | "webm" | "mkv" | "mov" | "avi" => {
                self.video_result = Some(VideoResult::new(p.to_path_buf(), self.palette));
            }
            _ => {
                let _ = std::process::Command::new("xdg-open").arg(p).spawn();
            }
        }
    }

    pub fn handle_command(&mut self, line: &str) {
        let parts: Vec<&str> = line.split_whitespace().collect();
        match parts.first().copied().unwrap_or("") {
            "snip" => self.start_snip(parts.get(1).copied().unwrap_or("rect")),
            "color" => self.start_color(),
            "video" => self.start_video(parts.get(1).copied().unwrap_or("full")),
            "open" => self.open_path(&line["open".len()..].trim()),
            "delay" => {
                if let Some(d) = parts.get(1).and_then(|v| v.parse::<i64>().ok()) {
                    self.settings.set_i64("delay", d);
                    self.settings.save();
                }
            }
            "profile" => {
                let name = line["profile".len()..].trim().to_string();
                if !name.is_empty() {
                    self.settings.select_profile(&name);
                    self.settings.save();
                }
            }
            "winrect" => {
                if parts.len() >= 5 {
                    let r: Vec<i32> = parts[1..5].iter().filter_map(|v| v.parse().ok()).collect();
                    if r.len() == 4 {
                        self.snip_window_rect([r[0], r[1], r[2], r[3]]);
                    }
                }
            }
            "winvideo" => {
                if parts.len() >= 5 {
                    let r: Vec<i32> = parts[1..5].iter().filter_map(|v| v.parse().ok()).collect();
                    if r.len() == 4 {
                        self.video_window_rect([r[0], r[1], r[2], r[3]]);
                    }
                }
            }
            "cancel" => {
                if self.select.take().is_some() {
                    self.status = "İptal".into();
                }
                if let Some(mut r) = self.recorder.take() {
                    r.discard();
                }
                self.picker = None;
                self.countdown = None;
                self.editor = None;
                self.settings_win = None;
                self.video_result = None;
                self.menu = None;
            }
            "home" => {
                // çalışan örneğe `home`: gizliyse geri getir, her durumda öne al
                self.home_hidden = false;
                if let Some(ctx) = &self.ctx {
                    ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
                }
                self.menu = None;
            }
            "quit" => self.quit = true,
            "settings" => {
                self.settings_win = Some(SettingsWindow::new(self.settings.clone(), self.palette));
            }
            "rec" => match parts.get(1).copied().unwrap_or("") {
                "stop" => self.stop_recording(true),
                "cancel" => self.stop_recording(false),
                "pause" | "resume" => {
                    if let Some(r) = &mut self.recorder {
                        r.toggle_pause();
                    }
                }
                _ => {}
            },
            "state" => log_event("app.state istendi"),
            _ => {}
        }
    }

    // ---------------------------------------------------------------- ana pencere

    fn title_bar(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, show_icon: bool) {
        let p = self.palette;
        let w = ui.available_width();
        let avail = ui.available_rect_before_wrap();
        let tb_rect = Rect::from_min_size(avail.min, Vec2::new(w, 38.0));
        // başlık çubuğu sürükleme (düğmelerin altında kalır)
        let drag = ui.interact(tb_rect, egui::Id::unique("ea-titlebar"), Sense::click_and_drag());
        let ptr = ctx.input(|i| i.pointer.hover_pos()).unwrap_or(Pos2::ZERO);
        if drag.drag_started() && !ui::in_resize_zone(ctx.content_rect(), ptr) {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if drag.double_clicked() {
            let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
        }
        ui.allocate_ui_with_layout(Vec2::new(w, 38.0), Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 0.0);
            ui.add_space(8.0);
            if show_icon {
                let t = self.icons.app_icon(ctx, 18.0);
                let (ir, ir_resp) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
                ui.painter().image(t.id(), ir, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                let menu_open = self.menu.is_some();
                let ir_resp = if menu_open { ir_resp } else { ir_resp.on_hover_text("Uygulama menüsü") };
                if ir_resp.clicked() {
                    self.open_menu(ctx, MenuKind::New, ir.left_bottom() + Vec2::new(0.0, 4.0));
                }
            }
            ui.label(RichText::new("Ekran Alıntısı").font(ui::bold(14.0)).color(p.text()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(2.0, 0.0);
                if ui::tool_button(ui, &mut self.icons, &p, "close", 16.0, "Kapat", BtnState::on()).clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                if ui::tool_button(ui, &mut self.icons, &p, "max", 14.0, "Ekranı kapla", BtnState::on()).clicked() {
                    let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
                }
                if ui::tool_button(ui, &mut self.icons, &p, "min", 16.0, "Simge durumuna küçült", BtnState::on()).clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
                ui.add_space(2.0);
            });
        });
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let mut open_color = false;
        egui::Frame::new()
            .fill(p.surface())
            .stroke(Stroke::new(1.0, p.border()))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                    // Yeni ▾
                    let menu_open = matches!(&self.menu, Some((MenuKind::New, _)));
                    let resp = ui::button(ui, &mut self.icons, &p, Some("new"), "Yeni", Kind::Accent, BtnState::on());
                    let resp = if menu_open { resp } else { resp.on_hover_text("Yeni yakalama: alıntı türünü seçin") };
                    if resp.clicked() {
                        self.open_menu(ui.ctx(), MenuKind::New, resp.rect.left_bottom() + Vec2::new(0.0, 4.0));
                    }
                    ui::vline(ui, &p);
                    // mod
                    let mode = self.settings.get_str("mode");
                    let mode_icon = if mode == "video" { "rect".to_string() } else { mode.clone() };
                    let open = matches!(&self.menu, Some((MenuKind::Mode, _)));
                    let resp = ui::combo(ui, &mut self.icons, &p, Some(&mode_icon), config::mode_label(&mode), 152.0, open, BtnState::on());
                    let r = resp.rect;
                    let resp = if open { resp } else { resp.on_hover_text("Ekran alıntısı modu (Alt+M)") };
                    if resp.clicked() {
                        self.open_menu(ui.ctx(), MenuKind::Mode, r.left_bottom() + Vec2::new(0.0, 2.0));
                    }
                    // gecikme
                    let delay = self.settings.get_i64("delay");
                    let dlabel = if delay == 0 { "Gecikme yok".to_string() } else { format!("Gecikme: {delay} sn") };
                    let open = matches!(&self.menu, Some((MenuKind::Delay, _)));
                    let resp = ui::combo(ui, &mut self.icons, &p, Some("timer"), &dlabel, 162.0, open, BtnState::on());
                    let r = resp.rect;
                    let resp = if open { resp } else { resp.on_hover_text("Gecikme (Alt+D)") };
                    if resp.clicked() {
                        self.open_menu(ui.ctx(), MenuKind::Delay, r.left_bottom() + Vec2::new(0.0, 2.0));
                    }
                    ui::vline(ui, &p);
                    // profil
                    let prof = self.settings.get_str("profile");
                    let open = matches!(&self.menu, Some((MenuKind::Profile, _)));
                    let picon = if prof == "Varsayılan" { "check" } else { "profile" };
                    let resp = ui::combo(ui, &mut self.icons, &p, Some(picon), &prof, 148.0, open, BtnState::on());
                    let r = resp.rect;
                    let resp = if open { resp } else { resp.on_hover_text("Ayar profili — kayıtlı ayarlarla yakala") };
                    if resp.clicked() {
                        self.open_menu(ui.ctx(), MenuKind::Profile, r.left_bottom() + Vec2::new(0.0, 2.0));
                    }
                    ui::vline(ui, &p);
                    // mükemmel ekran görüntüsü
                    let perfect = self.settings.get_bool("perfect");
                    if ui::button(ui, &mut self.icons, &p, Some("perfect"), "Mükemmel ekran görüntüsü", Kind::Flat, BtnState::checked(perfect))
                        .on_hover_text("Seçimi ekrandaki içeriğe sıkıca oturtur")
                        .clicked()
                    {
                        self.settings.set_bool("perfect", !perfect);
                        self.settings.save();
                    }
                    // renk seçici
                    if ui::button(ui, &mut self.icons, &p, Some("eyedropper"), "Renk seçici", Kind::Flat, BtnState::on())
                        .on_hover_text("Ekrandan renk seç ve panoya kopyala")
                        .clicked()
                    {
                        open_color = true;
                    }
                });
            });
        if open_color {
            self.start_color();
        }
    }

    fn rec_banner(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let Some(r) = &self.recorder else { return };
        let (state, secs) = (r.state_label(), r.elapsed_secs());
        let paused = r.paused;
        egui::Frame::new()
            .fill(Color32::from_rgba_unmultiplied(232, 17, 35, 34))
            .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(232, 17, 35, 120)))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(egui::Margin::symmetric(12, 6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 0.0);
                    ui.label(RichText::new("●").color(Color32::from_rgb(0xe8, 0x11, 0x23)).size(14.0));
                    ui.label(RichText::new(state).font(ui::bold(13.0)).color(Color32::from_rgb(0xff, 0x6b, 0x6b)));
                    ui.label(RichText::new(format!("{}:{:02}", secs / 60, secs % 60)).font(FontId::monospace(13.0)).strong().color(p.text()));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(4.0, 0.0);
                        if ui::button(ui, &mut self.icons, &p, Some("close"), "Sonlandır", Kind::Flat, BtnState::on())
                            .on_hover_text("Kaydı iptal et — dosya oluşturulmaz")
                            .clicked()
                        {
                            self.status = "sonlandir".into();
                        }
                        if ui::button(ui, &mut self.icons, &p, Some("stop"), "Durdur", Kind::Flat, BtnState::on())
                            .on_hover_text("Kaydı durdur ve dosyayı kaydet")
                            .clicked()
                        {
                            self.status = "durdur".into();
                        }
                        let (pic, lbl) = if paused { ("play", "Devam et") } else { ("pause", "Duraklat") };
                        if ui::button(ui, &mut self.icons, &p, Some(pic), lbl, Kind::Flat, BtnState::on())
                            .on_hover_text("Kaydı duraklat / devam et")
                            .clicked()
                        {
                            self.status = "duraklat".into();
                        }
                    });
                });
            });
    }

    fn recent_tile(&mut self, ui: &mut egui::Ui, path: &str) -> bool {
        let p = self.palette;
        let ctx = ui.ctx().clone();
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(132.0, 96.0), Sense::click());
        let hovered = resp.hovered();
        let painter = ui.painter().clone();
        painter.rect(
            rect,
            CornerRadius::same(8),
            p.surface(),
            Stroke::new(1.0, if hovered { p.accent() } else { p.border() }),
            StrokeKind::Inside,
        );
        let name = std::path::Path::new(path)
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| path.to_string());
        let ext = std::path::Path::new(path)
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let slot = Rect::from_min_size(rect.min + Vec2::new(4.0, 6.0), Vec2::new(124.0, 70.0));
        let mut drew = false;
        if ["png", "jpg", "jpeg", "bmp"].contains(&ext.as_str()) {
            if let Some(t) = self.icons.thumb(&ctx, path, 62, 35) {
                let sz = t.resolution();
                let aspect = sz[0] as f32 / sz[1].max(1) as f32;
                let mut w = 124.0f32;
                let mut h = w / aspect.max(0.05);
                if h > 70.0 {
                    h = 70.0;
                    w = h * aspect;
                }
                let r = Rect::from_center_size(slot.center(), Vec2::new(w, h));
                painter.image(t.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                drew = true;
            }
        }
        if !drew {
            let icon_name = if ext == "mp4" || ext == "webm" || ext == "mkv" || ext == "mov" || ext == "avi" { "mp4" } else { "full" };
            let t = self.icons.icon(&ctx, icon_name, p.text3(), 30.0);
            let ir = Rect::from_center_size(slot.center(), Vec2::splat(30.0));
            painter.image(t.id(), ir, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
        let el = ui::elide_middle(&ctx, &name, ui::font(11.0), 120.0);
        let g = ctx.fonts_mut(|f| f.layout_no_wrap(el, ui::font(11.0), p.text2()));
        let x = rect.center().x - g.size().x / 2.0;
        let y = rect.bottom() - 6.0 - g.size().y;
        painter.galley(Pos2::new(x, y), g, p.text2());
        resp.on_hover_text(path).clicked()
    }

    fn home_body(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let w = ui.available_width();
        if w >= 320.0 {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 190.0), Sense::hover());
            hero_art(ui.painter(), rect, &p);
        }
        ui.label(RichText::new("Ekran alıntısı veya ekran kaydı yakalayın").font(ui::bold(20.0)).color(p.text()));
        if w >= 420.0 {
            ui.label(
                RichText::new("Yakalamak için Yeni'yi seçin ya da Super + Shift + S tuşlarına basın.")
                    .font(ui::font(13.0))
                    .color(p.text2()),
            );
        }
        ui.add_space(6.0);
        let recent = self.settings.recent();
        self.icons.keep_thumbs(&recent);
        let mut open_path: Option<String> = None;
        ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
            ui::dim_label(ui, &p, "Son ekran alıntıları");
            ui.add_space(2.0);
            if recent.is_empty() {
                ui::dim_label(ui, &p, "Henüz alıntı yok");
                return;
            }
            egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                    for path in recent.iter().take(24) {
                        if self.recent_tile(ui, path) {
                            open_path = Some(path.clone());
                        }
                    }
                });
            });
        });
        if let Some(path) = open_path {
            self.open_path(&path);
        }
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let w = ui.available_width();
        let full_hint = format!("Ekran Alıntısı Aracı · Linux (GNOME Wayland) · v{}", config::VERSION);
        let hint = if w >= 640.0 {
            full_hint
        } else if w >= 470.0 {
            format!("GNOME Wayland · v{}", config::VERSION)
        } else {
            format!("v{}", config::VERSION)
        };
        let mode = self.settings.get_str("mode");
        let delay = self.settings.get_i64("delay");
        let state = format!("Mod: {} · Gecikme: {delay} sn", config::mode_label(&mode));
        ui.allocate_ui_with_layout(Vec2::new(w, 34.0), Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 0.0);
            ui::dim_label(ui, &p, &hint);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 0.0);
                if ui::button(ui, &mut self.icons, &p, Some("settings"), "Ayarlar", Kind::Flat, BtnState::on())
                    .on_hover_text("Ayarlar'ı aç")
                    .clicked()
                {
                    self.settings_win = Some(SettingsWindow::new(self.settings.clone(), self.palette));
                }
                ui::dim_label(ui, &p, &state);
                ui.add_space(4.0);
            });
        });
    }

    // ---------------------------------------------------------------- açılır menüler

    /// Menüyü açar; aynı karede işlenen "dışarı tıklama" denetiminin onu hemen kapatmasını önler.
    fn open_menu(&mut self, ctx: &egui::Context, kind: MenuKind, pos: Pos2) {
        self.menu = Some((kind, pos));
        self.menu_opened_frame = ctx.cumulative_frame_nr();
        log_event(&format!("menu.acildi {:?} @ {:.0},{:.0} kare={}", kind, pos.x, pos.y, self.menu_opened_frame));
    }

    fn popup_menu(&mut self, ctx: &egui::Context) {
        let Some((kind, pos)) = self.menu else { return };
        let p = self.palette;
        let mut picked: Option<(String, [i32; 4])> = None;
        let mut goto: Option<MenuKind> = None;
        let recent_delay = self.settings.get_i64("delay");
        let cur_mode = self.settings.get_str("mode");
        let cur_profile = self.settings.get_str("profile");
        let profiles = self.settings.profile_names();
        let windows: Vec<gnome::WindowInfo> = if kind == MenuKind::NewWindows { winlist::list_windows(true) } else { vec![] };
        // Menü genişliği etiketlere göre: hiçbir menü adı "…" ile kısaltılmaz
        let width = match kind {
            MenuKind::New => ui::menu_fit_width(
                ctx,
                &[
                    "Dikdörtgen alıntı",
                    "Serbest biçimli alıntı",
                    "Pencere alıntısı",
                    "Tam ekran alıntısı",
                    "Uygulamadan alıntı  ›",
                    "Ekran kaydı  ›",
                    "Renk seçici",
                    "Gecikme  ›",
                ],
                210.0,
            ),
            MenuKind::NewVideo => ui::menu_fit_width(
                ctx,
                &["‹ Geri", "Dikdörtgen bölge seç ve kaydet", "Pencere seç ve kaydet", "Tam ekranı kaydet"],
                210.0,
            ),
            MenuKind::NewWindows => {
                let mut labels: Vec<&str> = vec!["‹ Geri", "Açık uygulama penceresi bulunamadı"];
                let titles: Vec<String> = windows
                    .iter()
                    .map(|w| if w.title.trim().is_empty() { w.cls.clone() } else { w.title.clone() })
                    .collect();
                labels.extend(titles.iter().map(|s| s.as_str()));
                ui::menu_fit_width(ctx, &labels, 300.0).min(640.0)
            }
            MenuKind::NewDelay | MenuKind::Delay => ui::menu_fit_width(
                ctx,
                &["‹ Geri", "Kapalı", "1 saniye", "3 saniye", "5 saniye", "10 saniye"],
                210.0,
            ),
            MenuKind::Mode => {
                let labels = ["rect", "freeform", "window", "full"].map(config::mode_label);
                ui::menu_fit_width(ctx, &labels, 210.0)
            }
            MenuKind::Profile => {
                let labels: Vec<&str> = profiles.iter().map(|s| s.as_str()).collect();
                ui::menu_fit_width(ctx, &labels, 210.0)
            }
        };
        let scr = ctx.content_rect();
        let pos = Pos2::new(
            pos.x.min((scr.right() - width - 10.0).max(scr.left() + 4.0)),
            pos.y.min((scr.bottom() - 60.0).max(scr.top() + 4.0)),
        );
        let area = egui::Area::new(egui::Id::unique("ea-menu")).order(egui::Order::Foreground).fixed_pos(pos).show(ctx, |ui| {
            ui::menu_frame(ui, &p, |ui| {
                match kind {
                    MenuKind::New => {
                        if ui::menu_item(ui, &mut self.icons, &p, "Dikdörtgen alıntı", Some("rect"), false, true, width - 10.0).clicked() {
                            picked = Some(("snip:rect".into(), [0; 4]));
                        }
                        if ui::menu_item(ui, &mut self.icons, &p, "Serbest biçimli alıntı", Some("freeform"), false, true, width - 10.0).clicked() {
                            picked = Some(("snip:freeform".into(), [0; 4]));
                        }
                        if ui::menu_item(ui, &mut self.icons, &p, "Pencere alıntısı", Some("window"), false, true, width - 10.0).clicked() {
                            picked = Some(("snip:window".into(), [0; 4]));
                        }
                        if ui::menu_item(ui, &mut self.icons, &p, "Tam ekran alıntısı", Some("full"), false, true, width - 10.0).clicked() {
                            picked = Some(("snip:full".into(), [0; 4]));
                        }
                        ui::menu_sep(ui, &p, width - 10.0);
                        if ui::menu_item(ui, &mut self.icons, &p, "Uygulamadan alıntı  ›", Some("window"), false, true, width - 10.0).clicked() {
                            goto = Some(MenuKind::NewWindows);
                        }
                        if ui::menu_item(ui, &mut self.icons, &p, "Ekran kaydı  ›", Some("video"), false, true, width - 10.0).clicked() {
                            goto = Some(MenuKind::NewVideo);
                        }
                        ui::menu_sep(ui, &p, width - 10.0);
                        if ui::menu_item(ui, &mut self.icons, &p, "Renk seçici", Some("eyedropper"), false, true, width - 10.0).clicked() {
                            picked = Some(("color".into(), [0; 4]));
                        }
                        ui::menu_sep(ui, &p, width - 10.0);
                        if ui::menu_item(ui, &mut self.icons, &p, "Gecikme  ›", Some("timer"), false, true, width - 10.0).clicked() {
                            goto = Some(MenuKind::NewDelay);
                        }
                    }
                    MenuKind::NewVideo => {
                        if ui::menu_item(ui, &mut self.icons, &p, "‹ Geri", None, false, true, width - 10.0).clicked() {
                            goto = Some(MenuKind::New);
                        }
                        ui::menu_sep(ui, &p, width - 10.0);
                        if ui::menu_item(ui, &mut self.icons, &p, "Dikdörtgen bölge seç ve kaydet", Some("rect"), false, true, width - 10.0).clicked() {
                            picked = Some(("video:rect".into(), [0; 4]));
                        }
                        if ui::menu_item(ui, &mut self.icons, &p, "Pencere seç ve kaydet", Some("window"), false, true, width - 10.0).clicked() {
                            picked = Some(("video:window".into(), [0; 4]));
                        }
                        if ui::menu_item(ui, &mut self.icons, &p, "Tam ekranı kaydet", Some("full"), false, true, width - 10.0).clicked() {
                            picked = Some(("video:full".into(), [0; 4]));
                        }
                    }
                    MenuKind::NewWindows => {
                        if ui::menu_item(ui, &mut self.icons, &p, "‹ Geri", None, false, true, width - 10.0).clicked() {
                            goto = Some(MenuKind::New);
                        }
                        ui::menu_sep(ui, &p, width - 10.0);
                        if windows.is_empty() {
                            ui::menu_item(ui, &mut self.icons, &p, "Açık uygulama penceresi bulunamadı", Some("window"), false, false, width - 10.0);
                        }
                        for w in &windows {
                            let title = if w.title.trim().is_empty() { w.cls.clone() } else { w.title.clone() };
                            let label = ui::elide_middle(ctx, &title, ui::font(13.0), width - 80.0);
                            if ui::menu_item(ui, &mut self.icons, &p, &label, Some("window"), false, true, width - 10.0).clicked() {
                                picked = Some(("win:snip".into(), [w.x, w.y, w.w, w.h]));
                            }
                        }
                    }
                    MenuKind::NewDelay => {
                        if ui::menu_item(ui, &mut self.icons, &p, "‹ Geri", None, false, true, width - 10.0).clicked() {
                            goto = Some(MenuKind::New);
                        }
                        ui::menu_sep(ui, &p, width - 10.0);
                        for d in [0i64, 1, 3, 5, 10] {
                            let lbl = if d == 0 { "Kapalı".to_string() } else { format!("{d} saniye") };
                            if ui::menu_item(ui, &mut self.icons, &p, &lbl, Some("timer"), d == recent_delay, true, width - 10.0).clicked() {
                                picked = Some((format!("delay:{d}"), [0; 4]));
                            }
                        }
                    }
                    MenuKind::Mode => {
                        for m in ["rect", "freeform", "window", "full"] {
                            if ui::menu_item(ui, &mut self.icons, &p, config::mode_label(m), Some(m), cur_mode == m, true, width - 10.0).clicked() {
                                picked = Some((format!("mode:{m}"), [0; 4]));
                            }
                        }
                    }
                    MenuKind::Delay => {
                        for d in [0i64, 1, 3, 5, 10] {
                            let lbl = if d == 0 { "Kapalı".to_string() } else { format!("{d} saniye") };
                            if ui::menu_item(ui, &mut self.icons, &p, &lbl, Some("timer"), d == recent_delay, true, width - 10.0).clicked() {
                                picked = Some((format!("delay:{d}"), [0; 4]));
                            }
                        }
                    }
                    MenuKind::Profile => {
                        for name in &profiles {
                            if ui::menu_item(ui, &mut self.icons, &p, name, Some("profile"), *name == cur_profile, true, width - 10.0).clicked() {
                                picked = Some((format!("profile:{name}"), [0; 4]));
                            }
                        }
                    }
                }
            });
        });
        let rect = area.response.rect;
        if let Some((cmd, rect4)) = picked {
            self.menu = None;
            match cmd.as_str() {
                c if c.starts_with("snip:") => self.start_snip(&c[5..]),
                c if c.starts_with("video:") => self.start_video(&c[6..]),
                "color" => self.start_color(),
                c if c.starts_with("delay:") => {
                    let d: i64 = c[6..].parse().unwrap_or(0);
                    self.settings.set_i64("delay", d);
                    self.settings.save();
                }
                c if c.starts_with("mode:") => {
                    self.settings.set_str("mode", &c[5..]);
                    self.settings.save();
                }
                c if c.starts_with("profile:") => {
                    let n = c[8..].to_string();
                    self.settings.select_profile(&n);
                    self.settings.save();
                }
                "win:snip" => self.snip_window_rect(rect4),
                "win:video" => self.video_window_rect(rect4),
                _ => {}
            }
            return;
        }
        if let Some(k) = goto {
            self.open_menu(ctx, k, pos);
            return;
        }
        let pointer = ctx.input(|i| i.pointer.interact_pos()).unwrap_or(Pos2::ZERO);
        // Menü bu karede açıldıysa aynı tıklama "dışarı tıklama" sayılıp menüyü kapatmasın.
        let fresh = ctx.cumulative_frame_nr() <= self.menu_opened_frame;
        let clicked_out = !fresh && ctx.input(|i| i.pointer.any_click()) && !rect.contains(pointer);
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if clicked_out || esc {
            log_event(&format!("menu.kapandi out={} esc={} kare={} fresh_kare={}", clicked_out, esc, ctx.cumulative_frame_nr(), self.menu_opened_frame));
            self.menu = None;
        }
    }

    // ---------------------------------------------------------------- çocuk pencereler

    fn child_viewports(&mut self, ctx: &egui::Context) {
        // ---- geri sayım ----
        if self.countdown.is_some() {
            let id = egui::ViewportId::from_hash_of("ea-countdown");
            let mon = ctx.input(|i| i.viewport().monitor_size).unwrap_or(Vec2::new(1920.0, 1080.0));
            // Python `CountdownOverlay`: 236×64 hap, üst-orta (availableGeometry.top + 20),
            // saydam zemin, girişi engellemez (WindowTransparentForInput).
            let bar_h = Self::TOP_BAR_H;
            let builder = egui::ViewportBuilder::default()
                .with_title("Ekran Alıntısı — geri sayım")
                .with_decorations(false)
                .with_always_on_top()
                .with_resizable(false)
                .with_taskbar(false)
                .with_transparent(true)
                .with_mouse_passthrough(true)
                .with_inner_size([236.0, 64.0])
                .with_position([mon.x / 2.0 - 118.0, bar_h + 20.0]);
            let mut done = false;
            ctx.show_viewport_immediate(id, builder, |ui, _| {
                if let Some(cd) = &mut self.countdown {
                    cd.draw(ui);
                    done = cd.finished;
                }
            });
            if done {
                // Python `_countdown_then`: hap kapatılır, kompozitörün kaldırması beklenir
                // (~260 ms), SONRA yakalama yapılır — hap ekran görüntüsüne girmemeli.
                ctx.send_viewport_cmd_to(id, egui::ViewportCommand::Close);
                self.countdown = None;
                if let Some(next) = self.cd_next.take() {
                    self.after_countdown = Some((std::time::Instant::now(), next));
                }
            }
        }

        // ---- seçim katmanı ----
        if self.select.is_some() {
            let id = egui::ViewportId::from_hash_of("ea-select");
            let mon = ctx.input(|i| i.viewport().monitor_size).unwrap_or(Vec2::new(1920.0, 1080.0));
            let builder = egui::ViewportBuilder::default()
                .with_title("Ekran Alıntısı — seçim")
                .with_decorations(false)
                .with_always_on_top()
                .with_resizable(false)
                .with_taskbar(false)
                .with_active(true)
                .with_fullscreen(true)
                .with_inner_size(mon)
                .with_position([0.0, 0.0]);
            let mut outcome: Option<Result<Selection, ()>> = None;
            let ic = &mut self.icons;
            let mut sel_ref = self.select.as_mut();
            ctx.show_viewport_immediate(id, builder, |ui, _| {
                // GNOME/Wayland: yeni pencere kendiliğinden öne gelmiyor → odak iste
                if !ui.ctx().input(|i| i.viewport().focused.unwrap_or(false)) {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                if let Some(sel) = sel_ref.as_mut() {
                    outcome = sel.draw(ui, ic);
                }
            });
            if let Some(res) = outcome {
                let sel_state = self.select.take().unwrap();
                let want_video = std::mem::take(&mut self.pending_video_select);
                if sel_state.quick {
                    let _ = &sel_state;
                }
                match res {
                    Ok(selection) => {
                        if want_video {
                            match selection {
                                Selection::Rect([x, y, w, h]) => {
                                    log_event(&format!("app.video bölge {x},{y} {w}x{h}"));
                                    self.begin_recording(Some((x, y, w, h)));
                                }
                                _ => self.status = "Kayıt için dikdörtgen bölge seçin".into(),
                            }
                        } else {
                            match sel_state.img.as_deref().map(|img| crop_selection(img, &selection)).unwrap_or(None) {
                                Some(mut cropped) => {
                                    if self.settings.get_bool("perfect") {
                                        cropped = crate::select::trim_content(&cropped);
                                    }
                                    log_event(&format!("app.select tamam {}x{}", cropped.width(), cropped.height()));
                                    self.open_editor(cropped);
                                }
                                None => self.status = "Seçim çok küçük".into(),
                            }
                        }
                    }
                    Err(()) => {
                        self.status = "İptal".into();
                        log_event("app.select iptal");
                    }
                }
            }
        }

        // ---- renk seçici ----
        if self.picker.is_some() {
            let id = egui::ViewportId::from_hash_of("ea-picker");
            let mon = ctx.input(|i| i.viewport().monitor_size).unwrap_or(Vec2::new(1920.0, 1080.0));
            let builder = egui::ViewportBuilder::default()
                .with_title("Ekran Alıntısı — renk seçici")
                .with_decorations(false)
                .with_always_on_top()
                .with_resizable(false)
                .with_taskbar(false)
                .with_active(true)
                .with_fullscreen(true)
                .with_inner_size(mon)
                .with_position([0.0, 0.0]);
            let mut outcome: Option<Result<String, ()>> = None;
            let ic = &mut self.icons;
            ctx.show_viewport_immediate(id, builder, |ui, _| {
                if !ui.ctx().input(|i| i.viewport().focused.unwrap_or(false)) {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                if let Some(pk) = &mut self.picker {
                    outcome = pk.draw(ui, ic);
                }
            });
            if let Some(res) = outcome {
                let pk = self.picker.take().unwrap();
                let prev_fmt = self.settings.get_str("color_fmt");
                if pk.fmt != prev_fmt {
                    self.settings.set_str("color_fmt", &pk.fmt);
                    self.settings.save();
                }
                match res {
                    Ok(text) => {
                        match crate::fileio::copy_text(&text) {
                            Ok(()) => self.status = format!("Kopyalandı: {text}"),
                            Err(e) => self.status = format!("{text} (pano hatası: {e})"),
                        }
                        log_event(&format!("app.color seçildi {text}"));
                    }
                    Err(()) => {
                        self.status = "Renk seçici kapatıldı".into();
                    }
                }
            }
        }

        // gnome pick sonucu
        if let Some(rx) = &self.pick_rx {
            if let Ok(res) = rx.try_recv() {
                self.pick_rx = None;
                match res {
                    Ok(Some((r, g, b))) => {
                        let hex = format!("#{r:02X}{g:02X}{b:02X}");
                        let _ = crate::fileio::copy_text(&hex);
                        self.status = format!("Kopyalandı: {hex}");
                    }
                    Ok(None) => self.status = "Renk seçici iptal".into(),
                    Err(e) => self.status = format!("Renk seçici hatası: {e}"),
                }
            }
        }

        // ---- düzenleyici ----
        if self.editor.is_some() {
            let id = egui::ViewportId::from_hash_of("ea-editor");
            let builder = egui::ViewportBuilder::default()
                .with_title("Ekran Alıntısı — düzenleyici")
                .with_decorations(false)
                .with_app_id("ekran-alintisi-rs")
                .with_inner_size([1220.0, 780.0])
                .with_min_inner_size([760.0, 480.0]);
            let mut close = false;
            let mut want_settings = false;
            let mut new_snip = false;
            let ic = &mut self.icons;
            let mut ed_ref = self.editor.as_mut();
            ctx.show_viewport_immediate(id, builder, |ui, _| {
                if let Some(ed) = ed_ref.as_mut() {
                    close = ed.draw(ui, ic);
                    want_settings = ed.want_settings;
                    new_snip = ed.new_snip;
                }
            });
            if let Some(ed) = &mut self.editor {
                if want_settings {
                    ed.want_settings = false;
                }
                if new_snip {
                    ed.new_snip = false;
                }
            }
            if want_settings {
                self.settings_win = Some(SettingsWindow::new(self.settings.clone(), self.palette));
            }
            if new_snip {
                let mode = self.settings.get_str("mode");
                self.start_snip(&mode);
            }
            if close {
                if let Some(mut ed) = self.editor.take() {
                    if self.settings.get_bool("auto_save") && ed.saved_path.is_none() {
                        ed.save_now();
                    }
                    self.settings = ed.settings.clone();
                }
            }
        }

        // ---- ayarlar ----
        if self.settings_win.is_some() {
            let id = egui::ViewportId::from_hash_of("ea-settings");
            let builder = egui::ViewportBuilder::default()
                .with_title("Ayarlar")
                .with_app_id("ekran-alintisi-settings")
                .with_inner_size([660.0, 816.0])
                .with_min_inner_size([520.0, 420.0])
                .with_resizable(true);
            let mut close = false;
            let ic = &mut self.icons;
            let mut sw_ref = self.settings_win.as_mut();
            ctx.show_viewport_immediate(id, builder, |ui, _| {
                if let Some(sw) = sw_ref.as_mut() {
                    close = sw.draw(ui, ic);
                }
            });
            if close {
                if let Some(sw) = self.settings_win.take() {
                    if !sw.cancelled {
                        self.settings = sw.settings.clone();
                        self.settings.save();
                    }
                    if sw.palette_dirty {
                        self.palette = sw.palette;
                        theme::apply_style(ctx, &self.palette);
                    }
                }
            }
        }

        // ---- kayıt çubuğu ----
        if self.recorder.is_some() {
            let id = egui::ViewportId::from_hash_of("ea-recbar");
            let (bx, by, bw, bh) = self.recorder.as_ref().map(|r| r.bar_rect).unwrap_or((40, 40, 500, 46));
            let builder = egui::ViewportBuilder::default()
                .with_title("Ekran Alıntısı — kayıt")
                .with_decorations(false)
                .with_always_on_top()
                .with_resizable(false)
                .with_taskbar(false)
                .with_transparent(true)
                .with_inner_size([bw as f32, bh as f32])
                .with_position([bx as f32, by as f32]);
            let mut action: Option<&'static str> = None;
            let ic = &mut self.icons;
            let mut rec_ref = self.recorder.as_mut();
            ctx.show_viewport_immediate(id, builder, |ui, _| {
                if let Some(r) = rec_ref.as_mut() {
                    r.draw(ui, ic);
                    match r.status.as_str() {
                        "durdur" => action = Some("durdur"),
                        "sonlandir" => action = Some("sonlandir"),
                        "duraklat" => action = Some("duraklat"),
                        "hata" => action = Some("hata"),
                        _ => {}
                    }
                    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        action = Some("sonlandir");
                    }
                }
            });
            match action {
                Some("hata") => {
                    let e = self.recorder.take().and_then(|r| r.error).unwrap_or_default();
                    self.status = format!("Kayıt hatası: {e}");
                }
                Some("durdur") => self.stop_recording(true),
                Some("sonlandir") => self.stop_recording(false),
                Some("duraklat") => {
                    if let Some(r) = &mut self.recorder {
                        r.toggle_pause();
                    }
                }
                _ => {}
            }
        }

        // ---- video sonuç ----
        if self.video_result.is_some() {
            let id = egui::ViewportId::from_hash_of("ea-video");
            let builder = egui::ViewportBuilder::default()
                .with_title("Ekran Alıntısı — kayıt")
                .with_decorations(false)
                .with_app_id("ekran-alintisi-rs")
                .with_inner_size([560.0, 240.0]);
            let mut close = false;
            let ic = &mut self.icons;
            let mut v_ref = self.video_result.as_mut();
            ctx.show_viewport_immediate(id, builder, |ui, _| {
                if let Some(v) = v_ref.as_mut() {
                    close = v.draw(ui, ic);
                }
            });
            if close {
                self.video_result = None;
            }
        }
    }

    // ---------------------------------------------------------------- kendi görüntüsü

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
            let [w, h] = img.resolution();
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

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // geri sayım hapı kapandıktan sonra bekleyip işe başla (hap yakalanmasın)
        if let Some((t, _)) = &self.after_countdown {
            if t.elapsed() >= std::time::Duration::from_millis(320) {
                if let Some((_, next)) = self.after_countdown.take() {
                    log_event("app.countdown bitti → yakalama");
                    match next {
                        CdNext::Snip(m) => self.open_select(&m),
                        CdNext::Video(m) => self.video_now(&m),
                        CdNext::Color => self.color_now(),
                    }
                }
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(15));
            }
        }
        // tepsi menüsü durumu (kayıt denetimleri, gecikme/profil işaretleri)
        if self.settings.get_bool("tray") {
            let rec = match &self.recorder {
                Some(r) if r.in_countdown => "countdown",
                Some(r) if r.paused => "paused",
                Some(_) => "recording",
                None => "idle",
            };
            crate::tray::set_state(crate::tray::TrayState {
                rec: rec.to_string(),
                secs: self.recorder.as_ref().map(|r| r.elapsed_secs().max(0) as u64).unwrap_or(0),
                delay: self.settings.get_i64("delay"),
                profile: self.settings.get_str("profile"),
                profiles: self.settings.profile_names(),
                mode: self.settings.get_str("mode"),
            });
        }
        // ekran ve kayıt çubuğu boyutu (çubuk yerleşimi için)
        let mon = ctx.input(|i| i.viewport().monitor_size).unwrap_or(Vec2::new(1920.0, 1080.0));
        self.screen_size = (mon.x.round() as i32, mon.y.round() as i32);
        self.bar_size = recorder::bar_size(&ctx);
        // dekorasyonsuz pencere: dört kenar/köşeden yönüne göre boyutlandırma
        ui::edge_resize(&ctx, ctx.content_rect());
        // IPC komutları
        let cmds: Vec<String> = match &self.ipc_rx {
            Some(rx) => {
                let mut v = Vec::new();
                while let Ok(l) = rx.try_recv() {
                    v.push(l);
                }
                v
            }
            None => Vec::new(),
        };
        for line in cmds {
            self.handle_command(&line);
        }
        if self.quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if self.first_frame {
            self.first_frame = false;
        }
        // Ev tuşu: mod değiştir (Alt+M), gecikme (Alt+D)
        let alt_m = ctx.input(|i| i.modifiers.alt && i.key_pressed(egui::Key::M));
        let alt_d = ctx.input(|i| i.modifiers.alt && i.key_pressed(egui::Key::D));
        if alt_m {
            let order = ["rect", "freeform", "window", "full"];
            let cur = self.settings.get_str("mode");
            let i = order.iter().position(|m| *m == cur).unwrap_or(0);
            self.settings.set_str("mode", order[(i + 1) % order.len()]);
            self.settings.save();
        }
        if alt_d {
            let vals = [0i64, 1, 3, 5, 10];
            let cur = self.settings.get_i64("delay");
            let i = vals.iter().position(|v| *v == cur).unwrap_or(0);
            self.settings.set_i64("delay", vals[(i + 1) % vals.len()]);
            self.settings.save();
        }

        let p = self.palette;
        // arka plan + kenarlık (saydam kök viewport üzerinde)
        egui::Frame::new()
            .fill(p.bg())
            .stroke(Stroke::new(1.0, p.border()))
            .inner_margin(egui::Margin::same(0))
            .show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);
                self.title_bar(&ctx, ui, false);
                egui::Frame::new().inner_margin(egui::Margin { left: 12, right: 12, top: 6, bottom: 0 }).show(ui, |ui| {
                    self.toolbar(ui);
                    if self.recorder.is_some() {
                        ui.add_space(6.0);
                        self.rec_banner(ui);
                    }
                });
                // Durum çubuğu her zaman en altta sabit yükseklikte kalır (pencere kısalsa da
                // yazıları yarım görünmez); gövde kalan alanda kaydırılabilir.
                egui::Panel::bottom("ea-status-bar")
                    .frame(egui::Frame::new().inner_margin(egui::Margin { left: 14, right: 14, top: 0, bottom: 0 }))
                    .exact_size(34.0)
                    .show(ui, |ui| {
                        self.status_bar(ui);
                    });
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().inner_margin(egui::Margin { left: 24, right: 24, top: 4, bottom: 8 }))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                            self.home_body(ui);
                        });
                    });
            });
        // kayıt çubuğu eylemleri (ana penceredeki şerit düğmeleri)
        match self.status.as_str() {
            "durdur" if self.recorder.is_some() => {
                self.status = "Hazır".into();
                self.stop_recording(true);
            }
            "sonlandir" if self.recorder.is_some() => {
                self.status = "Hazır".into();
                self.stop_recording(false);
            }
            "duraklat" if self.recorder.is_some() => {
                self.status = "Hazır".into();
                if let Some(r) = &mut self.recorder {
                    r.toggle_pause();
                }
            }
            _ => {}
        }
        self.popup_menu(&ctx);
        self.child_viewports(&ctx);
        self.maybe_self_shot(&ctx);
        // Yakalama akışı bitti ve ekranda başka pencere yoksa ana pencereyi geri göster
        let flow_active = self.countdown.is_some()
            || self.after_countdown.is_some()
            || self.select.is_some()
            || self.picker.is_some()
            || self.pick_rx.is_some()
            || self.recorder.is_some()
            || self.editor.is_some()
            || self.video_result.is_some();
        if self.home_hidden && !flow_active {
            self.show_home();
        }
        if self.recorder.is_some() || self.countdown.is_some() || self.picker.is_some() || self.select.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(120));
    }
}

/// Tanıtım görseli: pencere çerçevesi + seçim + makas (Python `HeroArt` ile aynı çizim).
fn hero_art(painter: &egui::Painter, area: Rect, p: &Palette) {
    let c = area.center();
    let (cx, cy) = (c.x, c.y);
    // arka plan halkası
    painter.circle_filled(Pos2::new(cx, cy), 96.0, p.accent_alpha(p.ring_alpha));
    // pencere
    let r = Rect::from_min_size(Pos2::new(cx - 110.0, cy - 74.0), Vec2::new(220.0, 148.0));
    painter.rect(r, CornerRadius::same(10), p.hero_win(), Stroke::new(1.4, p.hero_edge()), StrokeKind::Inside);
    let y_bar = r.top() + 22.0;
    painter.line_segment([Pos2::new(r.left(), y_bar), Pos2::new(r.right(), y_bar)], Stroke::new(1.2, p.hero_bar()));
    for (i, col) in ["#ff5f57", "#febc2e", "#28c840"].iter().enumerate() {
        painter.circle_filled(Pos2::new(r.left() + 12.0 + i as f32 * 14.0 + 4.0, r.top() + 7.0 + 4.0), 4.0, theme::hex(col));
    }
    // içerik çizgileri
    for i in 0..4 {
        let y = r.top() + 42.0 + i as f32 * 20.0;
        let x2 = r.left() + if i % 2 == 0 { 185.0 } else { 150.0 };
        painter.line_segment([Pos2::new(r.left() + 18.0, y), Pos2::new(x2, y)], Stroke::new(2.4, p.hero_line()));
    }
    // seçim dikdörtgeni
    let sel = Rect::from_min_size(Pos2::new(cx - 42.0, cy - 6.0), Vec2::new(118.0, 70.0));
    painter.rect(sel, CornerRadius::same(0), p.accent_alpha(p.sel_alpha), Stroke::new(2.2, p.accent()), StrokeKind::Inside);
    for pt in [sel.left_top(), sel.right_top(), sel.left_bottom(), sel.right_bottom()] {
        painter.circle_filled(pt, 4.0, Color32::WHITE);
    }
    // makas
    let sc = Stroke::new(3.4, Color32::WHITE);
    painter.line_segment([Pos2::new(cx + 52.0, cy + 34.0), Pos2::new(cx + 92.0, cy + 74.0)], sc);
    painter.circle_stroke(Pos2::new(cx + 47.0, cy + 35.0), 11.0, sc);
    painter.circle_stroke(Pos2::new(cx + 89.0, cy + 71.0), 11.0, sc);
}

/// Geriye dönük uyum: eski `crate::app::install_fonts` çağrıları.
pub fn install_fonts(ctx: &egui::Context) {
    ui::install_fonts(ctx);
}


#[cfg(test)]
mod menu_guard_tests {
    use super::*;

    /// Menü, açan tıklamanın bitişiyle aynı karede `any_click()` = true görür.
    /// Bu yüzden "dışarı tıklama" denetimi açıldığı karede atlanmalı (fresh koruması).
    #[test]
    fn click_frame_sets_any_click_so_guard_is_required() {
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0));
        let c = Pos2::new(40.0, 20.0);
        let mut clicked = false;
        let mut any_click_on_click_frame = false;
        let mut any_click_next_frame = true;
        let mut run = |events: Vec<egui::Event>, t: f64, is_click_frame: bool, is_next: bool| {
            let ri = egui::RawInput {
                screen_rect: Some(screen),
                time: Some(t),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(ri, |ui| {
                let r = ui.allocate_response(Vec2::new(80.0, 30.0), egui::Sense::click());
                if r.clicked() {
                    clicked = true;
                }
                let ac = ui.input(|i| i.pointer.any_click());
                if is_click_frame {
                    any_click_on_click_frame = ac;
                }
                if is_next {
                    any_click_next_frame = ac;
                }
            });
            out.textures_delta.clear();
        };
        // 0. kare: widget yerleşsin
        run(vec![], -0.1, false, false);
        // işaretçiyi taşı
        run(vec![egui::Event::PointerMoved(c)], 0.0, false, false);
        // bas
        run(
            vec![egui::Event::PointerButton {
                pos: c,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
            0.02,
            false,
            false,
        );
        // bırak → tıklama burada tamamlanır (menü bu karede açılır)
        run(
            vec![egui::Event::PointerButton {
                pos: c,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
            0.05,
            true,
            false,
        );
        // sonraki kare: olay yok
        run(vec![], 0.1, false, true);
        assert!(clicked, "tıklama algılanmadı");
        assert!(any_click_on_click_frame, "tıklama karesinde any_click true olmalı");
        assert!(!any_click_next_frame, "sonraki karede any_click false olmalı");
    }
}
