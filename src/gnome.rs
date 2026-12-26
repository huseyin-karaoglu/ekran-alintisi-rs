//! GNOME köprüsü: gdbus üzerinden Screencast (kare/kayıt), PickColor, pencere listesi.
//!
//! Python yardımcılarının (`helpers/still_shot.py`, `helpers/screencast.py`,
//! `app/gnomepick.py`, `app/gnomewindows.py`) Rust karşılığı; aynı D-Bus çağrıları.

use crate::log::log_event;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const SC_DEST: &str = "org.gnome.Shell.Screencast";
pub const SC_PATH: &str = "/org/gnome/Shell/Screencast";
pub const SC_IFACE: &str = "org.gnome.Shell.Screencast";

pub const STILL_PIPE: &str = "videoconvert ! videorate ! vp8enc deadline=1 cpu-used=8 threads=4 \
                             keyframe-mode=1 keyframe-max-dist=10 ! webmmux";
pub const REC_PIPE: &str = "videoconvert ! videorate ! vp8enc deadline=1 cpu-used=8 threads=4 \
                            keyframe-mode=1 keyframe-max-dist=30 ! webmmux";

/// Alt süreci zaman aşımlı çalıştırır: (çıkış kodu, stdout, stderr).
pub fn run_timeout(prog: &str, args: &[String], timeout: Duration) -> Result<(i32, String, String), String> {
    let mut child = Command::new(prog)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{prog} başlatılamadı: {e}"))?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let out = child.wait_with_output().map_err(|e| e.to_string())?;
                return Ok((
                    status.code().unwrap_or(-1),
                    String::from_utf8_lossy(&out.stdout).to_string(),
                    String::from_utf8_lossy(&out.stderr).to_string(),
                ));
            }
            Ok(None) => {
                if start.elapsed() > timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("zaman aşımı ({prog})"));
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(e) => return Err(e.to_string()),
        }
    }
}

fn gdbus_call(dest: &str, path: &str, method: &str, args: &[String], timeout_s: u64) -> Result<(i32, String, String), String> {
    let mut a: Vec<String> = vec![
        "call".into(),
        "--session".into(),
        "--dest".into(),
        dest.into(),
        "--object-path".into(),
        path.into(),
        "--method".into(),
        method.into(),
        "--timeout".into(),
        timeout_s.to_string(),
    ];
    a.extend(args.iter().cloned());
    run_timeout("gdbus", &a, Duration::from_secs(timeout_s + 8))
}

/// `true, '/yol/dosya.webm'` biçimli gdbus yanıtından (ok, yol) çıkarır.
fn parse_screencast_reply(out: &str) -> Option<(bool, String)> {
    let t = out.trim();
    let ok = t.starts_with("(true");
    let start = t.find('\'')?;
    let rest = &t[start + 1..];
    let end = rest.find('\'')?;
    Some((ok, rest[..end].to_string()))
}

/// GNOME Screencast başlatır (tüm ekran ya da verilen bölge). Dönen yol gerçek webm yoludur.
pub fn screencast_start(
    template: &str,
    fps: i32,
    area: Option<(i32, i32, i32, i32)>,
    pipeline: &str,
    draw_cursor: bool,
) -> Result<String, String> {
    let opts = format!(
        "{{'framerate': <int32 {fps}>, 'draw-cursor': <{draw_cursor}>, 'pipeline': <'{pipeline}'>}}"
    );
    let mut margs: Vec<String> = Vec::new();
    let method;
    match area {
        Some((x, y, w, h)) => {
            method = format!("{SC_IFACE}.ScreencastArea");
            margs.push(x.to_string());
            margs.push(y.to_string());
            margs.push(w.to_string());
            margs.push(h.to_string());
            margs.push(format!("'{template}'"));
            margs.push(opts);
        }
        None => {
            method = format!("{SC_IFACE}.Screencast");
            margs.push(format!("'{template}'"));
            margs.push(opts);
        }
    }
    let (code, out, err) = gdbus_call(SC_DEST, SC_PATH, &method, &margs, 20)?;
    if code != 0 {
        return Err(format!("screencast hatası: {}", err.trim()));
    }
    let (ok, path) = parse_screencast_reply(&out).ok_or_else(|| format!("beklenmeyen yanıt: {out}"))?;
    if !ok || path.is_empty() {
        return Err("screencast başlamadı".into());
    }
    Ok(path)
}

pub fn screencast_stop() {
    let _ = gdbus_call(SC_DEST, SC_PATH, &format!("{SC_IFACE}.StopScreencast"), &[], 5);
}

/// Açık bir Screencast oturumu: D-Bus bağlantısı yaşadığı sürece kayıt sürer
/// (GNOME Shell, çağıran istemci düşünce kaydı sonlandırır).
pub struct Cast {
    pub conn: zbus::Connection,
    pub webm: String,
}

/// zbus ile Screencast başlatır (tüm ekran ya da bölge) ve bağlantıyı açık tutar.
pub fn cast_start(
    template: &str,
    fps: i32,
    area: Option<(i32, i32, i32, i32)>,
    pipeline: &str,
    draw_cursor: bool,
) -> Result<Cast, String> {
    use zbus::Variant as Value;
    let conn = zbus::block_on(zbus::Connection::session()).map_err(|e| format!("oturum veri yolu: {e}"))?;
    let mut opts: std::collections::HashMap<&str, Value> = std::collections::HashMap::new();
    opts.insert("framerate", Value::from(fps));
    opts.insert("draw-cursor", Value::from(draw_cursor));
    opts.insert("pipeline", Value::from(pipeline));
    let reply = match area {
        Some((x, y, w, h)) => zbus::block_on(conn.call_method(
            Some(SC_DEST),
            SC_PATH,
            Some(SC_IFACE),
            "ScreencastArea",
            &(x, y, w, h, template, opts),
        )),
        None => zbus::block_on(conn.call_method(Some(SC_DEST), SC_PATH, Some(SC_IFACE), "Screencast", &(template, opts))),
    }
    .map_err(|e| format!("screencast çağrısı: {e}"))?;
    let (ok, path): (bool, String) = reply.body().deserialize().map_err(|e| format!("yanıt çözülemedi: {e}"))?;
    if !ok {
        return Err("screencast başlamadı".to_string());
    }
    let webm = if path.is_empty() { format!("{template}.webm") } else { path };
    Ok(Cast { conn, webm })
}

pub fn cast_stop(c: &Cast) {
    let _ = zbus::block_on(c.conn.call_method(Some(SC_DEST), SC_PATH, Some(SC_IFACE), "StopScreencast", &()));
}

/// Açık bir Cast oturumunu kullanarak sessiz kare alır (kayıt kısa süre açık kalır).
pub fn still_shot_with_template(template: &str, ms: u64, pipeline: &str, fps: i32) -> Result<String, String> {
    let cast = cast_start(template, fps, None, pipeline, true)?;
    let actual = cast.webm.clone();
    std::thread::sleep(Duration::from_millis(ms.max(50)));
    cast_stop(&cast);
    drop(cast);
    Ok(actual)
}

/// Sessiz ekran görüntüsü: kısa (~ms) sessiz Screencast kaydından ffmpeg ile 1 kare PNG.
pub fn still_shot(out_png: &Path, ms: u64) -> Result<(), String> {
    let dir = crate::config::cache_dir().join("shot");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stem = format!("shot-{}", std::process::id());
    let webm_template = dir.join(&stem);
    let template = webm_template.to_string_lossy().to_string();
    let _ = std::fs::remove_file(out_png);
    let actual = still_shot_with_template(&template, ms, STILL_PIPE, 15)?;
    // muxer dosyayı tamamlasın
    let deadline = Instant::now() + Duration::from_secs(4);
    while Instant::now() < deadline {
        if let Ok(md) = std::fs::metadata(&actual) {
            if md.len() > 1000 {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    std::thread::sleep(Duration::from_millis(150));
    let mut ok = false;
    for vf in [Some("select=eq(n\\,1)"), None] {
        let mut args: Vec<String> = vec![
            "-y".into(),
            "-loglevel".into(),
            "error".into(),
            "-i".into(),
            actual.clone(),
        ];
        if let Some(v) = vf {
            args.push("-vf".into());
            args.push(v.into());
        }
        args.extend([
            "-frames:v".into(),
            "1".into(),
            "-update".into(),
            "1".into(),
            out_png.to_string_lossy().to_string(),
        ]);
        if let Ok((0, _, _)) = run_timeout("ffmpeg", &args, Duration::from_secs(15)) {
            if let Ok(md) = std::fs::metadata(out_png) {
                if md.len() > 200 {
                    ok = true;
                    break;
                }
            }
        }
    }
    let _ = std::fs::remove_file(&actual);
    if ok {
        Ok(())
    } else {
        log_event("gnome.still_shot kare çıkarılamadı");
        Err("kare çıkarılamadı".into())
    }
}

/// Ekran görüntüsü: önce sessiz Screencast, olmazsa xdg-desktop-portal (gdbus).
pub fn grab_screen() -> Result<image::RgbaImage, String> {
    let dir = crate::config::cache_dir().join("shot");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let png = dir.join(format!("grab-{}.png", std::process::id()));
    let mut last_err = String::from("ekran görüntüsü alınamadı");
    match still_shot(&png, 350) {
        Ok(()) => {}
        Err(e) => {
            last_err = e;
            log_event(&format!("gnome.grab_screen sessiz yakalama başarısız: {last_err}"));
        }
    }
    let img = image::open(&png).map(|im| im.to_rgba8());
    let _ = std::fs::remove_file(&png);
    match img {
        Ok(im) => Ok(im),
        Err(_) => Err(last_err),
    }
}

/// GNOME saydam renk seçici: `org.gnome.Shell.Screenshot.PickColor`.
/// Dönen: Ok(Some((r,g,b))) renk seçildi · Ok(None) iptal/zaman aşımı.
pub fn pick_color(timeout_s: u64) -> Result<Option<(u8, u8, u8)>, String> {
    let (code, out, err) = gdbus_call(
        "org.gnome.Shell.Screenshot",
        "/org/gnome/Shell/Screenshot",
        "org.gnome.Shell.Screenshot.PickColor",
        &[],
        timeout_s,
    )?;
    if code == 0 {
        if let Some(rgb) = parse_pick_color(&out) {
            return Ok(Some(rgb));
        }
        return Err(format!("beklenmeyen yanıt: {}", out.trim()));
    }
    let low = err.to_lowercase();
    if low.contains("cancel") || low.contains("iptal") || low.contains("timeout") || low.contains("timed out") {
        return Ok(None);
    }
    Err(err.trim().to_string())
}

pub fn parse_pick_color(text: &str) -> Option<(u8, u8, u8)> {
    // `(0.5, 0.25, 0.75)` — ilk üç ondalık sayı
    let mut nums: Vec<f64> = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if ch.is_ascii_digit() || ch == '.' || ((ch == '-' || ch == 'e' || ch == 'E' || ch == '+') && !cur.is_empty()) {
            cur.push(ch);
        } else {
            if !cur.is_empty() {
                if let Ok(v) = cur.parse::<f64>() {
                    nums.push(v);
                }
                cur.clear();
            }
            if nums.len() >= 3 {
                break;
            }
        }
    }
    if !cur.is_empty() {
        if let Ok(v) = cur.parse::<f64>() {
            nums.push(v);
        }
    }
    // İlk sayı `color` sözlüğü öncesi olabilir; 0..1 aralığında ilk üçü al
    let vals: Vec<f64> = nums.into_iter().filter(|v| (0.0..=1.0).contains(v)).take(3).collect();
    if vals.len() < 3 {
        return None;
    }
    let c = |x: f64| (x * 255.0).round().clamp(0.0, 255.0) as u8;
    Some((c(vals[0]), c(vals[1]), c(vals[2])))
}

/// Görünür uygulama penceresi: GNOME Shell eklentisi köprüsü.
#[derive(Clone, Debug)]
pub struct WindowInfo {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub title: String,
    pub cls: String,
    pub stack: i32,
}

const BAD_CLASSES: &[&str] = &[
    "gnome-shell",
    "gjs",
    "mutter",
    "xdg-desktop-portal",
    "xdg-desktop-portal-gnome",
    "xwaylandvideobridge",
    "gnome-shell-calendar-server",
    "nautilus-desktop",
];
const BAD_TITLES: &[&str] = &["gnome shell", "mutter", "xwayland videobridge"];

pub fn list_windows() -> Vec<WindowInfo> {
    // GNOME 46+: Shell eklentileri kendi D-Bus adıyla yayın yapar (Gio.DBusExportedObject:
    // ad = eklenti UUID'si). Oturum veri yolu üzerinden bilinen adlar taranır; bulunamazsa
    // eski usul org.gnome.Shell adı denenir.
    let mut out = String::new();
    let mut ok = false;
    let mut dests: Vec<String> = vec![];
    if let Ok((0, names, _)) = run_timeout(
        "gdbus",
        &[
            "call".into(),
            "--session".into(),
            "--dest".into(),
            "org.freedesktop.DBus".into(),
            "--object-path".into(),
            "/org/freedesktop/DBus".into(),
            "--method".into(),
            "org.freedesktop.DBus.ListNames".into(),
        ],
        Duration::from_millis(1500),
    ) {
        for part in names.split(|c| c == '\'' || c == ',' || c == '(' || c == ')') {
            let n = part.trim();
            if n.contains("ekranalintisi") {
                dests.push(n.to_string());
            }
        }
    }
    dests.push("org.gnome.Shell".into());
    for dest in &dests {
        let args: Vec<String> = vec![
            "call".into(),
            "--session".into(),
            "--dest".into(),
            dest.clone(),
            "--object-path".into(),
            "/com/ekranalintisi/Windows".into(),
            "--method".into(),
            "com.ekranalintisi.Windows.List".into(),
        ];
        if let Ok((0, o, _)) = run_timeout("gdbus", &args, Duration::from_millis(1500)) {
            if o.trim().starts_with('(') {
                out = o;
                ok = true;
                break;
            }
        }
    }
    if !ok {
        return vec![];
    }
    let out = out.trim();
    let (Some(a), Some(b)) = (out.find('\''), out.rfind('\'')) else { return vec![] };
    if b <= a {
        return vec![];
    }
    let json_text = &out[a + 1..b];
    let Ok(serde_json::Value::Array(items)) = serde_json::from_str::<serde_json::Value>(json_text) else {
        return vec![];
    };
    let n = items.len() as i32;
    let mut res = Vec::new();
    for (i, it) in items.iter().enumerate() {
        let gi = |k: &str| it.get(k).and_then(|v| v.as_i64()).unwrap_or(0) as i32;
        let gs = |k: &str| it.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
        let (w, h, cls, title) = (gi("w"), gi("h"), gs("cls"), gs("title"));
        let cl = cls.trim().to_lowercase();
        let tl = title.trim().to_lowercase();
        if BAD_CLASSES.contains(&cl.as_str()) || BAD_TITLES.contains(&tl.as_str()) {
            continue;
        }
        if w < 120 || h < 80 {
            continue;
        }
        res.push(WindowInfo {
            x: gi("x"),
            y: gi("y"),
            w,
            h,
            title,
            cls,
            stack: n - i as i32,
        });
    }
    res
}

/// En üstteki (imlecin altındaki) pencere: nokta içeren en yüksek `stack`.
pub fn window_at(px: i32, py: i32) -> Option<WindowInfo> {
    let mut best: Option<WindowInfo> = None;
    for w in list_windows() {
        if px >= w.x && px < w.x + w.w && py >= w.y && py < w.y + w.h {
            if best.as_ref().map(|b| w.stack > b.stack).unwrap_or(true) {
                best = Some(w);
            }
        }
    }
    best
}

pub fn file_exists(path: &str) -> bool {
    !path.is_empty() && Path::new(path).exists()
}

pub fn temp_png_path(stem: &str) -> PathBuf {
    crate::config::cache_dir().join("shot").join(format!("{stem}.png"))
}
