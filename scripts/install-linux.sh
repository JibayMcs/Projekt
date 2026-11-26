#!/usr/bin/env bash
# Installe Projekt pour l'utilisateur courant, sans droits root :
#   ~/.local/opt/projekt          application (copie de release/linux-unpacked)
#   ~/.local/bin/projekt          lanceur
#   ~/.local/share/applications   entrée de menu
# Le bac à sable de Chromium exige chrome-sandbox appartenant à root (mode 4755). Sans cela,
# le lanceur démarre avec --no-sandbox. Pour l'activer :
#   sudo chown root:root ~/.local/opt/projekt/chrome-sandbox && sudo chmod 4755 ~/.local/opt/projekt/chrome-sandbox
set -euo pipefail
cd "$(dirname "$0")/.."

SRC=release/linux-unpacked
[ -x "$SRC/projekt" ] || { echo "Lancer d'abord : npm run dist:linux" >&2; exit 1; }

DEST="$HOME/.local/opt/projekt"
BIN="$HOME/.local/bin"
APPS="$HOME/.local/share/applications"
mkdir -p "$BIN" "$APPS" "$(dirname "$DEST")"
rm -rf "$DEST.new"
cp -a "$SRC" "$DEST.new"
rm -rf "$DEST"
mv "$DEST.new" "$DEST"

cat > "$BIN/projekt" <<'EOF'
#!/bin/sh
# Lanceur de Projekt (installé par scripts/install-linux.sh).
APP="$HOME/.local/opt/projekt"
SANDBOX="$APP/chrome-sandbox"
if [ "$(stat -c '%u %a' "$SANDBOX" 2>/dev/null)" = "0 4755" ]; then
  exec "$APP/projekt" "$@"
fi
exec "$APP/projekt" --no-sandbox "$@"
EOF
chmod +x "$BIN/projekt"

ICON="$DEST/resources/icon.png"
[ -f "$ICON" ] || ICON=video-display
cat > "$APPS/projekt.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Projekt
Comment=Projection de lumière sur un dessin, pilotable depuis Ableton
Exec=$BIN/projekt %U
Icon=$ICON
Terminal=false
Categories=Graphics;AudioVideo;
StartupWMClass=Projekt
EOF
command -v update-desktop-database >/dev/null && update-desktop-database "$APPS" 2>/dev/null || true
echo "Projekt installé dans $DEST ; lancer avec : projekt"
