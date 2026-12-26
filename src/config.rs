//! Uygulama sabitleri, yollar ve ayarlar (Win11 Ekran Alıntısı Aracı karşılığı).
//!
//! Ayar dosyası Python sürümüyle birebir uyumludur:
//! `~/.config/ekran-alintisi/config.json` — aynı anahtarlar, aynı profil yapısı.

use serde_json::{Map, Value, json};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub const APP_NAME: &str = "Ekran Alıntısı";
pub const APP_ID: &str = "ekran-alintisi";
pub const VERSION: &str = "1.0.0";
pub const DEFAULT_PROFILE: &str = "Varsayılan";
pub const SYSTEM_PYTHON: &str = "/usr/bin/python3";

pub const MODE_ORDER: [&str; 5] = ["rect", "freeform", "window", "full", "video"];

pub fn mode_label(mode: &str) -> &'static str {
    match mode {
        "rect" => "Dikdörtgen",
        "freeform" => "Serbest biçimli",
        "window" => "Pencere",
        "full" => "Tam ekran",
        "video" => "Video",
        "color" => "Renk seçici",
        _ => "Bilinmeyen",
    }
}

pub fn audio_source_label(src: &str) -> &'static str {
    match src {
        "none" => "Sessiz (ses kaydı yok)",
        "mic" => "Mikrofon",
        "system" => "Sistem sesi (hoparlör çıkışı)",
        "both" => "Mikrofon + Sistem sesi",
        _ => "Sessiz (ses kaydı yok)",
    }
}

/// Profil dosyasına kaydedilen ayar anahtarları (recent/profiles/profile hariç).
pub const PROFILE_KEYS: &[&str] = &[
    "mode",
    "delay",
    "perfect",
    "quick_mark",
    "auto_save",
    "snips_dir",
    "videos_dir",
    "html_add_url",
    "copy_to_clipboard",
    "video_fps",
    "video_format",
    "mic_default",
    "audio_source",
    "video_volume",
    "video_muted",
    "ocr_lang",
    "tray",
    "name_prefix",
    "silent_capture",
    "theme",
    "pen_color",
    "pen_size",
    "hl_color",
    "hl_size",
    "shape_color",
    "shape_size",
    "shape_fill",
    "emoji_size",
];

pub fn config_dir() -> PathBuf {
    let base = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| home_dir().join(".config"));
    base.join(APP_ID)
}

pub fn cache_dir() -> PathBuf {
    let base = env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| home_dir().join(".cache"));
    base.join(APP_ID)
}

pub fn config_file() -> PathBuf {
    config_dir().join("config.json")
}

pub fn home_dir() -> PathBuf {
    env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"))
}

/// `~` ile başlayan yolu genişletir.
pub fn expand_user(path: &str) -> PathBuf {
    if path == "~" {
        return home_dir();
    }
    if let Some(rest) = path.strip_prefix("~/") {
        return home_dir().join(rest);
    }
    PathBuf::from(path)
}

pub fn defaults() -> Map<String, Value> {
    let home = home_dir();
    let mut m = Map::new();
    let mut put = |k: &str, v: Value| {
        m.insert(k.to_string(), v);
    };
    put("mode", json!("rect"));
    put("delay", json!(0));
    put("perfect", json!(false));
    put("quick_mark", json!(false));
    put("auto_save", json!(true));
    put("snips_dir", json!(home.join("Pictures/Screenshots").to_string_lossy()));
    put("videos_dir", json!(home.join("Videos/Ekran Kayıtları").to_string_lossy()));
    put("html_add_url", json!(false));
    put("copy_to_clipboard", json!(true));
    put("video_fps", json!(30));
    put("video_format", json!("mp4"));
    put("name_prefix", json!(""));
    put("silent_capture", json!(true));
    put("mic_default", json!(false));
    put("audio_source", json!("system"));
    put("video_volume", json!(100));
    put("video_muted", json!(false));
    put("ocr_lang", json!("tr"));
    put("tray", json!(true));
    put("pen_color", json!("#e81123"));
    put("pen_size", json!(4));
    put("hl_color", json!("#fff100"));
    put("hl_size", json!(18));
    put("shape_color", json!("#e81123"));
    put("shape_size", json!(4));
    put("shape_fill", json!(false));
    put("emoji_size", json!(44));
    put("theme", json!("auto"));
    put("save_filter", json!(""));
    put("color_native", json!(true));
    put("color_mode", json!("live"));
    put("color_fmt", json!("HEX"));
    put("keys", json!({}));
    put("profile", json!(DEFAULT_PROFILE));
    put("profiles", json!({}));
    put("recent", json!([]));
    m
}

/// JSON tabanlı ayar sözlüğü; eksik alanlar `defaults()` ile tamamlanır.
#[derive(Clone, Debug)]
pub struct Settings {
    data: Map<String, Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Self::new()
    }
}

impl Settings {
    pub fn new() -> Self {
        let mut s = Settings { data: defaults() };
        s.load();
        s
    }

    pub fn load(&mut self) {
        let Ok(text) = fs::read_to_string(config_file()) else { return };
        let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&text) else { return };
        let defs = defaults();
        for (k, v) in map {
            // None değerler (eski sürümden kalan eksik alanlar) varsayılana düşer
            if v.is_null() {
                if let Some(d) = defs.get(&k) {
                    self.data.insert(k, d.clone());
                    continue;
                }
            }
            self.data.insert(k, v);
        }
    }

    pub fn save(&self) {
        let dir = config_dir();
        if fs::create_dir_all(&dir).is_err() {
            return;
        }
        let path = config_file();
        let tmp = path.with_extension("tmp");
        let text = serde_json::to_string_pretty(&Value::Object(self.data.clone()))
            .unwrap_or_else(|_| "{}".into());
        if fs::write(&tmp, text).is_ok() {
            let _ = fs::rename(&tmp, &path);
        }
    }

    // --- değer erişimi -----------------------------------------------------

    pub fn get(&self, key: &str) -> &Value {
        self.data.get(key).unwrap_or(&Value::Null)
    }

    pub fn get_str(&self, key: &str) -> String {
        match self.get(key) {
            Value::String(s) => s.clone(),
            Value::Null => String::new(),
            other => other.to_string(),
        }
    }

    pub fn get_bool(&self, key: &str) -> bool {
        self.get(key).as_bool().unwrap_or(false)
    }

    pub fn get_i64(&self, key: &str) -> i64 {
        self.get(key).as_i64().unwrap_or(0)
    }

    pub fn set(&mut self, key: &str, value: Value) {
        self.data.insert(key.to_string(), value);
    }

    pub fn set_str(&mut self, key: &str, value: &str) {
        self.set(key, Value::String(value.to_string()));
    }

    pub fn set_bool(&mut self, key: &str, value: bool) {
        self.set(key, Value::Bool(value));
    }

    pub fn set_i64(&mut self, key: &str, value: i64) {
        self.set(key, json!(value));
    }

    // --- klasörler ---------------------------------------------------------

    /// Kısayol ayarı tanımlı mı (`keys` sözlüğünde anahtar var mı).
    pub fn has_key(&self, sid: &str) -> bool {
        self.get("keys").get(sid).is_some()
    }

    /// Kısayol dizisi ("" = kapalı ya da tanımsız).
    pub fn get_key(&self, sid: &str) -> String {
        self.get("keys").get(sid).and_then(|v| v.as_str()).map(String::from).unwrap_or_default()
    }

    pub fn set_key(&mut self, sid: &str, value: &str) {
        let mut m = self.get("keys").as_object().cloned().unwrap_or_default();
        if value.is_empty() {
            m.remove(sid);
        } else {
            m.insert(sid.to_string(), serde_json::json!(value));
        }
        self.set("keys", serde_json::Value::Object(m));
    }

    pub fn remove_key(&mut self, sid: &str) {
        let mut m = self.get("keys").as_object().cloned().unwrap_or_default();
        m.remove(sid);
        self.set("keys", serde_json::Value::Object(m));
    }

    pub fn snips_dir(&self) -> PathBuf {
        let p = expand_user(&self.get_str("snips_dir"));
        let _ = fs::create_dir_all(&p);
        p
    }

    pub fn videos_dir(&self) -> PathBuf {
        let p = expand_user(&self.get_str("videos_dir"));
        let _ = fs::create_dir_all(&p);
        p
    }

    pub fn recent(&self) -> Vec<String> {
        self.get("recent")
            .as_array()
            .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
            .unwrap_or_default()
    }

    pub fn add_recent(&mut self, path: &str) {
        let mut list = vec![path.to_string()];
        for p in self.recent() {
            if p != path {
                list.push(p);
            }
        }
        list.truncate(12);
        self.set("recent", json!(list));
        self.save();
    }

    // --- profiller ---------------------------------------------------------

    pub fn snapshot(&self) -> Map<String, Value> {
        let defs = defaults();
        let mut out = Map::new();
        for k in PROFILE_KEYS {
            let v = self.data.get(*k).cloned().or_else(|| defs.get(*k).cloned()).unwrap_or(Value::Null);
            out.insert((*k).to_string(), v);
        }
        out
    }

    pub fn profile_names(&self) -> Vec<String> {
        let mut extra: Vec<String> = self
            .get("profiles")
            .as_object()
            .map(|o| o.keys().filter(|k| !k.is_empty() && *k != DEFAULT_PROFILE).cloned().collect())
            .unwrap_or_default();
        extra.sort();
        let mut out = vec![DEFAULT_PROFILE.to_string()];
        out.extend(extra);
        out
    }

    pub fn apply_profile_values(&mut self, name: &str) {
        if name == DEFAULT_PROFILE {
            let defs = defaults();
            for k in PROFILE_KEYS {
                if let Some(v) = defs.get(*k) {
                    self.data.insert((*k).to_string(), v.clone());
                }
            }
        } else {
            let prof = self
                .get("profiles")
                .as_object()
                .and_then(|o| o.get(name).cloned())
                .unwrap_or(Value::Null);
            if let Value::Object(p) = prof {
                for k in PROFILE_KEYS {
                    if let Some(v) = p.get(*k) {
                        self.data.insert((*k).to_string(), v.clone());
                    }
                }
            }
        }
        self.set_str("profile", name);
    }

    /// Profili etkin yapar ve değerlerini uygular. Bilinmeyen ad → false.
    pub fn select_profile(&mut self, name: &str) -> bool {
        let name = name.trim();
        let known = name == DEFAULT_PROFILE
            || self.get("profiles").as_object().map(|o| o.contains_key(name)).unwrap_or(false);
        if !known {
            return false;
        }
        self.apply_profile_values(name);
        self.save();
        true
    }

    /// Geçerli ayarları profile kaydeder ve o profili etkin yapar.
    pub fn save_profile(&mut self, name: &str) -> String {
        let name = if name.trim().is_empty() { DEFAULT_PROFILE } else { name.trim() }.to_string();
        if name != DEFAULT_PROFILE {
            let snap = Value::Object(self.snapshot());
            match self.data.entry("profiles").or_insert_with(|| json!({})) {
                Value::Object(o) => {
                    o.insert(name.clone(), snap);
                }
                other => {
                    *other = json!({ name.clone(): snap });
                }
            }
        }
        self.set_str("profile", &name);
        self.save();
        name
    }

    pub fn delete_profile(&mut self, name: &str) -> bool {
        if name == DEFAULT_PROFILE {
            return false;
        }
        let removed = match self.data.get_mut("profiles") {
            Some(Value::Object(o)) => o.remove(name).is_some(),
            _ => false,
        };
        if !removed {
            return false;
        }
        self.save();
        if self.get_str("profile") == name {
            self.select_profile(DEFAULT_PROFILE);
        }
        true
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(&Value::Object(self.data.clone())).unwrap_or_default()
    }
}

/// Windows'taki 'Screenshot 2024-01-01 123456.png' biçiminin Türkçesi.
pub fn timestamp_name(prefix: &str, ext: &str, when: &formatted_now::Now) -> String {
    let name = format!("{} {}{}", prefix, when, ext);
    name.trim_start().to_string()
}

/// Yerel saat biçimlendirmesi için küçük yardımcı (kronolojik ad: YYYY-AA-GG SS-DD-SS).
pub mod formatted_now {
    use std::time::{SystemTime, UNIX_EPOCH};

    pub struct Now {
        pub year: i64,
        pub month: u32,
        pub day: u32,
        pub hour: u32,
        pub minute: u32,
        pub second: u32,
    }

    impl std::fmt::Display for Now {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(
                f,
                "{:04}-{:02}-{:02} {:02}-{:02}-{:02}",
                self.year, self.month, self.day, self.hour, self.minute, self.second
            )
        }
    }

    /// Yerel saat (TZ için `date` komutuna danışmadan: libc `localtime_r`).
    pub fn local_now() -> Now {
        let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
        let mut tm: libc_tm = unsafe { std::mem::zeroed() };
        let t = secs as LibcTimeT;
        unsafe {
            localtime_r(&t, &mut tm);
        }
        Now {
            year: tm.tm_year as i64 + 1900,
            month: (tm.tm_mon + 1) as u32,
            day: tm.tm_mday as u32,
            hour: tm.tm_hour as u32,
            minute: tm.tm_min as u32,
            second: tm.tm_sec as u32,
        }
    }

    #[repr(C)]
    struct libc_tm {
        tm_sec: i32,
        tm_min: i32,
        tm_hour: i32,
        tm_mday: i32,
        tm_mon: i32,
        tm_year: i32,
        tm_wday: i32,
        tm_yday: i32,
        tm_isdst: i32,
        tm_gmtoff: i64,
        tm_zone: *const i8,
    }

    type LibcTimeT = i64;

    unsafe extern "C" {
        fn localtime_r(timep: *const LibcTimeT, result: *mut libc_tm) -> *mut libc_tm;
    }
}

/// Çakışmada ` (2)`, ` (3)`… ekler.
pub fn unique_path(directory: &Path, name: &str) -> PathBuf {
    let p = directory.join(name);
    if !p.exists() {
        return p;
    }
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let ext = p.extension().map(|s| format!(".{}", s.to_string_lossy())).unwrap_or_default();
    for i in 2..1000 {
        let cand = directory.join(format!("{stem} ({i}){ext}"));
        if !cand.exists() {
            return cand;
        }
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_have_all_profile_keys() {
        let d = defaults();
        for k in PROFILE_KEYS {
            assert!(d.contains_key(*k), "eksik varsayılan: {k}");
        }
    }

    #[test]
    fn unique_path_adds_counter() {
        let dir = std::env::temp_dir().join(format!("ea-rs-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("a.png"), b"x").unwrap();
        let p = unique_path(&dir, "a.png");
        assert_eq!(p.file_name().unwrap().to_string_lossy(), "a (2).png");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn timestamp_name_matches_python_format() {
        let n = formatted_now::Now { year: 2026, month: 12, day: 24, hour: 20, minute: 5, second: 9 };
        assert_eq!(timestamp_name("", ".png", &n), "2026-12-24 20-05-09.png");
        assert_eq!(timestamp_name("Ekran", ".png", &n), "Ekran 2026-12-24 20-05-09.png");
    }
}
