//! Windows 11 (Fluent) teması — Koyu / Açık / Otomatik (sistem) paletleri.
//!
//! Python sürümündeki `app/theme.py` paletiyle aynı renk adları ve değerleri.

use eframe::egui::Color32;

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub name: &'static str,
    pub bg: u32,
    pub surface: u32,
    pub surface2: u32,
    pub surface3: u32,
    pub border: u32,
    pub border_strong: u32,
    pub text: u32,
    pub text2: u32,
    pub text3: u32,
    pub accent: u32,
    pub accent_pressed: u32,
    pub accent_text: u32,
    pub hover: u32,
    pub pressed: u32,
    pub danger: u32,
    pub input: u32,
    pub disabled: u32,
    pub disabled_bg: u32,
    pub badge_bg: u32,
    pub recbar_bg: u32,
    pub icon: u32,
    pub canvas_bg: u32,
    pub canvas_frame: u32,
    pub handle: u32,
    pub handle_hover: u32,
    pub slider_border: u32,
    pub checker_a: u32,
    pub checker_b: u32,
    pub hero_win: u32,
    pub hero_bar: u32,
    pub hero_line: u32,
    pub hero_edge: u32,
    pub ring_alpha: u8,
    pub sel_alpha: u8,
}

pub const DARK: Palette = Palette {
    name: "dark",
    bg: 0x202020,
    surface: 0x2b2b2b,
    surface2: 0x333333,
    surface3: 0x3a3a3a,
    border: 0x3d3d3d,
    border_strong: 0x525252,
    text: 0xffffff,
    text2: 0xc8c8c8,
    text3: 0x9b9b9b,
    accent: 0x60cdff,
    accent_pressed: 0x4bb8e8,
    accent_text: 0x0a0a0a,
    hover: 0x3a3a3a,
    pressed: 0x474747,
    danger: 0xff6b6b,
    input: 0x2a2a2a,
    disabled: 0x6e6e6e,
    disabled_bg: 0x2a2a2a,
    badge_bg: 0x1e1e1e,
    recbar_bg: 0x1c1c1c,
    icon: 0xeaeaea,
    canvas_bg: 0x1b1b1b,
    canvas_frame: 0x2e2e2e,
    handle: 0x5a5a5a,
    handle_hover: 0x6f6f6f,
    slider_border: 0x555555,
    checker_a: 0x3a3a3a,
    checker_b: 0x4a4a4a,
    hero_win: 0x2b2b2b,
    hero_bar: 0x3d3d3d,
    hero_line: 0x454545,
    hero_edge: 0x5a5a5a,
    ring_alpha: 26,
    sel_alpha: 34,
};

pub const LIGHT: Palette = Palette {
    name: "light",
    bg: 0xf3f3f3,
    surface: 0xffffff,
    surface2: 0xfbfbfb,
    surface3: 0xebebeb,
    border: 0xe2e2e2,
    border_strong: 0xc4c4c4,
    text: 0x1b1b1b,
    text2: 0x3b3b3b,
    text3: 0x666666,
    accent: 0x005fb8,
    accent_pressed: 0x004f9c,
    accent_text: 0xffffff,
    hover: 0xe9e9e9,
    pressed: 0xdcdcdc,
    danger: 0xc42b1c,
    input: 0xffffff,
    disabled: 0xa0a0a0,
    disabled_bg: 0xefefef,
    badge_bg: 0xececec,
    recbar_bg: 0xffffff,
    icon: 0x2b2b2b,
    canvas_bg: 0xdcdcdc,
    canvas_frame: 0xc9c9c9,
    handle: 0xb4b4b4,
    handle_hover: 0x8f8f8f,
    slider_border: 0x9a9a9a,
    checker_a: 0xe9e9e9,
    checker_b: 0xf7f7f7,
    hero_win: 0xffffff,
    hero_bar: 0xececec,
    hero_line: 0xd0d0d0,
    hero_edge: 0xb3b3b3,
    ring_alpha: 30,
    sel_alpha: 40,
};

pub fn theme_label(t: &str) -> &'static str {
    match t {
        "dark" => "Koyu",
        "light" => "Açık",
        _ => "Otomatik (sistem)",
    }
}

/// Sistemin renk şeması: `gsettings` `color-scheme` → "prefer-dark" ise koyu.
pub fn system_is_dark() -> bool {
    let out = std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "color-scheme"])
        .output();
    match out {
        Ok(o) => String::from_utf8_lossy(&o.stdout).contains("prefer-dark"),
        Err(_) => true,
    }
}

/// `theme` ayarına göre etkin palet: "dark" | "light" | "auto".
pub fn resolve(theme: &str) -> Palette {
    match theme {
        "dark" => DARK,
        "light" => LIGHT,
        _ => {
            if system_is_dark() {
                DARK
            } else {
                LIGHT
            }
        }
    }
}

pub fn color(hex: u32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        ((hex >> 16) & 0xff) as u8,
        ((hex >> 8) & 0xff) as u8,
        (hex & 0xff) as u8,
        255,
    )
}

/// "#rrggbb" dizgesini renge çevirir.
pub fn hex(s: &str) -> Color32 {
    let h = s.trim_start_matches('#');
    let v = u32::from_str_radix(h, 16).unwrap_or(0);
    color(v)
}

pub fn color_alpha(hex: u32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(
        ((hex >> 16) & 0xff) as u8,
        ((hex >> 8) & 0xff) as u8,
        (hex & 0xff) as u8,
        alpha,
    )
}

impl Palette {
    pub fn bg(&self) -> Color32 {
        color(self.bg)
    }
    pub fn surface(&self) -> Color32 {
        color(self.surface)
    }
    pub fn surface2(&self) -> Color32 {
        color(self.surface2)
    }
    pub fn surface3(&self) -> Color32 {
        color(self.surface3)
    }
    pub fn border(&self) -> Color32 {
        color(self.border)
    }
    pub fn border_strong(&self) -> Color32 {
        color(self.border_strong)
    }
    pub fn text(&self) -> Color32 {
        color(self.text)
    }
    pub fn text2(&self) -> Color32 {
        color(self.text2)
    }
    pub fn text3(&self) -> Color32 {
        color(self.text3)
    }
    pub fn accent(&self) -> Color32 {
        color(self.accent)
    }
    pub fn accent_pressed(&self) -> Color32 {
        color(self.accent_pressed)
    }
    pub fn accent_text(&self) -> Color32 {
        color(self.accent_text)
    }
    pub fn hover(&self) -> Color32 {
        color(self.hover)
    }
    pub fn pressed(&self) -> Color32 {
        color(self.pressed)
    }
    pub fn danger(&self) -> Color32 {
        color(self.danger)
    }
    pub fn input(&self) -> Color32 {
        color(self.input)
    }
    pub fn disabled(&self) -> Color32 {
        color(self.disabled)
    }
    pub fn icon(&self) -> Color32 {
        color(self.icon)
    }
    pub fn canvas_bg(&self) -> Color32 {
        color(self.canvas_bg)
    }
    pub fn canvas_frame(&self) -> Color32 {
        color(self.canvas_frame)
    }
    pub fn disabled_bg(&self) -> Color32 {
        color(self.disabled_bg)
    }
    pub fn badge_bg(&self) -> Color32 {
        color(self.badge_bg)
    }
    pub fn recbar_bg(&self) -> Color32 {
        color(self.recbar_bg)
    }
    pub fn handle(&self) -> Color32 {
        color(self.handle)
    }
    pub fn handle_hover(&self) -> Color32 {
        color(self.handle_hover)
    }
    pub fn checker_a(&self) -> Color32 {
        color(self.checker_a)
    }
    pub fn checker_b(&self) -> Color32 {
        color(self.checker_b)
    }
    pub fn hero_win(&self) -> Color32 {
        color(self.hero_win)
    }
    pub fn hero_bar(&self) -> Color32 {
        color(self.hero_bar)
    }
    pub fn hero_line(&self) -> Color32 {
        color(self.hero_line)
    }
    pub fn hero_edge(&self) -> Color32 {
        color(self.hero_edge)
    }
    pub fn accent_alpha(&self, a: u8) -> Color32 {
        color_alpha(self.accent, a)
    }
}

/// egui görsel stilini palete uygular.
pub fn apply_style(ctx: &eframe::egui::Context, p: &Palette) {
    use eframe::egui::{FontFamily, FontId, TextStyle, Theme, ThemePreference, Visuals};
    let mut v = if p.name == "dark" { Visuals::dark() } else { Visuals::light() };
    v.panel_fill = p.bg();
    v.window_fill = p.bg();
    v.extreme_bg_color = p.input();
    v.faint_bg_color = p.surface2();
    v.override_text_color = Some(p.text());
    v.selection.bg_fill = p.accent();
    v.selection.stroke.color = p.accent_text();
    v.widgets.noninteractive.bg_fill = p.surface();
    v.widgets.noninteractive.bg_stroke.color = p.border();
    v.widgets.noninteractive.fg_stroke.color = p.text();
    v.widgets.inactive.bg_fill = p.surface2();
    v.widgets.inactive.weak_bg_fill = p.surface2();
    v.widgets.inactive.bg_stroke.color = p.border();
    v.widgets.inactive.fg_stroke.color = p.text();
    v.widgets.hovered.bg_fill = p.hover();
    v.widgets.hovered.weak_bg_fill = p.hover();
    v.widgets.hovered.bg_stroke.color = p.border_strong();
    v.widgets.hovered.fg_stroke.color = p.text();
    v.widgets.active.bg_fill = p.pressed();
    v.widgets.active.weak_bg_fill = p.pressed();
    v.widgets.active.bg_stroke.color = p.accent();
    v.widgets.active.fg_stroke.color = p.text();
    v.hyperlink_color = p.accent();
    ctx.set_visuals_of(if p.name == "dark" { Theme::Dark } else { Theme::Light }, v);
    ctx.set_theme(if p.name == "dark" { ThemePreference::Dark } else { ThemePreference::Light });

    let theme = if p.name == "dark" { Theme::Dark } else { Theme::Light };
    let mut style = (*ctx.style_of(theme)).clone();
    style.text_styles.iter_mut().for_each(|(_, id)| {
        if id.family == FontFamily::Proportional {
            id.size = 13.0;
        }
    });
    for (_, id) in style.text_styles.iter_mut() {
        if id.size > 20.0 {
            *id = FontId::proportional(id.size);
        }
    }
    style.spacing.item_spacing = eframe::egui::vec2(8.0, 6.0);
    style.spacing.button_padding = eframe::egui::vec2(12.0, 6.0);
    style.visuals.window_corner_radius = eframe::egui::CornerRadius::same(8);
    style.spacing.interact_size.y = 30.0;
    style.text_styles.insert(TextStyle::Body, FontId::proportional(13.0));
    ctx.set_style_of(theme, style);
}
