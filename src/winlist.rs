//! Görünür pencere listesi: GNOME Shell köprüsü → XWayland (x11rb) → boş.
//!
//! Python sürümündeki `app/gnomewindows.py` + `app/x11windows.py` ile aynı kaynak sırası.
//! Her kayıt: {x, y, w, h, title, cls, stack}; stack büyük = üstte.

use crate::gnome::{self, WindowInfo};
use std::sync::Mutex;
use std::time::{Duration, Instant};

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

fn is_app_window(it: &WindowInfo) -> bool {
    let cls = it.cls.trim().to_lowercase();
    let title = it.title.trim().to_lowercase();
    if BAD_CLASSES.contains(&cls.as_str()) || BAD_TITLES.contains(&title.as_str()) {
        return false;
    }
    it.w >= 120 && it.h >= 80
}

// ------------------------------------------------------------------ GNOME eklentisi

fn from_extension() -> Vec<WindowInfo> {
    gnome::list_windows()
}

// ------------------------------------------------------------------ XWayland (x11rb)

pub fn x11_windows() -> Vec<WindowInfo> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{Atom, AtomEnum, ConnectionExt, MapState, Window};
    if std::env::var("DISPLAY").is_err() {
        unsafe {
            std::env::set_var("DISPLAY", ":0");
        }
    }
    let Ok((conn, screen_num)) = x11rb::connect(None) else { return vec![] };
    let root = conn.setup().roots[screen_num].root;
    let atom = |name: &str| -> Option<Atom> {
        conn.intern_atom(false, name.as_bytes()).ok()?.reply().ok().map(|r| r.atom)
    };
    let (Some(a_list), Some(a_stack), Some(a_state), Some(a_type)) = (
        atom("_NET_CLIENT_LIST"),
        atom("_NET_CLIENT_LIST_STACKING"),
        atom("_NET_WM_STATE"),
        atom("_NET_WM_WINDOW_TYPE"),
    ) else {
        return vec![];
    };
    let type_ok: Vec<Atom> = ["_NET_WM_WINDOW_TYPE_NORMAL", "_NET_WM_WINDOW_TYPE_DIALOG", "_NET_WM_WINDOW_TYPE_UTILITY"]
        .iter()
        .filter_map(|n| atom(n))
        .collect();
    let hidden = atom("_NET_WM_STATE_HIDDEN").unwrap_or(0);
    let a_netname = atom("_NET_WM_NAME").unwrap_or(0);
    let a_utf8 = atom("UTF8_STRING").unwrap_or(0);

    let values = |w: Window, a: Atom, ty: Atom| -> Vec<u32> {
        conn.get_property(false, w, a, ty, 0, 4096)
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|r| r.value32().map(|it| it.collect()))
            .unwrap_or_default()
    };
    let stack = values(root, a_stack, AtomEnum::WINDOW.into());
    let order: std::collections::HashMap<u32, usize> = stack.iter().enumerate().map(|(i, w)| (*w, i)).collect();
    let mut wids = values(root, a_list, AtomEnum::WINDOW.into());
    if wids.is_empty() {
        wids = stack.clone();
    }
    let mut out: Vec<WindowInfo> = vec![];
    for wid in wids {
        let Ok(attrs) = conn.get_window_attributes(wid).ok().and_then(|c| c.reply().ok()).ok_or(()) else { continue };
        if attrs.map_state != MapState::VIEWABLE {
            continue;
        }
        let states = values(wid, a_state, AtomEnum::ATOM.into());
        if hidden != 0 && states.contains(&hidden) {
            continue;
        }
        let types = values(wid, a_type, AtomEnum::ATOM.into());
        if !types.is_empty() && !types.iter().any(|t| type_ok.contains(t)) {
            continue;
        }
        let Ok(geo) = conn.get_geometry(wid).ok().and_then(|c| c.reply().ok()).ok_or(()) else { continue };
        if geo.width < 64 || geo.height < 64 {
            continue;
        }
        let Ok(tr) = conn.translate_coordinates(wid, root, 0, 0).ok().and_then(|c| c.reply().ok()).ok_or(()) else { continue };
        let title = conn
            .get_property(false, wid, a_netname, a_utf8, 0, 1024)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|r| String::from_utf8_lossy(&r.value).to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                conn.get_property(false, wid, AtomEnum::WM_NAME, AtomEnum::STRING, 0, 1024)
                    .ok()
                    .and_then(|c| c.reply().ok())
                    .map(|r| String::from_utf8_lossy(&r.value).to_string())
            })
            .unwrap_or_default();
        let cls = conn
            .get_property(false, wid, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 256)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|r| {
                let parts: Vec<String> = r.value.split(|b| *b == 0).filter(|p| !p.is_empty()).map(|p| String::from_utf8_lossy(p).to_string()).collect();
                // Python: wm_class[0] = örnek adı (instance)
                parts.first().cloned().or_else(|| parts.get(1).cloned()).unwrap_or_default()
            })
            .unwrap_or_default();
        out.push(WindowInfo {
            x: tr.dst_x as i32,
            y: tr.dst_y as i32,
            w: geo.width as i32,
            h: geo.height as i32,
            title,
            cls,
            stack: order.get(&wid).map(|i| *i as i32).unwrap_or(0),
        });
    }
    out.sort_by_key(|w| -w.stack);
    out
}

// ------------------------------------------------------------------ birleşik liste (önbellekli)

static CACHE: Mutex<Option<(Instant, Vec<WindowInfo>)>> = Mutex::new(None);

pub fn list_windows(use_cache: bool) -> Vec<WindowInfo> {
    if use_cache {
        if let Ok(g) = CACHE.lock() {
            if let Some((t, items)) = &*g {
                if t.elapsed() < Duration::from_millis(1200) {
                    return items.clone();
                }
            }
        }
    }
    let mut items = from_extension();
    if items.is_empty() {
        items = x11_windows();
    }
    items.retain(is_app_window);
    if let Ok(mut g) = CACHE.lock() {
        *g = Some((Instant::now(), items.clone()));
    }
    items
}

/// Pencere listesi kaynağı (tanılama için): "extension" | "x11" | "none".
pub fn source() -> &'static str {
    if !from_extension().is_empty() {
        "extension"
    } else if !x11_windows().is_empty() {
        "x11"
    } else {
        "none"
    }
}
