#!/usr/bin/env bash
# Télécharge et décompresse un build partagé (shared, avec include/ et lib/) de ffmpeg
# de BtbN dans ~/.cache/projekt/ffmpeg-dev/<linux|win>/ (hors du dépôt). Idempotent.
# Usage : scripts/ffmpeg-dev.sh linux|win
# Empreinte : si PROJEKT_FFMPEG_SHA256 est défini, l'archive doit avoir exactement ce SHA-256,
# sinon le script s'arrête. Sans cette variable, le SHA-256 obtenu est affiché pour pouvoir
# l'épingler ensuite (le tag « latest » de BtbN change, donc l'empreinte peut être épinglée).
# Affiche en sortie standard les variables à exporter (utilisable avec eval "$(...)"),
# les messages de progression vont sur la sortie d'erreur.
set -euo pipefail

CIBLE="${1:-}"
RACINE="${PROJEKT_FFMPEG_CACHE:-$HOME/.cache/projekt/ffmpeg-dev}"
API="https://api.github.com/repos/BtbN/FFmpeg-Builds/releases/tags/latest"

case "$CIBLE" in
  linux) MOTIF='ffmpeg-n[0-9.]*-latest-linux64-gpl-shared-[0-9.]*\.tar\.xz' ;;
  win)   MOTIF='ffmpeg-n[0-9.]*-latest-win64-gpl-shared-[0-9.]*\.zip' ;;
  *) echo "usage : $0 linux|win" >&2; exit 2 ;;
esac

# Vérifie l'empreinte SHA-256 de l'archive (épinglée ou seulement affichée).
verifier_empreinte() {
  local calcule
  calcule="$(sha256sum "$1" | cut -d' ' -f1)"
  if [ -n "${PROJEKT_FFMPEG_SHA256:-}" ]; then
    if [ "$calcule" != "$PROJEKT_FFMPEG_SHA256" ]; then
      echo "ffmpeg-dev : SHA-256 inattendu pour $(basename "$1") (attendu $PROJEKT_FFMPEG_SHA256, obtenu $calcule)" >&2
      exit 1
    fi
    echo "ffmpeg-dev : SHA-256 vérifié ($calcule)" >&2
  else
    echo "ffmpeg-dev : SHA-256 de $(basename "$1") : $calcule (pour l'épingler : PROJEKT_FFMPEG_SHA256=$calcule)" >&2
  fi
}

DEST="$RACINE/$CIBLE"
if [ ! -f "$DEST/.pret" ]; then
  mkdir -p "$DEST"
  echo "ffmpeg-dev : recherche de l'archive ($CIBLE)..." >&2
  NOM="$(curl -fsSL "$API" | grep -o "\"name\": *\"$MOTIF\"" | head -n1 | sed 's/.*"\(ffmpeg[^"]*\)"/\1/')"
  [ -n "$NOM" ] || { echo "ffmpeg-dev : archive introuvable chez BtbN" >&2; exit 1; }
  ARCHIVE="$RACINE/$NOM"
  if [ ! -f "$ARCHIVE" ]; then
    echo "ffmpeg-dev : téléchargement de $NOM" >&2
    curl -fL -sS -o "$ARCHIVE.part" "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/$NOM" >&2
    mv "$ARCHIVE.part" "$ARCHIVE"
  fi
  verifier_empreinte "$ARCHIVE"
  echo "ffmpeg-dev : décompression" >&2
  rm -rf "$DEST/build"
  mkdir -p "$DEST/build"
  case "$NOM" in
    *.tar.xz) tar -xJf "$ARCHIVE" -C "$DEST/build" --strip-components=1 ;;
    *.zip)
      TMP="$(mktemp -d)"; unzip -q "$ARCHIVE" -d "$TMP"
      mv "$TMP"/*/* "$DEST/build/"; rm -rf "$TMP" ;;
  esac
  echo "$NOM" > "$DEST/.pret"
fi

FFMPEG_DIR="$DEST/build"
echo "export FFMPEG_DIR=\"$FFMPEG_DIR\""
if [ "$CIBLE" = linux ]; then
  echo "export PKG_CONFIG_PATH=\"$FFMPEG_DIR/lib/pkgconfig\${PKG_CONFIG_PATH:+:\$PKG_CONFIG_PATH}\""
  echo "export LD_LIBRARY_PATH=\"$FFMPEG_DIR/lib\${LD_LIBRARY_PATH:+:\$LD_LIBRARY_PATH}\""
  echo "export PATH=\"$FFMPEG_DIR/bin:\$PATH\""
else
  echo "# DLL à copier à côté du .exe : $FFMPEG_DIR/bin/*.dll ; bibliothèques d'import : $FFMPEG_DIR/lib/*.lib"
fi
