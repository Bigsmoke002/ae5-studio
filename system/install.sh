#!/usr/bin/env bash
# Legt die gebaute App und ihre Systemdateien ab. Vorher bauen: bun run tauri build --no-bundle
#   sudo system/install.sh              nach /usr/local
#   sudo system/install.sh --uninstall  alles wieder entfernen
# Paketbau: DESTDIR=… PREFIX=/usr system/install.sh
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
prefix="${PREFIX:-/usr/local}"
dest="${DESTDIR:-}$prefix"
bin="$root/src-tauri/target/release/ae5-studio"
filter="$root/src-tauri/target/release/libae5_rauschfilter.so"
files=(
  "bin/ae5-studio"
  "lib/ae5-studio/ae5-helper"
  "lib/ae5-studio/libae5_rauschfilter.so"
  "lib/udev/rules.d/99-ae5-studio.rules"
  "share/polkit-1/actions/org.ae5studio.helper.policy"
  "share/applications/ae5-studio.desktop"
  "share/icons/hicolor/32x32/apps/ae5-studio.png"
  "share/icons/hicolor/128x128/apps/ae5-studio.png"
  "share/icons/hicolor/256x256/apps/ae5-studio.png"
  "share/icons/hicolor/scalable/apps/ae5-studio.svg"
)

wake_card() { # Regel sofort anwenden, ohne Neustart
  [[ -z "${DESTDIR:-}" ]] || return 0
  udevadm control --reload
  udevadm trigger --action=change --subsystem-match=pci --attr-match=vendor=0x1102 --attr-match=device=0x0012
}

if [[ "${1:-}" == "--uninstall" ]]; then
  for f in "${files[@]}"; do rm -f "$dest/$f"; done
  rmdir --ignore-fail-on-non-empty "$dest/lib/ae5-studio" 2>/dev/null || true
  [[ -n "${DESTDIR:-}" ]] || udevadm control --reload
  echo "Entfernt."
  exit 0
elif [[ $# -gt 0 ]]; then
  sed -n '2,5p' "$0"
  exit 2
fi

[[ -x "$bin" && -f "$filter" ]] || { echo "Erst bauen: bun run tauri build --no-bundle" >&2; exit 1; }
install -Dm755 "$bin" "$dest/bin/ae5-studio"
install -Dm755 "$root/system/ae5-helper" "$dest/lib/ae5-studio/ae5-helper"
install -Dm755 "$filter" "$dest/lib/ae5-studio/libae5_rauschfilter.so"
install -Dm644 "$root/system/ae5-studio.desktop" "$dest/share/applications/ae5-studio.desktop"
for f in "lib/udev/rules.d/99-ae5-studio.rules" "share/polkit-1/actions/org.ae5studio.helper.policy"; do
  install -d "$dest/$(dirname "$f")"
  sed "s|/usr/lib/ae5-studio|$prefix/lib/ae5-studio|g" "$root/system/$(basename "$f")" >"$dest/$f"
  chmod 644 "$dest/$f"
done
icons="$dest/share/icons/hicolor"
install -Dm644 "$root/src-tauri/icons/32x32.png" "$icons/32x32/apps/ae5-studio.png"
install -Dm644 "$root/src-tauri/icons/128x128.png" "$icons/128x128/apps/ae5-studio.png"
install -Dm644 "$root/src-tauri/icons/128x128@2x.png" "$icons/256x256/apps/ae5-studio.png"
install -Dm644 "$root/src-tauri/icons/icon.svg" "$icons/scalable/apps/ae5-studio.svg"
wake_card
echo "Installiert nach $dest"
