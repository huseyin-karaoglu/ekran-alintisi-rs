#!/usr/bin/env bash
# Ekran Alıntısı (Rust sürümü) kurulumu: release derle, ~/.local/bin'e kopyala.
set -euo pipefail

ROOT="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
BIN_DIR="${HOME}/.local/bin"
CARGO="${HOME}/.cargo/bin/cargo"

echo "1/3  Rust araç zinciri kontrol ediliyor…"
if [ ! -x "$CARGO" ]; then
  if command -v cargo >/dev/null 2>&1; then
    CARGO="$(command -v cargo)"
  else
    echo "HATA: cargo bulunamadı. Rust kurun: https://rustup.rs" >&2
    exit 1
  fi
fi

echo "2/3  Release derleniyor…"
cd "$ROOT"
"$CARGO" build --release

echo "3/3  ${BIN_DIR}/ekran-alintisi-rs kuruluyor…"
mkdir -p "$BIN_DIR"
install -m 0755 "$ROOT/target/release/ekran-alintisi" "$BIN_DIR/ekran-alintisi-rs"

# Masaüstü menüsü + simge
APPS="${HOME}/.local/share/applications"
ICON="${HOME}/.local/share/icons/hicolor/256x256/apps"
mkdir -p "$APPS" "$ICON"
install -m 0644 "$ROOT/assets/icon-256.png" "$ICON/ekran-alintisi-rs.png" 2>/dev/null || true
cat > "$APPS/ekran-alintisi-rs.desktop" <<DESK
[Desktop Entry]
Type=Application
Name=Ekran Alıntısı (Rust)
Name[en]=Snipping Tool (Rust)
Comment=Ekran alıntısı yakala, işaretle, kaydet; ekran kaydı al ve GIF'e çevir
Exec=${BIN_DIR}/ekran-alintisi-rs home
Icon=ekran-alintisi-rs
Terminal=false
Categories=Utility;Graphics;
StartupNotify=true
Actions=snip;video;color;

[Desktop Action snip]
Name=Ekran alıntısı yakala
Exec=${BIN_DIR}/ekran-alintisi-rs snip

[Desktop Action video]
Name=Ekran kaydı başlat
Exec=${BIN_DIR}/ekran-alintisi-rs video

[Desktop Action color]
Name=Renk seçici
Exec=${BIN_DIR}/ekran-alintisi-rs color
DESK
update-desktop-database "$APPS" >/dev/null 2>&1 || true

echo "Tamam: ${BIN_DIR}/ekran-alintisi-rs"
echo "  Çalıştır: ekran-alintisi-rs home"
echo "  Kısayollar: ekran-alintisi-rs hotkeys install"
