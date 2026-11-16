#!/usr/bin/env bash
# Construit l'installeur (ou l'archive) Windows x64 de Projekt depuis Linux.
set -euo pipefail
cd "$(dirname "$0")/.."

# 1. Binaires Windows de sharp (absents d'une installation Linux).
SHARP_VERSION=$(node -p "require('./node_modules/sharp/package.json').version")
DEST=node_modules/@img/sharp-win32-x64
if [ ! -f "$DEST/lib/sharp-win32-x64.node" ]; then
  echo "Installation ciblée de @img/sharp-win32-x64@$SHARP_VERSION"
  TMP=$(mktemp -d)
  (cd "$TMP" && npm pack "@img/sharp-win32-x64@$SHARP_VERSION" --silent)
  mkdir -p "$DEST"
  tar -xzf "$TMP"/img-sharp-win32-x64-*.tgz -C "$DEST" --strip-components=1
  rm -rf "$TMP"
fi

# 2. Construction du code puis empaquetage.
npm run build -w @projekt/app
cd packages/app
# Pas de signature ni de mise à jour automatique : paquet de développement.
export CSC_IDENTITY_AUTO_DISCOVERY=false
if ! npx electron-builder --win nsis zip --x64; then
  echo "NSIS indisponible, repli sur l'archive zip portable." >&2
  npx electron-builder --win zip --x64
fi
echo "Paquets dans $(cd ../.. && pwd)/release"
