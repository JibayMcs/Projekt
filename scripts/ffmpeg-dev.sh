#!/usr/bin/env bash
# Télécharge et décompresse un build partagé (shared, avec include/ et lib/) de ffmpeg
# de BtbN dans ~/.cache/projekt/ffmpeg-dev/<linux|linux-lgpl|win-lgpl|win>/ (hors du dépôt). Idempotent.
# Usage : scripts/ffmpeg-dev.sh linux|linux-lgpl|win|win-gpl
#   linux      : build GPL partagé, pour les essais sous Linux (Projekt lie l'ffmpeg du système) ;
#   linux-lgpl : build LGPL partagé épinglé, celui qui se livre avec Projekt sous Linux (archive de release) ;
#   win        : build LGPL partagé épinglé, celui qui se livre avec Projekt (voir docs/video-v3.md) ;
#   win-gpl    : build GPL (x264 / x265), pour la sonde d'essai seulement.
# Épinglage : linux-lgpl et win prennent la release datée et le SHA-256 de scripts/ffmpeg-versions.env.
# Une archive dont l'empreinte ne correspond pas est supprimée et le script s'arrête. Les builds
# linux et win-gpl suivent le tag « latest », qui change : leur SHA-256 est seulement affiché,
# ou vérifié si PROJEKT_FFMPEG_SHA256 est défini.
# Affiche en sortie standard les variables à exporter (utilisable avec eval "$(...)"),
# les messages de progression vont sur la sortie d'erreur.
set -euo pipefail

CIBLE="${1:-}"
DEPOT=$(cd "$(dirname "$0")/.." && pwd)
RACINE="${PROJEKT_FFMPEG_CACHE:-$HOME/.cache/projekt/ffmpeg-dev}"
. "$DEPOT/scripts/ffmpeg-versions.env"

# DOSSIER : sous-dossier du cache ; PLATEFORME : linux ou win (pour les variables exportées).
EPINGLE=0
case "$CIBLE" in
  linux-lgpl) EPINGLE=1; DOSSIER=linux-lgpl; PLATEFORME=linux; NOM_EPINGLE=$FFMPEG_LINUX_LGPL_NOM; SHA_EPINGLE=$FFMPEG_LINUX_LGPL_SHA256 ;;
  win)        EPINGLE=1; DOSSIER=win-lgpl;   PLATEFORME=win;   NOM_EPINGLE=$FFMPEG_WIN_LGPL_NOM;   SHA_EPINGLE=$FFMPEG_WIN_LGPL_SHA256 ;;
  linux)   MOTIF='ffmpeg-n[0-9.]*-latest-linux64-gpl-shared-[0-9.]*\.tar\.xz'; DOSSIER=linux; PLATEFORME=linux ;;
  win-gpl) MOTIF='ffmpeg-n[0-9.]*-latest-win64-gpl-shared-[0-9.]*\.zip'; DOSSIER=win; PLATEFORME=win ;;
  *) echo "usage : $0 linux|linux-lgpl|win|win-gpl" >&2; exit 2 ;;
esac
API="https://api.github.com/repos/BtbN/FFmpeg-Builds/releases/tags/latest"

# Vérifie l'empreinte SHA-256 de l'archive. Laisse l'empreinte calculée dans EMPREINTE.
EMPREINTE=""
verifier_empreinte() {
  local calcule
  calcule="$(sha256sum "$1" | cut -d' ' -f1)"
  EMPREINTE="$calcule"
  if [ "$EPINGLE" = 1 ]; then
    if [ "$calcule" != "$SHA_EPINGLE" ]; then
      echo "ffmpeg-dev : SHA-256 inattendu pour $(basename "$1") (attendu $SHA_EPINGLE, obtenu $calcule) ; archive supprimée" >&2
      rm -f "$1"
      exit 1
    fi
    echo "ffmpeg-dev : SHA-256 vérifié ($calcule)" >&2
  elif [ -n "${PROJEKT_FFMPEG_SHA256:-}" ]; then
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

# Build déjà prêt dans le cache (.pret contient « <nom de l'archive> <sha256> »).
# Pour un build épinglé, le .pret doit correspondre exactement à la version épinglée.
PRET_VALIDE=0
if [ -f "$DEST/.pret" ]; then
  read -r NOM_PRET SHA_PRET < "$DEST/.pret" || true
  if [ "$EPINGLE" = 1 ]; then
    if [ "${NOM_PRET:-}" = "$NOM_EPINGLE" ] && [ "${SHA_PRET:-}" = "$SHA_EPINGLE" ]; then
      PRET_VALIDE=1
    else
      echo "ffmpeg-dev : le build en cache ($DEST) n'est pas la version épinglée ; supprimer $DEST pour le retélécharger" >&2
      exit 1
    fi
  elif [ -n "${PROJEKT_FFMPEG_SHA256:-}" ] && [ "${SHA_PRET:-}" != "$PROJEKT_FFMPEG_SHA256" ]; then
    echo "ffmpeg-dev : le build en cache ($DEST) ne correspond pas à PROJEKT_FFMPEG_SHA256 (attendu $PROJEKT_FFMPEG_SHA256, noté ${SHA_PRET:-aucune}) ; supprimer $DEST pour le retélécharger" >&2
    exit 1
  else
    PRET_VALIDE=1
  fi
fi

if [ "$PRET_VALIDE" = 0 ]; then
  mkdir -p "$DEST"
  if [ "$EPINGLE" = 1 ]; then
    NOM="$NOM_EPINGLE"
    URL="https://github.com/BtbN/FFmpeg-Builds/releases/download/$FFMPEG_BTBN_TAG/$NOM"
  else
    echo "ffmpeg-dev : recherche de l'archive ($CIBLE)..." >&2
    NOM="$(curl -fsSL "$API" | grep -o "\"name\": *\"$MOTIF\"" | head -n1 | sed 's/.*"\(ffmpeg[^"]*\)"/\1/')"
    [ -n "$NOM" ] || { echo "ffmpeg-dev : archive introuvable chez BtbN" >&2; exit 1; }
    URL="https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/$NOM"
  fi
  ARCHIVE="$RACINE/$NOM"
  if [ ! -f "$ARCHIVE" ]; then
    echo "ffmpeg-dev : téléchargement de $NOM" >&2
    curl -fL -sS -o "$ARCHIVE.part" "$URL" >&2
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
else
  echo "ffmpeg-dev : build en cache conforme à la version épinglée" >&2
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
