#!/bin/sh
# Per-user installer for Projekt (no sudo).
#   sh install.sh              install or update (idempotent)
#   sh install.sh --uninstall  remove everything this script installed
# Installs into ~/.local/opt/projekt, a launcher in ~/.local/bin/projekt, the .desktop entry
# in ~/.local/share/applications and the hicolor icons. The install folder stays writable by
# the user so the in-app updater can replace files.
set -eu

DATA=${XDG_DATA_HOME:-$HOME/.local/share}
OPT="$HOME/.local/opt/projekt"
BIN="$HOME/.local/bin"
APPS="$DATA/applications"
ICONS="$DATA/icons/hicolor"
DESKTOP="$APPS/projekt.desktop"

refresh_caches() {
  if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$APPS" >/dev/null 2>&1 || true
  fi
  if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "$ICONS" >/dev/null 2>&1 || true
  fi
}

if [ "${1:-}" = "--uninstall" ]; then {
  # Braced block: parsed whole before running, safe even if this script lives in $OPT.
  rm -rf "$OPT"
  rm -f "$BIN/projekt" "$DESKTOP"
  for f in "$ICONS"/*/apps/projekt.png "$ICONS"/*/apps/projekt.svg; do
    [ -e "$f" ] && rm -f "$f"
  done
  refresh_caches
  echo "Projekt est désinstallé. Vos préférences (~/.config/projekt) sont conservées."
  exit 0
}; fi
[ $# -eq 0 ] || { echo "usage : sh install.sh [--uninstall]" >&2; exit 2; }

SRC=$(cd "$(dirname "$0")" && pwd)
[ -x "$SRC/projekt" ] && [ -f "$SRC/projekt.sh" ] || {
  echo "install.sh doit rester dans le dossier Projekt extrait de l'archive." >&2
  exit 1
}

# Copy the whole package (share/ included) next to the target, then swap, so a running or
# half-copied install is never mixed. SRC may be the installed folder itself (relaunch from
# ~/.local/opt/projekt): everything is read from the new copy after the swap.
mkdir -p "$(dirname "$OPT")" "$BIN" "$APPS"
NEW="$OPT.nouveau.$$"
rm -rf "$NEW"
mkdir -p "$NEW"
for item in "$SRC"/* "$SRC"/.[!.]*; do
  [ -e "$item" ] || continue
  case $(basename "$item") in install.sh) continue ;; esac
  cp -a "$item" "$NEW/"
done
# Keep a copy so `sh ~/.local/opt/projekt/install.sh --uninstall` works without the archive.
cp "$SRC/install.sh" "$NEW/install.sh"
rm -rf "$OPT.ancien"
[ -e "$OPT" ] && mv "$OPT" "$OPT.ancien"
mv "$NEW" "$OPT"
rm -rf "$OPT.ancien"

# Launcher on the PATH (~/.local/bin).
cat > "$BIN/projekt" <<LANCEUR
#!/bin/sh
exec "$OPT/projekt.sh" "\$@"
LANCEUR
chmod +x "$BIN/projekt"

# Desktop entry with an absolute Exec, so it works even when ~/.local/bin is not on the PATH, and
# an absolute Icon: GNOME Shell does not reload the user icon theme during a session, so a themed
# name added now would show the generic icon until the next login.
# Read from the installed copy (share/ is part of it), not from SRC which may be gone after the swap.
sed -e "s|^Exec=.*|Exec=$BIN/projekt %f|" \
    -e "s|^Icon=.*|Icon=$ICONS/scalable/apps/projekt.svg|" \
    "$OPT/share/applications/projekt.desktop" > "$DESKTOP"
touch "$DESKTOP"

# Icons.
for f in "$OPT"/share/icons/hicolor/*/apps/*; do
  [ -f "$f" ] || continue
  rel=${f#"$OPT"/share/icons/hicolor/}
  mkdir -p "$ICONS/$(dirname "$rel")"
  cp "$f" "$ICONS/$rel"
done

refresh_caches
echo "Projekt est installé dans $OPT."
echo "Lancez-le depuis le menu des applications, ou avec la commande : projekt"
case ":$PATH:" in *":$BIN:"*) ;; *) echo "Note : $BIN n'est pas dans votre PATH." ;; esac
