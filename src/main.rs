//! Ekran Alıntısı — Windows 11 Ekran Alıntısı ve Taslak'ın GNOME/Wayland karşılığı.
//! Rust sürümü: komut satırı arayüzü + Fluent ana pencere (eframe/egui).
#![allow(dead_code)]

mod config;
mod home;
mod theme;

use config::{APP_NAME, VERSION};

const USAGE: &str = "\
Ekran Alıntısı — ekran alıntısı ve ekran kaydı aracı (Rust sürümü)

Kullanım:
  ekran-alintisi [home]              ana pencere
  ekran-alintisi snip [mod]          rect|freeform|window|full|video
  ekran-alintisi video | color       ekran kaydı / renk seçici
  ekran-alintisi rec pause|resume|stop|cancel
  ekran-alintisi state | cancel | quit
  ekran-alintisi open <dosya>        dosyayı düzenleyicide / oynatıcıda aç
  ekran-alintisi shot <dosya.png>    tam ekran görüntüsü
  ekran-alintisi profile [ad]        profiller
  ekran-alintisi --profile <ad> snip|video|color|home
  ekran-alintisi hotkeys [install|uninstall|status]
  ekran-alintisi selftest            hızlı duman testi
Seçenekler:
  -V, --version    sürümü yazdır
  -h, --help       bu yardımı yazdır";

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();

    // --profile <ad> seçeneğini ayır (Python sürümüyle aynı davranış)
    let mut profile_arg: Option<String> = None;
    if let Some(i) = args.iter().position(|a| a == "--profile") {
        profile_arg = args.get(i + 1).cloned();
        let end = (i + 2).min(args.len());
        args.drain(i..end);
    }

    match args.first().map(String::as_str) {
        Some("-h") | Some("--help") | Some("help") => {
            println!("{USAGE}");
            return;
        }
        Some("-V") | Some("--version") => {
            println!("{VERSION}");
            return;
        }
        _ => {}
    }

    let code = match args.first().map(String::as_str) {
        None | Some("home") => run_home(),
        Some("profile") if args.len() < 2 => {
            let st = config::Settings::new();
            for n in st.profile_names() {
                let mark = if n == st.get_str("profile") { "* " } else { "  " };
                println!("{mark}{n}");
            }
            0
        }
        Some("selftest") => run_selftest(),
        Some(cmd @ ("snip" | "video" | "color" | "rec" | "state" | "cancel" | "open" | "quit" | "profile" | "shot" | "hotkeys")) => {
            if let Some(p) = profile_arg {
                let mut st = config::Settings::new();
                if !st.select_profile(&p) {
                    eprintln!("bilinmeyen profil: {p}");
                    std::process::exit(2);
                }
            }
            eprintln!("'{cmd}' komutu Rust sürümünde henüz taşınmadı.");
            std::process::exit(2);
        }
        Some(other) => {
            eprintln!("bilinmeyen komut: {other}\n{USAGE}");
            std::process::exit(2);
        }
    };
    if code != 0 {
        std::process::exit(code);
    }
}

fn run_home() -> i32 {
    let settings = config::Settings::new();
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(APP_NAME)
            .with_app_id("ekran-alintisi")
            .with_inner_size([1000.0, 620.0])
            .with_min_inner_size([420.0, 300.0])
            .with_decorations(false)
            .with_transparent(false)
            .with_position([0.0, 0.0]),
        ..Default::default()
    };
    match eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |cc| Ok(Box::new(home::HomeApp::new(cc, settings)))),
    ) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("pencere açılamadı: {e}");
            1
        }
    }
}

fn run_selftest() -> i32 {
    let st = config::Settings::new();
    println!("{} {}", APP_NAME, VERSION);
    println!("profil: {}", st.get_str("profile"));
    println!(
        "mod: {} · gecikme: {} sn",
        st.get_str("mode"),
        st.get_i64("delay")
    );
    0
}
