# Ekran Alıntısı — Rust sürümü

Windows 11 **Ekran Alıntısı Aracı**'nın GNOME/Wayland karşılığı — **Rust** ile yazılmış, tek ikili, Türkçe arayüz.

- **Tek dosya, 0 bağımlılık:** `.deb` **8,5 MB** indirme / **≈ 34 MB** kurulu · ikili 33 MB (strip'li)
- **Arayüz:** `eframe` / `egui` 0.38 (glow) · **D-Bus:** `zbus` 6.8 · **Kaydet:** `image` · **Pano:** `arboard`
- **Test:** `cargo test` 20/20
- **Sayfası:** https://huseyin-karaoglu.github.io/ekran-alintisi-rs/

![Ana pencere](docs/img/ana-pencere.png)

## Özellikler

- **Alıntı:** Dikdörtgen · Serbest biçimli · Pencere · Tam ekran · Uygulamadan alıntı · Gecikme (0/1/3/5/10 sn)
  — saydam canlı katman, büyüteç, artı çizgisi, yapışma, iki tıklamayla seçim
- **Düzenleyici:** kalem, vurgulayıcı, dikdörtgen, elips, ok, redaksiyon, metin, kırp, döndür; geri al/yinele;
  Kaydet · Kopyala · Farklı kaydet · Görsel ara · OCR
- **Ekran kaydı:** bölge / pencere / tam ekran · 3-2-1 geri sayım hapı · kayıt çubuğu (Duraklat · Durdur · Sonlandır)
  kaydedilen alanın **dışında** · mp4/webm/mkv/mov/avi · ses (mikrofon / sistem / ikisi) · GIF'e çevir
- **Renk seçici:** saydam katman, imlecin yanında anlık HEX/RGB hapı, tıkla-kopyala
- **Tepsi:** StatusNotifierItem + dbusmenu — tam menü, kayıt denetimleri, gecikme, profiller, Ayarlar, Çıkış
- **Ayarlar:** sekmeler (Genel · Görünüm · Alıntı · Video · Kısayollar), profiller
- **Kısayollar:** `ekran-alintisi-rs hotkeys install` (GNOME özel kısayolları; Super+Shift+S vb.)
- Ana pencere yakalama başlarken tepsiye gizlenir, iş bitince geri gelir
- OCR isteğe bağlı: `EA_OCR_PYTHON` ile EasyOCR içeren yorumlayıcı (venv) verilir; yoksa gerisi tam çalışır

## Kurulum

### .deb (Ubuntu/Debian)

```bash
sudo apt install ./dist/ekran-alintisi_1.0.0_amd64.deb
ekran-alintisi-rs home                 # veya uygulamalar menüsünden "Ekran Alıntısı"
ekran-alintisi-rs hotkeys install      # Super+Shift+S vb.
```

Kaldırma: `sudo apt remove ekran-alintisi`

### Kaynaktan

```bash
export PATH="$HOME/.cargo/bin:$PATH"
cargo build --release                  # target/release/ekran-alintisi
cargo test                             # 20 test
./install.sh                           # ~/.local/bin/ekran-alintisi-rs
```

## Komut satırı

```
ekran-alintisi-rs [home]              ana pencere
ekran-alintisi-rs snip [mod]          rect|freeform|window|full
ekran-alintisi-rs video [mod]         full|window|rect
ekran-alintisi-rs color               renk seçici
ekran-alintisi-rs rec stop|cancel     süren kaydı durdur / iptal et
ekran-alintisi-rs settings            ayarlar penceresi
ekran-alintisi-rs ocr <resim>         görüntüdeki metni tanır (EasyOCR)
ekran-alintisi-rs open <dosya>        dosyayı düzenleyicide / oynatıcıda aç
ekran-alintisi-rs shot <dosya.png>    tam ekran görüntüsü (sessiz)
ekran-alintisi-rs profile [ad]        profiller
ekran-alintisi-rs hotkeys [install|uninstall|status]
ekran-alintisi-rs icon <dosya.png> [boyut]   uygulama simgesi PNG
ekran-alintisi-rs state               durumu günlüğe yazar
ekran-alintisi-rs selftest            hızlı duman testi
```

Tek örnek: uygulama açıkken verilen komutlar `~/.cache/ekran-alintisi/ipc-<uid>.sock` üzerinden çalışan örneğe iletilir.

## Gereksinimler

| Bileşen | Gereksinim |
|---|---|
| OS (bu ikili) | **Ubuntu 26.04+** (glibc ≥ 2.43); Ubuntu 22.04 tabanında derlenirse 22.04 / Debian 12+ / Fedora 36+ / Mint 21+ |
| Masaüstü | GNOME 45+ (Wayland + XWayland), xdg-desktop-portal-gnome, PipeWire, D-Bus |
| Paketler | `libc6, libgl1, libegl1, libxkbcommon-x11-0, libx11-6, libxcursor1, libxrandr2, libxi6, ffmpeg, pipewire-bin` |
| GPU | OpenGL 2.0+ (yazılımsal GL de olur) |
| Tepsi | `ubuntu-appindicators@ubuntu.com` uzantısı |
| Pencere listesi | `ea-windowlist@ekranalintisi.dev` GNOME uzantısı (isteğe bağlı) |
| OCR (isteğe bağlı) | Python 3 + venv + EasyOCR/torch (≈ 1,6 GB) |
| Bellek / disk | ≈ 183 MB RSS (boşta) · 34 MB kurulum |

## Boyutlar

| Kalem | Boyut |
|---|---|
| Kaynak (target hariç) | 844 KB · 21 modül · 9.399 satır |
| Release ikilisi (strip'li) | 33 MB |
| `.deb` indirme / kurulu | **8,5 MB** / **≈ 34 MB** |
| AppImage (tahmin) | ≈ 10 MB |
| Flatpak uygulama katmanı (tahmin) | ≈ 10 MB (+ paylaşılan GNOME runtime ≈ 1,6 GB ilk) |
| Boşta bellek | 183 MB |

## Dosyalar

- Ayar: `~/.config/ekran-alintisi/config.json` (Python sürümüyle ortak)
- Önbellek/log: `~/.cache/ekran-alintisi/`
- Alıntılar: `~/Pictures/Screenshots` · Kayıtlar: `~/Videos/Ekran Kayıtları`

## Belgeler

- [Dağıtım raporu](docs/raporlar/dagitim-raporu.html) — boyutlar, gereksinimler, kurulum, dağıtım şeması
- [Karşılaştırma raporu](docs/raporlar/karsilastirma-raporu.html) — Python (ilk sürüm) ↔ Rust yan yana
- [GitHub Pages sayfası](docs/index.html)

## Not: Python sürümüyle ilişki

Python sürümü ([ekran-alintisi](https://github.com/huseyin-karaoglu/ekran-alintisi)) referans uygulama olarak durur
(≈ 1,8 GB venv ile). Bu Rust sürümü aynı yığını tek ikilide sunar; ayar dosyasını paylaşır.
Video düzenleyici (uygulama içi oynatma/kırpma) henüz Rust'ta yoktur — Python sürümünde vardır.

## Lisans

MIT — bkz. [LICENSE](LICENSE).
