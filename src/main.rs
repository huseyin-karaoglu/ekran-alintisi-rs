//! Ekran Alıntısı — Windows 11 Ekran Alıntısı ve Taslak'ın GNOME/Wayland karşılığı.
//! Rust sürümü: komut satırı arayüzü + eframe/egui pencereleri.

#![allow(dead_code)]

mod app;
mod audio;
mod config;
mod detect;
mod editor;
mod fileio;
mod gnome;
mod hotkeys;
mod icons;
mod ipc;
mod log;
mod ocr;
mod picker;
mod recorder;
mod select;
mod settings;
mod theme;
mod tray;
mod ui;
mod winlist;

use config::{APP_NAME, VERSION};

const USAGE: &str = "\
Ekran Alıntısı — ekran alıntısı ve ekran kaydı aracı (Rust sürümü)

Kullanım:
  ekran-alintisi [home]              ana pencere
  ekran-alintisi snip [mod]          rect|freeform|window|full
  ekran-alintisi video [mod]         full|window
  ekran-alintisi color               renk seçici
  ekran-alintisi rec stop|cancel     süren kaydı durdur / iptal et
  ekran-alintisi settings            ayarlar penceresi
  ekran-alintisi ocr <resim>         görüntüdeki metni tanır (EasyOCR)
  ekran-alintisi cancel | quit       iptal / çıkış (çalışan örneğe)
  ekran-alintisi open <dosya>        dosyayı düzenleyicide / oynatıcıda aç
  ekran-alintisi shot <dosya.png>    tam ekran görüntüsü (sessiz)
  ekran-alintisi profile [ad]        profiller
  ekran-alintisi --profile <ad> snip|video|color|home
  ekran-alintisi hotkeys [install|uninstall|status]
  ekran-alintisi icon <dosya.png> [boyut]   uygulama simgesini PNG olarak yazar
  ekran-alintisi state               durumu günlüğe yaz
  ekran-alintisi selftest            hızlı duman testi
Seçenekler:
  -V, --version    sürümü yazdır
  -h, --help       bu yardımı yazdır";

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    // GNOME Wayland'da istemci pencere konumunu belirleyemez (xdg_positioner konum verdirmez):
    // kayıt denetim çubuğu kaydedilen alanın DIŞINA yerleşemez, geri sayım hapı ekranın
    // üst-ortasına gidemez. Python sürümü de bu yüzden XWayland (xcb) kullanıyor —
    // aynı şeyi yapıyoruz: DISPLAY varsa winit X11'e zorlanır.
    if std::env::var_os("DISPLAY").is_some() && std::env::var_os("WAYLAND_DISPLAY").is_some() {
        // main() başında, başka iş parçacığı yokken: güvenli.
        #[allow(unused_unsafe)]
        unsafe {
            std::env::remove_var("WAYLAND_DISPLAY");
        }
    }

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

    // --- pencere gerektirmeyen komutlar ---
    match args.first().map(String::as_str) {
        Some("shot") => {
            let Some(out) = args.get(1) else {
                eprintln!("kullanım: ekran-alintisi shot <dosya.png>");
                std::process::exit(2);
            };
            let path = std::path::PathBuf::from(out);
            match gnome::still_shot(&path, 350) {
                Ok(()) => println!("{}", path.display()),
                Err(e) => {
                    eprintln!("ekran görüntüsü alınamadı: {e}");
                    std::process::exit(1);
                }
            }
            return;
        }
        Some("ocr") => {
            let Some(src) = args.get(1) else {
                eprintln!("kullanım: ekran-alintisi ocr <resim>");
                std::process::exit(2);
            };
            match image::open(src) {
                Ok(im) => {
                    let st = config::Settings::new();
                    let lang = st.get_str("ocr_lang");
                    match ocr::recognize(&im.to_rgba8(), &lang) {
                        Ok(res) => {
                            println!("{}", res.text);
                        }
                        Err(e) => {
                            eprintln!("{e}");
                            std::process::exit(1);
                        }
                    }
                }
                Err(e) => {
                    eprintln!("görüntü açılamadı: {e}");
                    std::process::exit(1);
                }
            }
            return;
        }
        Some("profile") if args.len() < 2 => {
            let st = config::Settings::new();
            for n in st.profile_names() {
                let mark = if n == st.get_str("profile") { "* " } else { "  " };
                println!("{mark}{n}");
            }
            return;
        }
        Some("hotkeys") => {
            let st = config::Settings::new();
            let act = args.get(1).map(String::as_str).unwrap_or("status");
            match act {
                "install" => {
                    let (ok, errs, off) = hotkeys::install(Some(&st));
                    println!("kurulan: {}", ok.join(", "));
                    if !off.is_empty() {
                        println!("kapalı: {}", off.join(", "));
                    }
                    if !errs.is_empty() {
                        eprintln!("hatalar: {}", errs.join("; "));
                        std::process::exit(1);
                    }
                }
                "uninstall" => {
                    let removed = hotkeys::uninstall();
                    println!("kaldırılan: {}", removed.join(", "));
                }
                _ => {
                    for (k, v) in hotkeys::status(Some(&st)) {
                        println!("{k}: {}", if v { "kurulu" } else { "kapalı" });
                    }
                }
            }
            return;
        }
        Some("wins") => {
            let ws = winlist::list_windows(true);
            println!("{} pencere:", ws.len());
            for w in &ws {
                println!("  [{}] {} · {}x{}+{}+{}  {}", w.stack, w.cls, w.w, w.h, w.x, w.y, w.title);
            }
            return;
        }
        Some("icon") => {
            let Some(out) = args.get(1) else {
                eprintln!("kullanım: ekran-alintisi icon <dosya.png> [boyut]");
                std::process::exit(2);
            };
            let px: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(256);
            match ui::app_icon_png(px, std::path::Path::new(out)) {
                Ok(()) => println!("{out}"),
                Err(e) => {
                    eprintln!("simge yazılamadı: {e}");
                    std::process::exit(1);
                }
            }
            return;
        }
        Some("selftest") => {
            let st = config::Settings::new();
            println!("{} {}", APP_NAME, VERSION);
            println!(
                "profil: {} · mod: {} · gecikme: {} sn",
                st.get_str("profile"),
                st.get_str("mode"),
                st.get_i64("delay")
            );
            println!("kısayol dizisi: {}", hotkeys::to_gnome("Meta+Shift+S"));
            return;
        }
        _ => {}
    }

    // profil seçimi (--profile)
    if let Some(p) = &profile_arg {
        let mut st = config::Settings::new();
        if !st.select_profile(p) {
            eprintln!("bilinmeyen profil: {p}");
            std::process::exit(2);
        }
    }

    // --- komut satırının uygulamaya çevrilmesi ---
    let cmd_line: Option<String> = match args.first().map(String::as_str) {
        None => None, // yeni örnek: ana pencere
        Some("home") => Some("home".into()),
        Some("snip") => Some(format!("snip {}", args.get(1).map(String::as_str).unwrap_or("rect"))),
        Some("video") => Some(format!("video {}", args.get(1).map(String::as_str).unwrap_or("full"))),
        Some("color") => Some("color".into()),
        Some("settings") => Some("settings".into()),
        Some("rec") => Some(format!("rec {}", args.get(1).map(String::as_str).unwrap_or(""))),
        Some("cancel") => Some("cancel".into()),
        Some("quit") => Some("quit".into()),
        Some("state") => Some("state".into()),
        Some("open") => match args.get(1) {
            Some(p) => Some(format!("open {}", p)),
            None => {
                eprintln!("kullanım: ekran-alintisi open <dosya>");
                std::process::exit(2);
            }
        },
        Some(other) => {
            eprintln!("bilinmeyen komut: {other}\n{USAGE}");
            std::process::exit(2);
        }
    };

    let handle = ipc::start_server();
    let is_owner = handle.is_some();

    if let Some(cmd) = &cmd_line {
        if ipc::send_command(cmd) && !is_owner {
            return; // çalışan örneğe iletildi
        }
    }

    if !is_owner {
        eprintln!("başka bir örnek zaten çalışıyor");
        return;
    }

    let settings = config::Settings::new();
    let initial = if cmd_line.as_deref() == Some("home") { None } else { cmd_line.clone() };
    let ipc_rx = handle.map(|h| h.rx);
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(APP_NAME)
            .with_app_id("ekran-alintisi-rs")
            .with_icon(ui::app_icon_data(128).unwrap_or_default())
            .with_inner_size([1000.0, 620.0])
            .with_min_inner_size([420.0, 300.0])
            .with_decorations(false)
            .with_transparent(true)
            .with_position([0.0, 0.0]),
        ..Default::default()
    };
    let res = eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |cc| {
            let mut a = app::App::new(cc, settings, ipc_rx);
            if let Some(cmd) = initial {
                a.handle_command(&cmd);
            }
            Ok(Box::new(a))
        }),
    );
    if let Err(e) = res {
        eprintln!("pencere açılamadı: {e}");
        std::process::exit(1);
    }
}
