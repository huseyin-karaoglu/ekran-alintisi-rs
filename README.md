# Ekran Alıntısı — Rust sürümü

Windows 11 **Ekran Alıntısı ve Taslak**'ın GNOME/Wayland karşılığının Rust dilinde yeniden yazımı.
Python sürümü (`../ekran-alintisi`) referans uygulama olarak durur; bu klasör bağımsızdır.

## Yığın (bağımlılıksız, saf Rust)

| Katman | Seçim | Neden |
|---|---|---|
| Arayüz | `eframe` / `egui` 0.38 (glow, Wayland + X11) | Saf Rust; GTK4 geliştirme paketi (sudo) gerekmez; saydam/hud pencereler ve özel çizim kolay |
| Ayar | `serde_json` | Python sürümüyle **aynı** `~/.config/ekran-alintisi/config.json` dosyası |
| Görüntü | `image` | PNG/JPEG/BMP kodlama-çözme |
| GNOME köprüsü | `gdbus` / `gsettings` alt süreçleri (sonra `zbus`) | Screencast, portal, PickColor, kısayol yazımı şimdilik Python yardımcılarıyla aynı çağrılar |

## Kurulum ve çalıştırma

```bash
# Rust araç zinciri (rustup, ~/.cargo)
~/.cargo/bin/cargo build --release
~/.cargo/bin/cargo run -- --version
~/.cargo/bin/cargo run -- home        # ana pencere
~/.cargo/bin/cargo test               # birim testleri
```

## Taşıma durumu (Python → Rust)

| Python modülü | Rol | Rust karşılığı | Durum |
|---|---|---|---|
| `app/config.py` | sabitler, ayarlar, profiller, dosya adı | `src/config.rs` | ✅ taşındı |
| `app/theme.py` | Fluent Koyu/Açık/Auto palet | `src/theme.rs` | ✅ taşındı (palet + egui stili) |
| `app/home.py` | ana pencere | `src/home.rs` | 🟡 ilk iskelet (Yeni menüsü, mod, gecikme, son alıntılar) |
| `app/main.py` | CLI, tek örnek, denetleyici | `src/main.rs` | 🟡 CLI ayrıştırma; komutlar henüz bağlanmadı |
| `helpers/*.py` | Screencast/portal/PickColor | — | ⬜ |
| `app/capture.py` | yakalama katmanı, seçim, sayaç | — | ⬜ |
| `app/livepick.py` | saydam renk seçici (canlı kod hapı) | — | ⬜ |
| `app/editor.py`, `canvas.py`, `annotate.py` | düzenleyici | — | ⬜ |
| `app/recorder.py`, `recorderbar.py`, `videoeditor.py`, `videoplayer.py` | ekran kaydı + oynatıcı | — | ⬜ |
| `app/ocr.py` | OCR, tablo, redaksiyon | — | ⬜ |
| `app/settings_dialog.py`, `widgets.py`, `icons.py` | ayarlar, parçalar, ikonlar | — | ⬜ |
| `app/shortcuts*.py`, `hotkeys.py` | kısayollar | — | ⬜ |
| `app/gnomewindows.py`, `x11windows.py`, `gnomepick.py`, `detect.py` | pencere listesi/kestirim | — | ⬜ |
| `app/actions.py`, `fileio.py`, `visualsearch.py` | menüler, dosya, görsel arama | — | ⬜ |
| `extension/ea-windowlist@ekranalintisi.dev` | GNOME Shell köprüsü | (JS — değişmeden kalır) | ✅ ortak |
| `install.sh` | kurulum | — | ⬜ |

## Arayüz ilkeleri

- Tüm metinler Türkçe; pencere başlıkları/ipuçları Python sürümüyle aynı.
- Windows 11 Fluent: koyu arka plan `#202020`, vurgu `#60cdff` (açık tema `#f3f3f3` / `#005fb8`).
- Çerçevesiz pencereler; sürükleme başlık çubuğunda, boyutlandırma pencere yöneticisinde.
- Ayar dosyası ve klasör yolları (`~/.config/ekran-alintisi`, `~/.cache/ekran-alintisi`) Python sürümüyle ortak.
