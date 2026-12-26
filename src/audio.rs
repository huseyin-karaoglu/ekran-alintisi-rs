//! Kayıt sesi: PipeWire `pw-record` ile mikrofon / sistem sesi (hoparlör monitörü).
//!
//! - `mic`    → varsayılan kaynak (mikrofon)
//! - `system` → varsayılan çıkış aygıtının monitörü (hoparlör sesi)
//! - `both`   → ikisi ayrı ayrı kaydedilir, ffmpeg'de amix ile karıştırılır

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

unsafe extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

const SIGTERM: i32 = 15;

pub struct AudioRec {
    children: Vec<Child>,
    /// Kaydedilen wav dosyaları (1 ya da 2).
    pub wavs: Vec<PathBuf>,
}

fn node_names() -> Vec<(String, String)> {
    // (media.class, node.name)
    let Ok(out) = Command::new("pw-dump").stderr(Stdio::null()).output() else {
        return vec![];
    };
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(&out.stdout) else {
        return vec![];
    };
    let mut res = Vec::new();
    let Some(arr) = v.as_array() else { return res };
    for n in arr {
        let p = n.get("info").and_then(|i| i.get("props"));
        let Some(p) = p else { continue };
        let Some(class) = p.get("media.class").and_then(|x| x.as_str()) else { continue };
        let Some(name) = p.get("node.name").and_then(|x| x.as_str()) else { continue };
        res.push((class.to_string(), name.to_string()));
    }
    res
}

/// Varsayılan çıkış aygıtı (hoparlör) adı: sistem sesi için monitör hedefi.
pub fn system_target() -> Option<String> {
    let nodes = node_names();
    // adı "monitor" içeren bir kaynak varsa onu kullan
    if let Some((_, n)) = nodes.iter().find(|(c, n)| c == "Audio/Source" && n.contains("monitor")) {
        return Some(n.clone());
    }
    nodes.iter().find(|(c, _)| c == "Audio/Sink").map(|(_, n)| n.clone())
}

fn spawn_record(target: Option<&str>, path: &Path) -> Option<Child> {
    let mut cmd = Command::new("pw-record");
    if let Some(t) = target {
        cmd.arg("--target").arg(t);
    }
    cmd.arg("--rate").arg("48000").arg("--channels").arg("2").arg(path);
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    cmd.spawn().ok()
}

/// Kayıt başlık: kaynak türüne göre bir ya da iki pw-record süreci açar.
pub fn start(source: &str, dir: &Path, tag: &str) -> Option<AudioRec> {
    if source == "none" || source.is_empty() {
        return None;
    }
    let mut wavs = Vec::new();
    let mut children = Vec::new();
    let want_mic = source == "mic" || source == "both";
    let want_sys = source == "system" || source == "both";
    if want_mic {
        let p = dir.join(format!("mic{tag}.wav"));
        if let Some(c) = spawn_record(None, &p) {
            children.push(c);
            wavs.push(p);
        }
    }
    if want_sys {
        let p = dir.join(format!("system{tag}.wav"));
        let tgt = system_target();
        if let Some(c) = spawn_record(tgt.as_deref(), &p) {
            children.push(c);
            wavs.push(p);
        }
    }
    if children.is_empty() {
        None
    } else {
        Some(AudioRec { children, wavs })
    }
}

/// Kaydı durdurur (SIGTERM → pw-record WAV başlığını düzgün kapatır).
pub fn stop(mut rec: AudioRec) -> Vec<PathBuf> {
    for c in &mut rec.children {
        let pid = c.id() as i32;
        unsafe {
            kill(pid, SIGTERM);
        }
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    for c in &mut rec.children {
        loop {
            match c.try_wait() {
                Ok(Some(_)) => break,
                _ => {
                    if std::time::Instant::now() > deadline {
                        let _ = c.kill();
                        let _ = c.wait();
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(25));
                }
            }
        }
    }
    rec.wavs.retain(|p| std::fs::metadata(p).map(|m| m.len() > 1024).unwrap_or(false));
    rec.wavs
}
