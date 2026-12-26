//! Ayarlar penceresi — Python `app/settings_dialog.py` ile aynı düzen:
//! başlık, profil çubuğu (Profil + Kaydet/Yeni…/Sil), sağa yaslanmış etiketli form
//! (Görünüm, Kaydetme, Dosya adı öneki, Yakalama, klasörler, HTML, Pano, video, OCR,
//! Tepsi, Renk seçici), kısayol bilgisi + "Kısayolları düzenle…",
//! "GNOME kısayollarını kur" + durum, İptal / Tamam.

use crate::config::{self, Settings};
use crate::hotkeys;
use crate::theme::{self, Palette};
use crate::ui::{self, BtnState, Icons, Kind};
use eframe::egui::{self, Align, Color32, FontId, Layout, Pos2, Rect, RichText, Stroke, Vec2};

/// Uygulama içi kısayollar — Python `app/shortcuts.py` ile aynı kimlikler ve varsayılanlar.
pub const KEY_GROUPS: &[(&str, &str, &[(&str, &str, &str)])] = &[
    (
        "edit",
        "Düzenleyici",
        &[
            ("copy", "Kopyala", "Ctrl+C"),
            ("save", "Kaydet", "Ctrl+S"),
            ("save_as", "Farklı kaydet", "Ctrl+Shift+S"),
            ("undo", "Geri al", "Ctrl+Z"),
            ("redo", "Yinele", "Ctrl+Y"),
            ("redo_alt", "Yinele (alternatif)", "Ctrl+Shift+Z"),
            ("new_snip", "Aynı modda yeni alıntı", "Alt+N"),
            ("fit", "Pencereye sığdır", "Ctrl+0"),
            ("zoom_100", "Gerçek boyut (%100)", "Ctrl+1"),
            ("zoom_in", "Yakınlaştır", "Ctrl+="),
            ("zoom_out", "Uzaklaştır", "Ctrl+-"),
            ("delete", "Seçileni sil", "Delete"),
            ("escape", "Kırpmayı iptal / seçimi bırak", "Esc"),
            ("shortcuts_help", "Kısayollar penceresi", "F1"),
        ],
    ),
    (
        "video",
        "Video oynatıcı",
        &[
            ("v_play", "Oynat / duraklat", "Space"),
            ("v_mute", "Sessize al / aç", "M"),
            ("v_gif", "GIF olarak kaydet", "Ctrl+G"),
            ("v_save_as", "Farklı biçimde kaydet", "Ctrl+Shift+S"),
            ("v_left", "2 sn geri sar", "Left"),
            ("v_right", "2 sn ileri sar", "Right"),
            ("v_close", "Pencereyi kapat", "Escape"),
        ],
    ),
    (
        "overlay",
        "Seçim katmanı",
        &[
            ("o_quick", "Hızlı işaretlemeyi aç/kapat", "Ctrl+E"),
            ("o_mode", "Alıntı modunu değiştir", "Alt+M"),
            ("o_capture", "Hızlı işaretlemeyi yakala", "Ctrl+Enter"),
            ("o_save", "Hızlı işaretlemeyi kaydet", "Ctrl+S"),
            ("o_copy", "Hızlı işaretlemeyi kopyala", "Ctrl+C"),
            ("o_undo", "Hızlı işaretlemede geri al", "Ctrl+Z"),
            ("o_redo", "Hızlı işaretlemede yinele", "Ctrl+Y"),
        ],
    ),
    (
        "system",
        "Sistem (GNOME · Meta = Super tuşu)",
        &[
            ("sys_snip", "Ekran alıntısı (tüm masaüstü)", "Meta+Shift+S"),
            ("sys_video", "Ekran kaydı (tüm masaüstü)", "Meta+Shift+R"),
            ("sys_color", "Renk seçici (tüm masaüstü)", "Meta+Shift+C"),
        ],
    ),
];

pub fn key_default(sid: &str) -> &'static str {
    for (_, _, items) in KEY_GROUPS {
        for (id, _, def) in *items {
            if *id == sid {
                return def;
            }
        }
    }
    ""
}

pub fn key_label(sid: &str) -> &'static str {
    for (_, _, items) in KEY_GROUPS {
        for (id, label, _) in *items {
            if *id == sid {
                return label;
            }
        }
    }
    ""
}

const THEMES: [(&str, &str); 3] = [("dark", "Koyu"), ("light", "Açık"), ("auto", "Otomatik (sistem)")];
const FPS: [&str; 3] = ["15", "30", "60"];
const VFMTS: [(&str, &str); 5] = [
    ("mp4", "MP4 · H.264 + AAC (varsayılan)"),
    ("webm", "WebM · VP8 + Opus"),
    ("mkv", "MKV · H.264 + AAC"),
    ("mov", "MOV · H.264 + AAC"),
    ("avi", "AVI · MPEG-4"),
];
const AUDIO: [&str; 4] = ["none", "mic", "system", "both"];
const OCRS: [(&str, &str); 3] = [("tr", "Türkçe"), ("en", "İngilizce"), ("tr,en", "Türkçe + İngilizce")];
const CMODES: [(&str, &str); 4] = [
    ("live", "Canlı kod göstergesi (saydam)"),
    ("stream", "Canlı akış (hareketli içerik · daha çok CPU)"),
    ("gnome", "GNOME saydam seçici"),
    ("loupe", "Mercek (sessiz kare)"),
];

/// Sekmeler — Windows Snipping Tool ve GNOME `AdwPreferencesPage` gibi konuya göre gruplar.
const TABS: [&str; 5] = ["Genel", "Görünüm", "Alıntı", "Video", "Kısayollar"];

pub struct SettingsWindow {
    pub settings: Settings,
    pub palette: Palette,
    pub close: bool,
    pub status: String,
    pub palette_dirty: bool,
    pub cancelled: bool,
    palette_theme: Option<String>,
    combo_open: Option<(&'static str, Pos2)>,
    combo_opened_frame: u64,
    keys_open: bool,
    keys_status: String,
    profile_hint: String,
    hotkey_state: String,
    key_edits: Vec<(String, String)>,
    new_profile_mode: bool,
    new_name: String,
    tab: usize,
}

impl SettingsWindow {
    pub fn new(settings: Settings, palette: Palette) -> Self {
        let theme_at_open = settings.get_str("theme");
        let mut w = Self {
            settings,
            palette,
            close: false,
            status: String::new(),
            palette_dirty: false,
            cancelled: false,
            palette_theme: Some(theme_at_open),
            combo_open: None,
            combo_opened_frame: 0,
            keys_open: false,
            keys_status: String::new(),
            profile_hint: String::new(),
            hotkey_state: String::new(),
            key_edits: vec![],
            new_profile_mode: false,
            new_name: String::new(),
            tab: 0,
        };
        w.refresh_labels();
        w
    }

    fn refresh_labels(&mut self) {
        let cur = self.settings.get_str("profile");
        self.profile_hint = if cur == config::DEFAULT_PROFILE {
            "Varsayılan fabrika ayarlarıdır. Diğer profiller kayıtlı ayar kümesidir; seçince tüm ayarlar profilden gelir.".into()
        } else {
            format!("'{cur}' profili etkin — değişiklikler bu profile kaydedilir.")
        };
        let mut parts = vec![];
        for sid in ["sys_snip", "sys_video", "sys_color"] {
            let seq = if self.settings.has_key(sid) { self.settings.get_key(sid) } else { key_default(sid).to_string() };
            parts.push(format!("{} {}", hotkeys::pretty(&seq), key_label(sid)));
        }
        self.hotkey_state = format!("Sistem kısayolları:  {}", parts.join(" · "));
        let st = hotkeys::status(Some(&self.settings));
        let n = st.iter().filter(|(_, v)| *v).count();
        self.keys_status = format!("{n}/{} GNOME kısayolu kurulu", st.len());
    }

    fn reset_key_edits(&mut self) {
        self.key_edits.clear();
        for (_, _, items) in KEY_GROUPS {
            for (sid, _, def) in *items {
                let val = if self.settings.has_key(sid) { self.settings.get_key(sid) } else { def.to_string() };
                self.key_edits.push((sid.to_string(), val));
            }
        }
    }

    fn row_label(ui: &mut egui::Ui, p: &Palette, text: &str) {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(text).font(ui::font(13.0)).color(p.text2()));
        });
    }

    fn combo_ctl(&mut self, ui: &mut egui::Ui, ic: &mut Icons, kind: &'static str, text: &str, width: f32) {
        let p = self.palette;
        let open = matches!(self.combo_open.as_ref().map(|c| c.0), Some(k) if k == kind);
        let resp = ui::combo(ui, ic, &p, None, text, width, open, BtnState::on());
        if resp.clicked() {
            self.combo_open = Some((kind, resp.rect.left_bottom() + Vec2::new(0.0, 2.0)));
            self.combo_opened_frame = ui.ctx().cumulative_frame_nr();
        }
    }

    fn checkbox_ctl(&mut self, ui: &mut egui::Ui, ic: &mut Icons, label: &str, key: &str) {
        let p = self.palette;
        let cur = self.settings.get_bool(key);
        if ui::checkbox(ui, ic, &p, label, cur).clicked() {
            self.settings.set_bool(key, !cur);
        }
    }

    fn section_title(ui: &mut egui::Ui, p: &Palette, text: &str) {
        ui.add_space(4.0);
        ui.label(RichText::new(text).font(ui::bold(13.0)).color(p.accent()));
    }

    /// Genel sekmesi: profil seçimi / kaydet / yeni / sil.
    fn profile_controls(&mut self, ui: &mut egui::Ui, ic: &mut Icons) {
        let p = self.palette;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 0.0);
            ui.label(RichText::new("Profil").font(ui::font(13.0)).color(p.text2()));
            let cur = self.settings.get_str("profile");
            self.combo_ctl(ui, ic, "profile", &cur, 210.0);
            if ui::button(ui, ic, &p, Some("save"), "Kaydet", Kind::Normal, BtnState::on())
                .on_hover_text("Bu penceredeki ayarları seçili profile yaz")
                .clicked()
            {
                let name = self.settings.get_str("profile");
                if name == config::DEFAULT_PROFILE {
                    self.profile_hint = "Varsayılan profil fabrika ayarlarıdır. Değişiklikleri saklamak için 'Yeni…' ile bir profil oluşturun.".into();
                } else {
                    let n = self.settings.save_profile(&name);
                    self.profile_hint = format!("'{n}' profiline kaydedildi.");
                }
            }
            if ui::button(ui, ic, &p, Some("new"), "Yeni…", Kind::Normal, BtnState::on())
                .on_hover_text("Yeni bir profil oluştur")
                .clicked()
            {
                self.new_profile_mode = true;
                self.new_name.clear();
            }
            let is_def = self.settings.get_str("profile") == config::DEFAULT_PROFILE;
            if ui::button(ui, ic, &p, Some("eraser"), "Sil", Kind::Normal, BtnState::checked(false))
                .on_hover_text("Seçili profili sil (Varsayılan silinemez)")
                .clicked()
                && !is_def
            {
                let name = self.settings.get_str("profile");
                if self.settings.delete_profile(&name) {
                    self.status = format!("Profil silindi: {name}");
                    self.refresh_labels();
                }
            }
        });
        if self.new_profile_mode {
            ui.horizontal(|ui| {
                ui.add_space(52.0);
                let r = ui::text_field(ui, &p, &mut self.new_name, 200.0, "Profil adı");
                let go = ui.input(|i| i.key_pressed(egui::Key::Enter)) || r.lost_focus();
                if ui::button(ui, ic, &p, Some("check"), "Oluştur", Kind::Accent, BtnState::on()).clicked() || go {
                    let n = self.new_name.trim().to_string();
                    self.new_profile_mode = false;
                    if n.is_empty() || n == config::DEFAULT_PROFILE {
                        self.profile_hint = "'Varsayılan' ayrılmış bir addır.".into();
                    } else {
                        let saved = self.settings.save_profile(&n);
                        self.profile_hint = format!("'{saved}' profili kaydedildi ({} profil).", self.settings.profile_names().len().saturating_sub(1));
                        self.refresh_labels();
                    }
                }
                if ui::button(ui, ic, &p, None, "Vazgeç", Kind::Flat, BtnState::on()).clicked() {
                    self.new_profile_mode = false;
                }
            });
        }
        ui.label(RichText::new(&self.profile_hint).font(ui::font(12.0)).color(p.text3()));
    }

    pub fn draw(&mut self, ui: &mut egui::Ui, ic: &mut Icons) -> bool {
        let p = self.palette;
        let ctx = ui.ctx().clone();
        egui::Frame::new()
            .fill(p.bg())
            .stroke(Stroke::new(1.0, p.border()))
            .inner_margin(egui::Margin { left: 20, right: 20, top: 18, bottom: 16 })
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 10.0);
                ui.label(RichText::new("Ekran Alıntısı Aracı ayarları").font(ui::bold(18.0)).color(p.text()));
                if self.keys_open {
                    self.keys_panel(ui, ic);
                    return;
                }
                // ---- sekmeler: konuya göre gruplanmış sayfalar ----
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(4.0, 0.0);
                    for (i, name) in TABS.iter().enumerate() {
                        if ui::button(ui, ic, &p, None, name, Kind::Flat, BtnState::checked(self.tab == i)).clicked() {
                            self.tab = i;
                        }
                    }
                });
                ui.separator();
                let tab = self.tab.min(TABS.len() - 1);
                let page_h = (ui.available_height() - 116.0).max(160.0);
                egui::ScrollArea::vertical().max_height(page_h).auto_shrink([false, false]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                    let lab_w = 186.0;
                    let form = |ui: &mut egui::Ui, label: &str, add: &mut dyn FnMut(&mut egui::Ui)| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(12.0, 0.0);
                            ui.allocate_ui_with_layout(Vec2::new(lab_w, 26.0), Layout::right_to_left(Align::Center), |ui| {
                                ui.label(RichText::new(label).font(ui::font(13.0)).color(p.text2()));
                            });
                            add(ui);
                        });
                    };
                    match tab {
                        1 => {
                            // ---- Görünüm ----
                            Self::section_title(ui, &p, "Uygulama görünümü");
                            form(ui, "Tema", &mut |ui| {
                                let cur = self.settings.get_str("theme");
                                let lbl = THEMES.iter().find(|(c, _)| *c == cur).map(|(_, l)| *l).unwrap_or("Otomatik (sistem)");
                                self.combo_ctl(ui, ic, "theme", lbl, 260.0);
                            });
                            Self::section_title(ui, &p, "Sistem");
                            form(ui, "Tepsi", &mut |ui| {
                                let cur = self.settings.get_bool("tray");
                                if ui::checkbox(ui, ic, &p, "Sistem tepsisinde simge göster", cur).clicked() {
                                    self.settings.set_bool("tray", !cur);
                                }
                            });
                        }
                        2 => {
                            // ---- Alıntı ----
                            Self::section_title(ui, &p, "Kaydetme");
                            form(ui, "Kaydetme", &mut |ui| {
                                let cur = self.settings.get_bool("auto_save");
                                if ui::checkbox(ui, ic, &p, "Ekran alıntılarını otomatik kaydet", cur).clicked() {
                                    self.settings.set_bool("auto_save", !cur);
                                }
                            });
                            form(ui, "Dosya adı öneki", &mut |ui| {
                                let mut v = self.settings.get_str("name_prefix");
                                let r = ui::text_field(ui, &p, &mut v, 260.0, "Boş: yalnız tarih-saat (2026-12-23 19-28-58)");
                                if r.changed() {
                                    self.settings.set_str("name_prefix", v.trim());
                                }
                            });
                            form(ui, "Ekran alıntıları klasörü", &mut |ui| {
                                let mut v = self.settings.get_str("snips_dir");
                                let r = ui::text_field(ui, &p, &mut v, 236.0, "");
                                if r.changed() && !v.trim().is_empty() {
                                    self.settings.set_str("snips_dir", v.trim());
                                }
                                if ui::button(ui, ic, &p, None, "Gözat…", Kind::Normal, BtnState::on()).clicked() {
                                    self.browse("snips_dir");
                                }
                            });
                            Self::section_title(ui, &p, "Yakalama ve pano");
                            form(ui, "Yakalama", &mut |ui| {
                                let cur = self.settings.get_bool("silent_capture");
                                if ui::checkbox(ui, ic, &p, "Sessiz yakalama (fotoğraf efekti ve deklanşör sesi yok)", cur).clicked() {
                                    self.settings.set_bool("silent_capture", !cur);
                                }
                            });
                            form(ui, "Pano", &mut |ui| {
                                let cur = self.settings.get_bool("copy_to_clipboard");
                                if ui::checkbox(ui, ic, &p, "Yakalanan görüntüyü panoya kopyala", cur).clicked() {
                                    self.settings.set_bool("copy_to_clipboard", !cur);
                                }
                            });
                            Self::section_title(ui, &p, "Çıktı ve metin");
                            form(ui, "HTML", &mut |ui| {
                                let cur = self.settings.get_bool("html_add_url");
                                if ui::checkbox(ui, ic, &p, "Ekran alıntılarının altına URL ekle (yalnızca HTML)", cur).clicked() {
                                    self.settings.set_bool("html_add_url", !cur);
                                }
                            });
                            form(ui, "OCR dili", &mut |ui| {
                                let cur = self.settings.get_str("ocr_lang");
                                let lbl = OCRS.iter().find(|(c, _)| *c == cur).map(|(_, l)| *l).unwrap_or(OCRS[0].1);
                                self.combo_ctl(ui, ic, "ocr", lbl, 180.0);
                            });
                        }
                        3 => {
                            // ---- Video (ekran kaydı) ----
                            Self::section_title(ui, &p, "Kayıt");
                            form(ui, "Video kare hızı", &mut |ui| {
                                let cur = self.settings.get_i64("video_fps").to_string();
                                self.combo_ctl(ui, ic, "fps", &format!("{cur} kare/sn"), 180.0);
                            });
                            form(ui, "Video biçimi", &mut |ui| {
                                let cur = self.settings.get_str("video_format");
                                let lbl = VFMTS.iter().find(|(c, _)| *c == cur).map(|(_, l)| *l).unwrap_or(VFMTS[0].1);
                                self.combo_ctl(ui, ic, "vfmt", lbl, 260.0);
                            });
                            form(ui, "Video sesi", &mut |ui| {
                                let cur = self.settings.get_str("audio_source");
                                self.combo_ctl(ui, ic, "audio", config::audio_source_label(&cur), 260.0);
                            });
                            Self::section_title(ui, &p, "Kayıt klasörü");
                            form(ui, "Video kayıtları klasörü", &mut |ui| {
                                let mut v = self.settings.get_str("videos_dir");
                                let r = ui::text_field(ui, &p, &mut v, 236.0, "");
                                if r.changed() && !v.trim().is_empty() {
                                    self.settings.set_str("videos_dir", v.trim());
                                }
                                if ui::button(ui, ic, &p, None, "Gözat…", Kind::Normal, BtnState::on()).clicked() {
                                    self.browse("videos_dir");
                                }
                            });
                        }
                        4 => {
                            // ---- Kısayollar ----
                            Self::section_title(ui, &p, "Klavye kısayolları");
                            ui.label(RichText::new(&self.hotkey_state).font(ui::font(12.0)).color(p.text3()));
                            ui.horizontal(|ui| {
                                if ui::button(ui, ic, &p, Some("text"), "Kısayolları düzenle…", Kind::Normal, BtnState::on()).clicked() {
                                    self.reset_key_edits();
                                    self.keys_open = true;
                                }
                            });
                            Self::section_title(ui, &p, "GNOME sistem kısayolları");
                            ui.horizontal(|ui| {
                                if ui::button(ui, ic, &p, Some("settings"), "GNOME kısayollarını kur", Kind::Normal, BtnState::on()).clicked() {
                                    let (ok, errs, off) = hotkeys::install(Some(&self.settings));
                                    let _ = (ok, off);
                                    self.refresh_labels();
                                    if !errs.is_empty() {
                                        self.status = format!("Bazı kısayollar kurulamadı: {}", errs.join("; ").chars().take(120).collect::<String>());
                                    } else {
                                        self.status = "Kısayollar kuruldu.".into();
                                    }
                                }
                                ui.label(RichText::new(&self.keys_status).font(ui::font(12.0)).color(p.text3()));
                            });
                            if !self.status.is_empty() {
                                ui.label(RichText::new(&self.status).font(ui::font(12.0)).color(p.text3()));
                            }
                        }
                        _ => {
                            // ---- Genel ----
                            Self::section_title(ui, &p, "Profil");
                            self.profile_controls(ui, ic);
                            Self::section_title(ui, &p, "Renk seçici");
                            form(ui, "Renk seçici", &mut |ui| {
                                let cur = self.settings.get_str("color_mode");
                                let lbl = CMODES.iter().find(|(c, _)| *c == cur).map(|(_, l)| *l).unwrap_or(CMODES[0].1);
                                self.combo_ctl(ui, ic, "cmode", lbl, 300.0);
                            });
                        }
                    }
                });
                ui.add_space(2.0);
                // ---- alt düğmeler ----
                ui.separator();
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 0.0);
                    if ui::button(ui, ic, &p, Some("check"), "Tamam", Kind::Accent, BtnState::on()).clicked() {
                        self.apply();
                        self.close = true;
                    }
                    if ui::button(ui, ic, &p, None, "İptal", Kind::Normal, BtnState::on()).clicked() {
                        self.close = true;
                        self.cancelled = true;
                    }
                });
            });
        self.combo_popup(&ctx, ic);
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.combo_open.is_some() {
                self.combo_open = None;
            } else if self.keys_open {
                self.keys_open = false;
            } else {
                self.close = true;
                self.cancelled = true;
            }
        }
        self.close
    }

    fn apply(&mut self) {
        self.settings.save();
        if let Some(prev) = &self.palette_theme {
            if *prev != self.settings.get_str("theme") {
                let t = self.settings.get_str("theme");
                self.palette = theme::resolve(&t);
                self.palette_dirty = true;
            }
        }
    }

    fn browse(&mut self, key: &str) {
        let cur = self.settings.get_str(key);
        let title = if key == "snips_dir" { "Ekran alıntıları klasörü" } else { "Video kayıtları klasörü" };
        if let Some(dir) = rfd_pick_folder(title, &cur) {
            self.settings.set_str(key, &dir);
        }
    }

    fn keys_panel(&mut self, ui: &mut egui::Ui, ic: &mut Icons) {
        let p = self.palette;
        ui.label(RichText::new("Klavye kısayolları").font(ui::bold(14.0)).color(p.text2()));
        ui.label(RichText::new("Bir eylemin kısayolunu değiştirin; boş bırakırsanız o kısayol kapanır.").font(ui::font(12.0)).color(p.text3()));
        egui::ScrollArea::vertical().max_height(520.0).auto_shrink([false, false]).show(ui, |ui| {
            let mut idx = 0usize;
            for (_, gname, items) in KEY_GROUPS {
                ui.add_space(4.0);
                ui.label(RichText::new(*gname).font(ui::bold(13.0)).color(p.accent()));
                for (sid, label, _) in *items {
                    if idx >= self.key_edits.len() {
                        break;
                    }
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(10.0, 0.0);
                        ui.allocate_ui_with_layout(Vec2::new(200.0, 26.0), Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(*label).font(ui::font(13.0)).color(p.text2()));
                        });
                        let mut v = self.key_edits[idx].1.clone();
                        if ui::text_field(ui, &p, &mut v, 160.0, "").changed() {
                            self.key_edits[idx].1 = v;
                        }
                        let _ = sid;
                    });
                    idx += 1;
                }
            }
        });
        ui.separator();
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 0.0);
            if ui::button(ui, ic, &p, Some("check"), "Tamam", Kind::Accent, BtnState::on()).clicked() {
                for (sid, val) in self.key_edits.clone() {
                    let def = key_default(&sid);
                    if val.trim() == def {
                        self.settings.remove_key(&sid);
                    } else {
                        self.settings.set_key(&sid, val.trim());
                    }
                }
                self.settings.save();
                self.refresh_labels();
                self.keys_open = false;
            }
            if ui::button(ui, ic, &p, None, "İptal", Kind::Normal, BtnState::on()).clicked() {
                self.keys_open = false;
            }
            if ui::button(ui, ic, &p, Some("repeat"), "Varsayılanlar", Kind::Normal, BtnState::on()).clicked() {
                for (i, (sid, _)) in self.key_edits.clone().iter().enumerate() {
                    self.key_edits[i].1 = key_default(sid).to_string();
                }
            }
        });
    }

    /// Açılır kutu menüsü (profil, görünüm, fps, biçim, ses, OCR, renk seçici).
    fn combo_popup(&mut self, ctx: &egui::Context, ic: &mut Icons) {
        let Some((kind, pos)) = self.combo_open else { return };
        let p = self.palette;
        let mut pick: Option<String> = None;
        let mut items: Vec<(String, String)> = vec![];
        let cur = match kind {
            "profile" => {
                let c = self.settings.get_str("profile");
                for n in self.settings.profile_names() {
                    items.push((n.clone(), n));
                }
                c
            }
            "theme" => {
                for (c, l) in THEMES {
                    items.push((c.to_string(), l.to_string()));
                }
                self.settings.get_str("theme")
            }
            "fps" => {
                for f in FPS {
                    items.push((f.to_string(), format!("{f} kare/sn")));
                }
                self.settings.get_i64("video_fps").to_string()
            }
            "vfmt" => {
                for (c, l) in VFMTS {
                    items.push((c.to_string(), l.to_string()));
                }
                self.settings.get_str("video_format")
            }
            "audio" => {
                for c in AUDIO {
                    items.push((c.to_string(), config::audio_source_label(c).to_string()));
                }
                self.settings.get_str("audio_source")
            }
            "ocr" => {
                for (c, l) in OCRS {
                    items.push((c.to_string(), l.to_string()));
                }
                self.settings.get_str("ocr_lang")
            }
            "cmode" => {
                for (c, l) in CMODES {
                    items.push((c.to_string(), l.to_string()));
                }
                self.settings.get_str("color_mode")
            }
            _ => return,
        };
        let labels: Vec<&str> = items.iter().map(|(_, l)| l.as_str()).collect();
        let fit = ui::menu_fit_width(ctx, &labels, 200.0);
        let w = fit - 10.0;
        let scr = ctx.content_rect();
        let pos = Pos2::new(pos.x.min((scr.right() - fit - 10.0).max(scr.left() + 4.0)), pos.y.min((scr.bottom() - 60.0).max(scr.top() + 4.0)));
        let area = egui::Area::new(egui::Id::unique("ea-set-combo")).order(egui::Order::Foreground).fixed_pos(pos).show(ctx, |ui| {
            ui::menu_frame(ui, &p, |ui| {
                for (val, lbl) in &items {
                    if ui::menu_item(ui, ic, &p, lbl, None, *val == cur, true, w).clicked() {
                        pick = Some(val.clone());
                    }
                }
            });
        });
        let rect = area.response.rect;
        if let Some(v) = pick {
            self.combo_open = None;
            match kind {
                "profile" => {
                    if self.settings.select_profile(&v) {
                        self.status = format!("Profil: {v}");
                    }
                    self.refresh_labels();
                }
                "theme" => {
                    self.settings.set_str("theme", &v);
                    self.palette = theme::resolve(&v);
                    self.palette_dirty = true;
                }
                "fps" => {
                    self.settings.set_i64("video_fps", v.parse().unwrap_or(30));
                }
                "vfmt" => self.settings.set_str("video_format", &v),
                "audio" => self.settings.set_str("audio_source", &v),
                "ocr" => self.settings.set_str("ocr_lang", &v),
                "cmode" => {
                    self.settings.set_str("color_mode", &v);
                    let native = v != "loupe";
                    self.settings.set_bool("color_native", native);
                }
                _ => {}
            }
            return;
        }
        let pointer = ctx.input(|i| i.pointer.interact_pos()).unwrap_or(Pos2::ZERO);
        // Açıldığı karedeki tıklama "dışarı tıklama" sayılmasın.
        let fresh = ctx.cumulative_frame_nr() <= self.combo_opened_frame;
        let clicked_out = !fresh && ctx.input(|i| i.pointer.any_click()) && !rect.contains(pointer);
        if clicked_out || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.combo_open = None;
        }
    }
}

/// Klasör seçme penceresi (zenity varsa onu kullanır, yoksa basit bir egui penceresi açmaz — mevcut değeri döndürür).
fn rfd_pick_folder(title: &str, current: &str) -> Option<String> {
    let out = std::process::Command::new("zenity")
        .args(["--file-selection", "--directory", "--title", title, "--filename", &format!("{}/", current.trim_end_matches('/'))])
        .output()
        .ok()?;
    if out.status.success() {
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !s.is_empty() {
            return Some(s);
        }
    }
    None
}

#[allow(dead_code)]
fn _unused(_: Color32, _: FontId, _: Rect) {}


#[cfg(test)]
mod tab_tests {
    use super::*;

    #[test]
    fn all_tabs_render_and_are_grouped() {
        // Sekmeler konuya göre: Genel · Görünüm · Alıntı · Video · Kısayollar
        assert_eq!(TABS, ["Genel", "Görünüm", "Alıntı", "Video", "Kısayollar"]);
        let ctx = egui::Context::default();
        crate::ui::install_fonts(&ctx);
        let mut ic = Icons::new();
        for tab in 0..TABS.len() {
            let mut w = SettingsWindow::new(Settings::default(), crate::theme::resolve("dark"));
            w.tab = tab;
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(660.0, 816.0))),
                ..Default::default()
            };
            let mut out = ctx.run_ui(raw, |ui| {
                egui::CentralPanel::default().show_inside(ui, |ui| {
                    w.draw(ui, &mut ic);
                });
            });
            out.textures_delta.clear(); // başsız test: doku deltaları uygulanmıyor
            // ilk karede ikon dokuları üretilir; ikinci kare tüm sekmeleri çizilmiş sayar
            let raw2 = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(660.0, 816.0))),
                ..Default::default()
            };
            let mut out2 = ctx.run_ui(raw2, |ui| {
                egui::CentralPanel::default().show_inside(ui, |ui| {
                    w.draw(ui, &mut ic);
                });
            });
            out2.textures_delta.clear();
        }
    }
}
