#!/usr/bin/env bash
# Télécharge le ffmpeg embarqué dans les paquets de Projekt (export du clip MP4).
# Usage : bash scripts/fetch-ffmpeg.sh linux|win
# Résultat : packages/app/vendor/ffmpeg/<linux-x64|win32-x64>/ffmpeg[.exe] (mis en cache).
# Builds statiques GPL de BtbN (https://github.com/BtbN/FFmpeg-Builds) : libx264 et NVENC inclus.
# FFMPEG_BUILD change la branche (défaut n8.1), FFMPEG_URL remplace l'adresse complète.
set -euo pipefail
cd "$(dirname "$0")/.."

TARGET=${1:-linux}
BUILD=${FFMPEG_BUILD:-n8.1}
BASE=https://github.com/BtbN/FFmpeg-Builds/releases/download/latest
case "$TARGET" in
  linux) DIR=linux-x64; EXE=ffmpeg; FILE="ffmpeg-$BUILD-latest-linux64-gpl-${BUILD#n}.tar.xz" ;;
  win) DIR=win32-x64; EXE=ffmpeg.exe; FILE="ffmpeg-$BUILD-latest-win64-gpl-${BUILD#n}.zip" ;;
  *) echo "Cible inconnue : $TARGET (linux ou win)" >&2; exit 2 ;;
esac
DEST=packages/app/vendor/ffmpeg/$DIR
if [ -s "$DEST/$EXE" ]; then
  echo "ffmpeg embarqué déjà présent : $DEST/$EXE"
  exit 0
fi

URL=${FFMPEG_URL:-$BASE/$FILE}
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
echo "Téléchargement de $URL"
curl -fL --retry 3 -o "$TMP/archive" "$URL"
mkdir -p "$TMP/x"
case "$FILE" in
  *.zip) (cd "$TMP/x" && unzip -q ../archive) ;;
  *) tar -xJf "$TMP/archive" -C "$TMP/x" ;;
esac
BIN=$(find "$TMP/x" -type f -name "$EXE" -path '*/bin/*' | head -n 1)
if [ -z "$BIN" ]; then
  echo "Erreur : $EXE introuvable dans l'archive." >&2
  exit 1
fi
mkdir -p "$DEST"
cp "$BIN" "$DEST/$EXE"
chmod +x "$DEST/$EXE"
# Licence GPL : livrée à côté du binaire.
LIC=$(find "$TMP/x" -maxdepth 2 -type f -iname 'LICENSE*' | head -n 1)
[ -n "$LIC" ] && cp "$LIC" "$DEST/LICENSE.txt"
echo "ffmpeg embarqué : $DEST/$EXE"
