//! Sistem tepsisi (StatusNotifierItem + com.canonical.dbusmenu).
//!
//! GNOME'da AppIndicator eklentisi bu iki D-Bus arayüzünü konuşur; Python sürümündeki
//! QSystemTrayIcon menüsünün aynısını sağlar: kayıt denetimleri (uygunken görünür),
//! alıntı modları, ekran kaydı, renk seçici, gecikme, profiller, son işlemi tekrarla,
//! ana pencere, ayarlar, çıkış. Tıklamalar mevcut IPC komutlarına çevrilir.
//!
//! Not: menü öğe kimlikleri SABİT aralıklardadır; GNOME menüyü açık tutarken kimlik
//! değişmez (Python sürümündeki DBusMenu dersi).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use zbus::Variant as Value;
use zbus::{ObjectPath, OwnedObjectPath, OwnedVariant as OwnedValue, Structure};

#[derive(Clone, Default)]
pub struct TrayState {
    /// "idle" | "countdown" | "recording" | "paused"
    pub rec: String,
    pub secs: u64,
    pub delay: i64,
    pub profile: String,
    pub profiles: Vec<String>,
    pub mode: String,
}

static STATE: OnceLock<Mutex<TrayState>> = OnceLock::new();
static STARTED: AtomicBool = AtomicBool::new(false);

fn cell() -> &'static Mutex<TrayState> {
    STATE.get_or_init(|| Mutex::new(TrayState::default()))
}

/// App her kareden sonra çağırır: tepsi menüsü durumu buradan okur.
pub fn set_state(st: TrayState) {
    if let Ok(mut g) = cell().lock() {
        *g = st;
    }
}

fn state() -> TrayState {
    cell().lock().map(|g| g.clone()).unwrap_or_default()
}

fn send(cmd: &str) {
    let ok = crate::ipc::send_command(cmd);
    crate::log::log_event(&format!("tray.tıkla {cmd} → {ok}"));
}

/// Tepsiyi başlat (uygulama ömrü boyunca bir kez). Ayar kapalıysa çağrılmaz.
pub fn start() {
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::Builder::new()
        .name("ea-tray".into())
        .spawn(|| {
            if let Err(e) = zbus::block_on(run_server()) {
                crate::log::log_event(&format!("tray.baslatilamadi: {e}"));
            }
        })
        .ok();
}

async fn run_server() -> Result<(), Box<dyn std::error::Error>> {
    let pid = std::process::id();
    let name = format!("org.kde.StatusNotifierItem-{pid}-1");
    let conn = zbus::connection::Builder::session()
        .name(name.clone())
        .serve_at("/StatusNotifierItem", Item)
        .serve_at("/MenuBar", Menu)
        .build()
        .await?;
    let r = conn
        .call_method(
            Some("org.kde.StatusNotifierWatcher"),
            "/StatusNotifierWatcher",
            Some("org.kde.StatusNotifierWatcher"),
            "RegisterStatusNotifierItem",
            &(name.as_str(),),
        )
        .await;
    crate::log::log_event(&format!("tray.hazır {name} kayıt={}", r.is_ok()));
    std::future::pending::<()>().await;
    Ok(())
}

// --------------------------------------------------------------------------- StatusNotifierItem

struct Item;

/// Pixmap: ARGB32 (ağ bayt sırası: A,R,G,B), gizli alfa düzleştirilmiş.
fn pixmap(px: u32) -> Option<Vec<u8>> {
    let img = crate::ui::app_icon_rgba(px)?;
    let mut out = Vec::with_capacity((px * px * 4) as usize);
    for c in img.chunks_exact(4) {
        let a = c[3];
        let f = if a == 0 { 0.0 } else { 255.0 / a as f32 };
        let r = (c[0] as f32 * f).min(255.0) as u8;
        let g = (c[1] as f32 * f).min(255.0) as u8;
        let b = (c[2] as f32 * f).min(255.0) as u8;
        out.extend_from_slice(&[a, r, g, b]);
    }
    Some(out)
}

fn icon_pixmaps() -> Vec<(i32, i32, Vec<u8>)> {
    static CACHE: OnceLock<Vec<(i32, i32, Vec<u8>)>> = OnceLock::new();
    CACHE
        .get_or_init(|| {
            let mut v = vec![];
            for px in [32u32, 48] {
                if let Some(pm) = pixmap(px) {
                    v.push((px as i32, px as i32, pm));
                }
            }
            v
        })
        .clone()
}

#[zbus::interface(name = "org.kde.StatusNotifierItem")]
impl Item {
    #[zbus(property)]
    fn category(&self) -> String {
        "ApplicationStatus".into()
    }
    #[zbus(property)]
    fn id(&self) -> String {
        "ekran-alintisi-rs".into()
    }
    #[zbus(property)]
    fn title(&self) -> String {
        "Ekran Alıntısı".into()
    }
    #[zbus(property)]
    fn status(&self) -> String {
        "Active".into()
    }
    // İmzalar GNOME appindicator eklentisinin beklediği tiple aynı olmalı:
    // WindowId 'i' (int32), IconThemePath 's' (tek dize). Yanlış tip olursa eklenti
    // "Received property ... does not match expected type" deyip özelliği düşürür.
    #[zbus(property)]
    fn window_id(&self) -> i32 {
        0
    }
    #[zbus(property)]
    fn icon_theme_path(&self) -> String {
        String::new()
    }
    // ÖNEMLİ: IconName boş olmalı — eklenti ad varsa temadan arar ve bulamayınca
    // (uygulama simgesi sistem ikon temasına kurulu değil) pixmap'e düşmez, simge kaybolur.
    // Boş ad → doğrudan IconPixmap (32/48 px) kullanılır (Python QSystemTrayIcon gibi).
    #[zbus(property)]
    fn icon_name(&self) -> String {
        String::new()
    }
    #[zbus(property)]
    fn icon_pixmap(&self) -> Vec<(i32, i32, Vec<u8>)> {
        icon_pixmaps()
    }
    #[zbus(property)]
    fn overlay_icon_name(&self) -> String {
        String::new()
    }
    #[zbus(property)]
    fn overlay_icon_pixmap(&self) -> Vec<(i32, i32, Vec<u8>)> {
        vec![]
    }
    #[zbus(property)]
    fn attention_icon_name(&self) -> String {
        String::new()
    }
    #[zbus(property)]
    fn attention_icon_pixmap(&self) -> Vec<(i32, i32, Vec<u8>)> {
        vec![]
    }
    #[zbus(property)]
    fn attention_movie_name(&self) -> String {
        String::new()
    }
    #[zbus(property)]
    fn tooltip(&self) -> (String, Vec<(i32, i32, Vec<u8>)>, String, String) {
        ("ekran-alintisi".into(), vec![], "Ekran Alıntısı".into(), String::new())
    }
    #[zbus(property)]
    fn item_is_menu(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn menu(&self) -> OwnedObjectPath {
        ObjectPath::try_from("/MenuBar").expect("sabit yol").into()
    }

    fn activate(&self, _x: i32, _y: i32) {
        send("home");
    }
    fn secondary_activate(&self, _x: i32, _y: i32) {}
    fn context_menu(&self, _x: i32, _y: i32) {}
    fn scroll(&self, _delta: i32, _orient: String) {}
}

// --------------------------------------------------------------------------- dbusmenu

struct Menu;

/// Sabit kimlikler (kimlikler menü açıkken değişmesin!).
const ID_REC_TITLE: i32 = 1;
const ID_REC_TOGGLE: i32 = 2;
const ID_REC_STOP: i32 = 3;
const ID_REC_CANCEL: i32 = 4;
const ID_SEP_REC: i32 = 5;
const ID_SNIP: [i32; 4] = [10, 11, 12, 13];
const ID_SNIP_APPS: i32 = 14;
const ID_SEP1: i32 = 15;
const ID_VIDEO: [i32; 3] = [20, 21, 22];
const ID_VIDEO_APPS: i32 = 23;
const ID_SEP2: i32 = 24;
const ID_COLOR: i32 = 30;
const ID_SEP3: i32 = 31;
const ID_DELAY_BASE: i32 = 40; // 40..44
const ID_SEP4: i32 = 45;
const ID_PROFILE_BASE: i32 = 50; // 50..59
const ID_SEP5: i32 = 69;
const ID_REPEAT: i32 = 80;
const ID_HOME: i32 = 81;
const ID_SETTINGS: i32 = 82;
const ID_SEP6: i32 = 83;
const ID_QUIT: i32 = 84;
const ID_WIN_SNIP_BASE: i32 = 1000; // 1000..1099
const ID_WIN_VIDEO_BASE: i32 = 2000; // 2000..2099

const DELAYS: [i64; 5] = [0, 1, 3, 5, 10];

fn sep(id: i32) -> Value<'static> {
    node(id, vec![("type", Value::from("separator"))], vec![])
}

fn item(id: i32, label: &str, enabled: bool) -> Value<'static> {
    node(
        id,
        vec![
            ("label", Value::from(label.to_string())),
            ("enabled", Value::from(enabled)),
            ("visible", Value::from(true)),
        ],
        vec![],
    )
}

fn radio(id: i32, label: &str, on: bool) -> Value<'static> {
    node(
        id,
        vec![
            ("label", Value::from(label.to_string())),
            ("enabled", Value::from(true)),
            ("visible", Value::from(true)),
            ("toggle-type", Value::from("radio")),
            ("toggle-state", Value::from(if on { 1i32 } else { 0i32 })),
        ],
        vec![],
    )
}

fn submenu(id: i32, label: &str, children: Vec<Value<'static>>) -> Value<'static> {
    node(
        id,
        vec![
            ("label", Value::from(label.to_string())),
            ("enabled", Value::from(true)),
            ("visible", Value::from(true)),
            ("children-display", Value::from("submenu")),
        ],
        children,
    )
}

/// Menü düğümü: `(id, özellikler, çocuklar)` = D-Bus `(ia{sv}av)`.
type Node = (i32, std::collections::HashMap<String, Value<'static>>, Vec<Value<'static>>);

fn node_t(id: i32, props: Vec<(&str, Value<'static>)>, children: Vec<Value<'static>>) -> Node {
    let mut map = std::collections::HashMap::<String, Value<'static>>::new();
    for (k, v) in props {
        map.insert(k.to_string(), v);
    }
    (id, map, children)
}

/// Düğümü varyant olarak sarar (çocuk listesi `av`).
fn node(id: i32, props: Vec<(&str, Value<'static>)>, children: Vec<Value<'static>>) -> Value<'static> {
    let (id, map, children) = node_t(id, props, children);
    let st = Structure::builder()
        .append_field(Value::from(id))
        .append_field(Value::from(map))
        .append_field(Value::from(children))
        .build()
        .expect("menü düğümü");
    Value::from(st)
}

fn window_submenus() -> (Vec<Value<'static>>, Vec<Value<'static>>) {
    let wins = crate::winlist::list_windows(true);
    let mut snip = vec![];
    let mut video = vec![];
    for (i, w) in wins.iter().take(100).enumerate() {
        let title = if w.title.trim().is_empty() { w.cls.clone() } else { w.title.clone() };
        snip.push(item(ID_WIN_SNIP_BASE + i as i32, &title, true));
        video.push(item(ID_WIN_VIDEO_BASE + i as i32, &title, true));
    }
    if snip.is_empty() {
        snip.push(item(ID_WIN_SNIP_BASE, "Açık uygulama penceresi bulunamadı", false));
        video.push(item(ID_WIN_VIDEO_BASE, "Açık uygulama penceresi bulunamadı", false));
    }
    (snip, video)
}

fn build_root() -> Node {
    let st = state();
    let mut ch: Vec<Value<'static>> = vec![];
    let rec_active = matches!(st.rec.as_str(), "countdown" | "recording" | "paused");
    if rec_active {
        let lbl = match st.rec.as_str() {
            "countdown" => format!("Başlıyor… {}", st.secs),
            "paused" => format!("Duraklatıldı {}:{:02}", st.secs / 60, st.secs % 60),
            _ => format!("Kaydediliyor {}:{:02}", st.secs / 60, st.secs % 60),
        };
        ch.push(item(ID_REC_TITLE, &lbl, false));
        ch.push(item(ID_REC_TOGGLE, if st.rec == "paused" { "Devam et (sürdür)" } else { "Beklet (duraklat)" }, st.rec != "countdown"));
        ch.push(item(ID_REC_STOP, "Durdur ve kaydet", st.rec != "countdown"));
        ch.push(item(ID_REC_CANCEL, "Sonlandır (kaydı sil)", true));
        ch.push(sep(ID_SEP_REC));
    }
    ch.push(item(ID_SNIP[0], "Dikdörtgen alıntı", true));
    ch.push(item(ID_SNIP[1], "Serbest biçimli alıntı", true));
    ch.push(item(ID_SNIP[2], "Pencere alıntısı", true));
    ch.push(item(ID_SNIP[3], "Tam ekran alıntısı", true));
    let (win_snip, win_video) = window_submenus();
    ch.push(submenu(ID_SNIP_APPS, "Uygulamadan alıntı", win_snip));
    ch.push(sep(ID_SEP1));
    ch.push(item(ID_VIDEO[0], "Dikdörtgen bölge seç ve kaydet", true));
    ch.push(item(ID_VIDEO[1], "Pencere seç ve kaydet", true));
    ch.push(item(ID_VIDEO[2], "Tam ekranı kaydet", true));
    ch.push(submenu(ID_VIDEO_APPS, "Uygulama seç ve kaydet", win_video));
    ch.push(sep(ID_SEP2));
    ch.push(item(ID_COLOR, "Renk seçici", true));
    ch.push(sep(ID_SEP3));
    for (i, d) in DELAYS.iter().enumerate() {
        let lbl = if *d == 0 { "Gecikme: Kapalı".to_string() } else { format!("Gecikme: {d} saniye") };
        ch.push(radio(ID_DELAY_BASE + i as i32, &lbl, st.delay == *d));
    }
    ch.push(sep(ID_SEP4));
    for (i, name) in st.profiles.iter().take(19).enumerate() {
        ch.push(radio(ID_PROFILE_BASE + i as i32, &format!("Profil: {name}"), st.profile == *name));
    }
    ch.push(sep(ID_SEP5));
    ch.push(item(ID_REPEAT, "Son işlemi tekrarla", true));
    ch.push(item(ID_HOME, "Ekran Alıntısı Aracı'nı aç", true));
    ch.push(item(ID_SETTINGS, "Ayarlar", true));
    ch.push(sep(ID_SEP6));
    ch.push(item(ID_QUIT, "Çıkış", true));
    node_t(0, vec![("children-display", Value::from("submenu"))], ch)
}

fn on_click(id: i32) {
    let st = state();
    match id {
        ID_REC_TOGGLE => send(if st.rec == "paused" { "rec resume" } else { "rec pause" }),
        ID_REC_STOP => send("rec stop"),
        ID_REC_CANCEL => send("rec cancel"),
        x if x == ID_SNIP[0] => send("snip rect"),
        x if x == ID_SNIP[1] => send("snip freeform"),
        x if x == ID_SNIP[2] => send("snip window"),
        x if x == ID_SNIP[3] => send("snip full"),
        x if x == ID_VIDEO[0] => send("video rect"),
        x if x == ID_VIDEO[1] => send("video window"),
        x if x == ID_VIDEO[2] => send("video full"),
        ID_COLOR => send("color"),
        ID_REPEAT => send(&format!("snip {}", st.mode)),
        ID_HOME => send("home"),
        ID_SETTINGS => send("settings"),
        ID_QUIT => send("quit"),
        x if (ID_DELAY_BASE..ID_DELAY_BASE + 5).contains(&x) => {
            send(&format!("delay {}", DELAYS[(x - ID_DELAY_BASE) as usize]));
        }
        x if (ID_PROFILE_BASE..ID_PROFILE_BASE + 19).contains(&x) => {
            if let Some(n) = st.profiles.get((x - ID_PROFILE_BASE) as usize) {
                send(&format!("profile {n}"));
            }
        }
        x if (ID_WIN_SNIP_BASE..ID_WIN_SNIP_BASE + 100).contains(&x) || (ID_WIN_VIDEO_BASE..ID_WIN_VIDEO_BASE + 100).contains(&x) => {
            let (video, i) = if x >= ID_WIN_VIDEO_BASE { (true, (x - ID_WIN_VIDEO_BASE) as usize) } else { (false, (x - ID_WIN_SNIP_BASE) as usize) };
            let wins = crate::winlist::list_windows(true);
            if let Some(w) = wins.get(i) {
                send(&format!("{} {} {} {} {}", if video { "winvideo" } else { "winrect" }, w.x, w.y, w.w, w.h));
            }
        }
        _ => {}
    }
}

#[zbus::interface(name = "com.canonical.dbusmenu")]
impl Menu {
    #[zbus(property)]
    fn version(&self) -> u32 {
        3
    }
    #[zbus(property)]
    fn text_direction(&self) -> String {
        "ltr".into()
    }
    #[zbus(property)]
    fn status(&self) -> String {
        "normal".into()
    }
    #[zbus(property)]
    fn icon_theme_path(&self) -> Vec<String> {
        vec![]
    }

    #[allow(non_snake_case)]
    fn GetLayout(&self, _parent_id: i32, _recursion_depth: i32, _property_names: Vec<String>) -> (u32, Node) {
        (1, build_root())
    }

    #[allow(non_snake_case)]
    fn GetGroupProperties(&self, ids: Vec<i32>, _property_names: Vec<String>) -> Vec<(i32, std::collections::HashMap<String, Value<'static>>)> {
        let _ = ids;
        vec![]
    }

    #[allow(non_snake_case)]
    fn GetProperty(&self, _id: i32, _name: String) -> Value<'static> {
        Value::from(String::new())
    }

    #[allow(non_snake_case)]
    fn Event(&self, id: i32, event_id: String, _data: OwnedValue, _timestamp: u32) {
        if event_id == "clicked" {
            on_click(id);
        }
    }

    #[allow(non_snake_case)]
    fn EventGroup(&self, _ids: Vec<i32>, _event_id: String, _data: OwnedValue, _timestamp: u32) -> Vec<i32> {
        vec![]
    }

    #[allow(non_snake_case)]
    fn AboutToShow(&self, _id: i32) -> bool {
        false
    }

    #[allow(non_snake_case)]
    fn AboutToShowGroup(&self, _ids: Vec<i32>) -> (Vec<i32>, Vec<i32>) {
        (vec![], vec![])
    }
}
