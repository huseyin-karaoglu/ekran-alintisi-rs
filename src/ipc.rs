//! Tek örnek: Unix soketi üzerinden komut iletme (`ekran-alintisi snip rect` → çalışan örnek).

use crate::config::cache_dir;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::thread;

unsafe extern "C" {
    fn getuid() -> u32;
}

pub fn socket_path() -> PathBuf {
    let uid = unsafe { getuid() };
    cache_dir().join(format!("ipc-{uid}.sock"))
}

/// GUI döngüsü uyurken gelen komutun işlenmesi için: ana pencere egui bağlamını kaydeder,
/// dinleyici iş parçacığı komut geldiğinde `request_repaint()` çağırır.
static WAKE: std::sync::OnceLock<egui::Context> = std::sync::OnceLock::new();

pub fn set_wake_ctx(ctx: egui::Context) {
    let _ = WAKE.set(ctx);
}

fn wake() {
    if let Some(c) = WAKE.get() {
        c.request_repaint();
    }
}

pub struct IpcHandle {
    pub path: PathBuf,
    pub rx: Receiver<String>,
}

/// Dinleyiciyi başlatır; soket zaten kullanımdaysa `None` (uygulama zaten açık).
pub fn start_server() -> Option<IpcHandle> {
    let path = socket_path();
    let _ = std::fs::create_dir_all(path.parent().unwrap_or(std::path::Path::new("/tmp")));
    if path.exists() {
        // eski/ölü soket mi? bağlanmayı dene
        if UnixStream::connect(&path).is_ok() {
            return None;
        }
        let _ = std::fs::remove_file(&path);
    }
    let listener = UnixListener::bind(&path).ok()?;
    let (tx, rx) = mpsc::channel::<String>();
    let p2 = path.clone();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            if reader.read_line(&mut line).is_ok() {
                let line = line.trim().to_string();
                if !line.is_empty() {
                    let _ = tx.send(line);
                    wake();
                }
            }
        }
        let _ = std::fs::remove_file(&p2);
    });
    Some(IpcHandle { path, rx })
}

/// Çalışan örneğe komut gönderir.
pub fn send_command(line: &str) -> bool {
    let path = socket_path();
    match UnixStream::connect(&path) {
        Ok(mut s) => {
            let ok = writeln!(s, "{line}").is_ok();
            let _ = s.flush();
            ok
        }
        Err(_) => false,
    }
}
