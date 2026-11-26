#!/usr/bin/env bash
# Construit Projekt pour Linux x64 (dossier release/linux-unpacked).
set -euo pipefail
cd "$(dirname "$0")/.."

ELECTRON_VERSION=$(node -p "require('./node_modules/electron/package.json').version")
# ffmpeg embarqué (export du clip MP4), mis en cache dans packages/app/vendor.
bash scripts/fetch-ffmpeg.sh linux
npm run build -w @projekt/app
cd packages/app
npx electron-builder --linux dir --x64 --config electron-builder.linux.yml -c.electronVersion="$ELECTRON_VERSION"
# Garde-fou : sans ffmpeg, l'export du clip dépendrait du ffmpeg du système.
if [ ! -x ../../release/linux-unpacked/resources/ffmpeg/ffmpeg ]; then
  echo "Erreur : ffmpeg absent du paquet Linux (resources/ffmpeg/ffmpeg)." >&2
  exit 1
fi
echo "Paquet dans $(cd ../.. && pwd)/release/linux-unpacked"
