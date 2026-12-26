//! GNOME özel kısayolları (gsettings): kur / kaldır / durum.

use crate::config::Settings;
use crate::gnome::run_timeout;
use std::time::Duration;

pub const SCHEMA: &str = "org.gnome.settings-daemon.plugins.media-keys";
pub const BASE: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/";

/// (gsettings anahtarı, görünen ad, kısayol kimliği, komut)
pub const BINDINGS: [(&str, &str, &str, &str); 3] = [
    ("ekran-alintisi-snip", "Ekran alıntısı", "sys_snip", "snip"),
    ("ekran-alintisi-video", "Ekran kaydı", "sys_video", "video"),
    ("ekran-alintisi-color", "Renk seçici", "sys_color", "color"),
];

pub const DEFAULT_KEYS: [(&str, &str); 3] = [
    ("sys_snip", "Meta+Shift+S"),
    ("sys_video", "Meta+Shift+R"),
    ("sys_color", "Meta+Shift+C"),
];

pub fn to_gnome(seq: &str) -> String {
    let parts: Vec<&str> = seq.split('+').filter(|s| !s.is_empty()).collect();
    if parts.is_empty() {
        return String::new();
    }
    let key = parts[parts.len() - 1];
    let mut out = String::new();
    for m in &parts[..parts.len() - 1] {
        let g = match m.to_lowercase().as_str() {
            "ctrl" | "control" => "<Control>",
            "alt" => "<Alt>",
            "shift" => "<Shift>",
            "meta" | "super" => "<Super>",
            _ => return String::new(),
        };
        out.push_str(g);
    }
    let kl = key.to_lowercase();
    let k: String = match kl.as_str() {
        "print" => "Print".into(),
        "space" => "space".into(),
        "esc" | "escape" => "Escape".into(),
        "return" | "enter" => "Return".into(),
        "delete" | "del" => "Delete".into(),
        "tab" => "Tab".into(),
        "backspace" => "BackSpace".into(),
        "home" => "Home".into(),
        "end" => "End".into(),
        "pageup" => "Page_Up".into(),
        "pagedown" => "Page_Down".into(),
        "insert" | "ins" => "Insert".into(),
        "up" => "Up".into(),
        "down" => "Down".into(),
        "left" => "Left".into(),
        "right" => "Right".into(),
        "=" => "equal".into(),
        "-" => "minus".into(),
        "," => "comma".into(),
        "." => "period".into(),
        "/" => "slash".into(),
        "\\" => "backslash".into(),
        "`" => "grave".into(),
        "[" => "bracketleft".into(),
        "]" => "bracketright".into(),
        "'" => "apostrophe".into(),
        ";" => "semicolon".into(),
        _ => {
            if key.chars().count() == 1 {
                kl.clone()
            } else if (key.starts_with('f') || key.starts_with('F')) && key[1..].chars().all(|c| c.is_ascii_digit()) {
                key.to_uppercase()
            } else {
                return String::new();
            }
        }
    };
    out.push_str(&k);
    out
}

pub fn pretty(seq: &str) -> String {
    let s = seq.replace("Meta+", "Super+").replace("Meta", "Super");
    if s.is_empty() {
        "kapalı".into()
    } else {
        s
    }
}

fn gsettings(args: &[&str]) -> (i32, String, String) {
    let a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    run_timeout("gsettings", &a, Duration::from_secs(4)).unwrap_or((1, String::new(), "gsettings hatası".into()))
}

fn get_list() -> Vec<String> {
    let (code, out, _) = gsettings(&["get", SCHEMA, "custom-keybindings"]);
    if code != 0 {
        return vec![];
    }
    let raw = out.trim().trim_start_matches("@as").trim();
    // ['a', 'b'] → ["a", "b"]
    raw.trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .map(|s| s.trim().trim_matches('\'').to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn set_list(items: &[String]) {
    let val = format!("[{}]", items.iter().map(|i| format!("'{i}'")).collect::<Vec<_>>().join(", "));
    let _ = gsettings(&["set", SCHEMA, "custom-keybindings", &val]);
}

pub fn launcher_path() -> String {
    // Rust ikilisi: ~/.local/bin/ekran-alintisi-rs (Python sürümünün adı ekran-alintisi)
    let local = crate::config::home_dir().join(".local/bin/ekran-alintisi-rs");
    if local.exists() {
        return local.to_string_lossy().to_string();
    }
    let exe = std::env::current_exe().unwrap_or_default();
    exe.to_string_lossy().to_string()
}

fn binding_for(sid: &str, settings: Option<&Settings>) -> String {
    let seq = match settings {
        Some(st) => {
            let stored = st.get("keys").get(sid).and_then(|v| v.as_str()).map(String::from);
            stored.or_else(|| DEFAULT_KEYS.iter().find(|(k, _)| *k == sid).map(|(_, v)| v.to_string())).unwrap_or_default()
        }
        None => DEFAULT_KEYS.iter().find(|(k, _)| *k == sid).map(|(_, v)| v.to_string()).unwrap_or_default(),
    };
    to_gnome(&seq)
}

/// Kısayolları GNOME'a kurar. Dönen: (kurulanlar, hatalar, kapatılanlar).
pub fn install(settings: Option<&Settings>) -> (Vec<String>, Vec<String>, Vec<String>) {
    let mut ok = vec![];
    let mut errors = vec![];
    let mut off = vec![];
    let mut cur = get_list();
    let binp = launcher_path();
    for (key, name, sid, cmd) in BINDINGS {
        let path = format!("{BASE}{key}/");
        let binding = binding_for(sid, settings);
        if binding.is_empty() {
            cur.retain(|p| p != &path);
            off.push(key.to_string());
            continue;
        }
        let schema = format!("{SCHEMA}.custom-keybinding:{path}");
        let r1 = gsettings(&["set", &schema, "name", name]);
        let r2 = gsettings(&["set", &schema, "command", &format!("{binp} {cmd}")]);
        let r3 = gsettings(&["set", &schema, "binding", &binding]);
        let mut bad = String::new();
        for (c, _, e) in [r1, r2, r3] {
            if c != 0 {
                bad = format!("gsettings: {}", e.trim());
                break;
            }
        }
        if bad.is_empty() {
            ok.push(key.to_string());
            if !cur.contains(&path) {
                cur.push(path);
            }
        } else {
            errors.push(bad);
        }
    }
    set_list(&cur);
    (ok, errors, off)
}

pub fn uninstall() -> Vec<String> {
    let cur = get_list();
    let mut keep = vec![];
    let mut removed = vec![];
    for p in cur {
        if BINDINGS.iter().any(|(k, ..)| p.ends_with(&format!("{k}/"))) {
            removed.push(p);
        } else {
            keep.push(p);
        }
    }
    set_list(&keep);
    removed
}

pub fn status(settings: Option<&Settings>) -> Vec<(String, bool)> {
    let cur = get_list();
    let mut out = vec![];
    for (key, _name, sid, _cmd) in BINDINGS {
        let path = format!("{BASE}{key}/");
        let binding = binding_for(sid, settings);
        if binding.is_empty() {
            out.push((key.to_string(), !cur.contains(&path)));
            continue;
        }
        let mut good = cur.contains(&path);
        if good {
            let schema = format!("{SCHEMA}.custom-keybinding:{path}");
            let (_, o, _) = gsettings(&["get", &schema, "binding"]);
            good = o.trim().trim_matches('\'').to_lowercase() == binding.to_lowercase();
        }
        out.push((key.to_string(), good));
    }
    out
}
