//! Uygulama günlüğü: `~/.cache/ekran-alintisi/app.log` (Python sürümüyle aynı dosya).

use crate::config::cache_dir;
use std::fs::OpenOptions;
use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

fn stamp() -> String {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    // yerel saat için libc localtime
    let mut tm: Tm = unsafe { std::mem::zeroed() };
    let t = secs as i64;
    unsafe {
        localtime_r(&t, &mut tm);
    }
    format!("{:02}:{:02}:{:02}", tm.tm_hour, tm.tm_min, tm.tm_sec)
}

#[repr(C)]
struct Tm {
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

unsafe extern "C" {
    fn localtime_r(timep: *const i64, result: *mut Tm) -> *mut Tm;
}

pub fn log_path() -> std::path::PathBuf {
    cache_dir().join("app.log")
}

/// Günlüğe tek satır yazar: `SS:DD:SS mesaj`.
pub fn log_event(msg: &str) {
    let dir = cache_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(dir.join("app.log")) {
        let _ = writeln!(f, "{} {}", stamp(), msg);
    }
    if std::env::var_os("EA_RS_DEBUG").is_some() {
        eprintln!("{} {}", stamp(), msg);
    }
}
