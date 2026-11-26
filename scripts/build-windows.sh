#!/usr/bin/env bash
# Construit l'installeur (ou l'archive) Windows x64 de Projekt depuis Linux.
set -euo pipefail
cd "$(dirname "$0")/.."

# 1. Binaires Windows de sharp (absents d'une installation Linux).
SHARP_VERSION=$(node -p "require('./node_modules/sharp/package.json').version")
# electron-builder refuse une plage de version ("^43.7.7") : on passe la version installée.
ELECTRON_VERSION=$(node -p "require('./node_modules/electron/package.json').version")
DEST=node_modules/@img/sharp-win32-x64
if [ ! -f "$DEST/lib/sharp-win32-x64.node" ]; then
  echo "Installation ciblée de @img/sharp-win32-x64@$SHARP_VERSION"
  TMP=$(mktemp -d)
  (cd "$TMP" && npm pack "@img/sharp-win32-x64@$SHARP_VERSION" --silent)
  mkdir -p "$DEST"
  tar -xzf "$TMP"/img-sharp-win32-x64-*.tgz -C "$DEST" --strip-components=1
  rm -rf "$TMP"
fi

# 2. ffmpeg Windows embarqué (export du clip MP4 : Windows n'a pas de ffmpeg système).
bash scripts/fetch-ffmpeg.sh win

# 3. Construction du code puis empaquetage.
npm run build -w @projekt/app
cd packages/app
# Pas de signature ni de mise à jour automatique : paquet de développement.
export CSC_IDENTITY_AUTO_DISCOVERY=false
if ! npx electron-builder --win nsis zip --x64 -c.electronVersion="$ELECTRON_VERSION"; then
  echo "NSIS indisponible, repli sur l'archive zip portable." >&2
  npx electron-builder --win zip --x64 -c.electronVersion="$ELECTRON_VERSION"
fi
# Garde-fou : sharp doit être livré avec sa DLL libvips, sinon le paquet est inutilisable.
if ! find ../../release -iname 'libvips*.dll' | grep -q .; then
  echo "Erreur : libvips*.dll absent du paquet Windows." >&2
  exit 1
fi
if ! find ../../release -path '*resources/ffmpeg/ffmpeg.exe' | grep -q .; then
  echo "Erreur : ffmpeg.exe absent du paquet Windows (resources/ffmpeg)." >&2
  exit 1
fi
echo "Paquets dans $(cd ../.. && pwd)/release"
