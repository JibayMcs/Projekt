#!/usr/bin/env bash
# Construit Projekt pour Linux x64 (dossier release/linux-unpacked).
set -euo pipefail
cd "$(dirname "$0")/.."

ELECTRON_VERSION=$(node -p "require('./node_modules/electron/package.json').version")
npm run build -w @projekt/app
cd packages/app
npx electron-builder --linux dir --x64 --config electron-builder.linux.yml -c.electronVersion="$ELECTRON_VERSION"
echo "Paquet dans $(cd ../.. && pwd)/release/linux-unpacked"
