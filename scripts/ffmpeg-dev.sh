#!/usr/bin/env bash
# Télécharge et décompresse un build partagé (shared, avec include/ et lib/) de ffmpeg
# de BtbN dans ~/.cache/projekt/ffmpeg-dev/<linux|win>/ (hors du dépôt). Idempotent.
# Usage : scripts/ffmpeg-dev.sh linux|linux-lgpl|win|win-gpl
#   linux      : build GPL partagé, pour les essais sous Linux (Projekt lie l'ffmpeg du système) ;
#   linux-lgpl : build LGPL partagé, celui qui se livre avec Projekt sous Linux (archive de release) ;
#   win     : build LGPL partagé, celui qui se livre avec Projekt (voir docs/video-v3.md) ;
#   win-gpl : build GPL (x264 / x265), pour la sonde d'essai seulement.
# Empreinte : si PROJEKT_FFMPEG_SHA256 est défini, l'archive doit avoir exactement ce SHA-256,
# sinon le script s'arrête, à chaque exécution, y compris quand le build est déjà en cache. Sans cette variable, le SHA-256 obtenu est affiché pour pouvoir
# l'épingler ensuite (le tag « latest » de BtbN change, donc l'empreinte peut être épinglée).
# Affiche en sortie standard les variables à exporter (utilisable avec eval "$(...)"),
# les messages de progression vont sur la sortie d'erreur.
set -euo pipefail

CIBLE="${1:-}"
RACINE="${PROJEKT_FFMPEG_CACHE:-$HOME/.cache/projekt/ffmpeg-dev}"
API="https://api.github.com/repos/BtbN/FFmpeg-Builds/releases/tags/latest"

# DOSSIER : sous-dossier du cache ; PLATEFORME : linux ou win (pour les variables exportées).
case "$CIBLE" in
  linux-lgpl) MOTIF='ffmpeg-n[0-9.]*-latest-linux64-lgpl-shared-[0-9.]*\.tar\.xz'; DOSSIER=linux-lgpl; PLATEFORME=linux ;;
  linux)   MOTIF='ffmpeg-n[0-9.]*-latest-linux64-gpl-shared-[0-9.]*\.tar\.xz'; DOSSIER=linux; PLATEFORME=linux ;;
  win)     MOTIF='ffmpeg-n[0-9.]*-latest-win64-lgpl-shared-[0-9.]*\.zip'; DOSSIER=win-lgpl; PLATEFORME=win ;;
  win-gpl) MOTIF='ffmpeg-n[0-9.]*-latest-win64-gpl-shared-[0-9.]*\.zip'; DOSSIER=win; PLATEFORME=win ;;
  *) echo "usage : $0 linux|linux-lgpl|win|win-gpl" >&2; exit 2 ;;
esac

# Vérifie l'empreinte SHA-256 de l'archive (épinglée ou seulement affichée).
# Laisse l'empreinte calculée dans EMPREINTE.
EMPREINTE=""
verifier_empreinte() {
  local calcule
  calcule="$(sha256sum "$1" | cut -d' ' -f1)"
  EMPREINTE="$calcule"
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

DEST="$RACINE/$DOSSIER"

# Build déjà en cache : si une empreinte est épinglée, elle est contrôlée à CHAQUE exécution.
# .pret contient « <nom de l'archive> <sha256> » ; l'archive est gardée dans le cache et
# revérifiée si elle est présente, sinon l'empreinte notée dans .pret est comparée.
if [ -f "$DEST/.pret" ] && [ -n "${PROJEKT_FFMPEG_SHA256:-}" ]; then
  read -r NOM_PRET EMPREINTE_PRETE < "$DEST/.pret" || true
  ARCHIVE_PRETE="$RACINE/${NOM_PRET:-}"
  if [ -n "${NOM_PRET:-}" ] && [ -f "$ARCHIVE_PRETE" ]; then
    verifier_empreinte "$ARCHIVE_PRETE"
    EMPREINTE_PRETE="$EMPREINTE"
    echo "$NOM_PRET $EMPREINTE_PRETE" > "$DEST/.pret"
  fi
  if [ "${EMPREINTE_PRETE:-}" != "$PROJEKT_FFMPEG_SHA256" ]; then
    echo "ffmpeg-dev : le build en cache ($DEST) ne correspond pas à l'empreinte épinglée (attendu $PROJEKT_FFMPEG_SHA256, noté ${EMPREINTE_PRETE:-aucune}) ; supprimer $DEST pour le retélécharger" >&2
    exit 1
  fi
  echo "ffmpeg-dev : build en cache conforme à l'empreinte épinglée" >&2
fi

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
  echo "$NOM $EMPREINTE" > "$DEST/.pret"
fi

FFMPEG_DIR="$DEST/build"
echo "export FFMPEG_DIR=\"$FFMPEG_DIR\""
if [ "$PLATEFORME" = linux ]; then
  echo "export PKG_CONFIG_PATH=\"$FFMPEG_DIR/lib/pkgconfig\${PKG_CONFIG_PATH:+:\$PKG_CONFIG_PATH}\""
  echo "export LD_LIBRARY_PATH=\"$FFMPEG_DIR/lib\${LD_LIBRARY_PATH:+:\$LD_LIBRARY_PATH}\""
  echo "export PATH=\"$FFMPEG_DIR/bin:\$PATH\""
else
  echo "# DLL à copier à côté du .exe : $FFMPEG_DIR/bin/*.dll ; bibliothèques d'import : $FFMPEG_DIR/lib/*.lib"
fi
