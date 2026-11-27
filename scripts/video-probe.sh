#!/usr/bin/env bash
# Essai de décodage vidéo matériel de Projekt (voir docs/video-v3.md).
#  1. prépare les builds ffmpeg partagés (scripts/ffmpeg-dev.sh linux et win) ;
#  2. génère des vidéos d'essai dans ~/.cache/projekt/video-test/ ;
#  3. compile et lance la sonde sous Linux (cuda, vaapi, aucun) ;
#  4. compile pour x86_64-pc-windows-gnu et lance la sonde sous Wine (d3d11va, cuda, aucun).
# Les échecs d'exécution d'un accélérateur sont des résultats (affichés et enregistrés),
# pas des erreurs du script. Seuls un échec de compilation ou du décodage logiciel sous
# Linux font échouer le script. Variables : SONDE_IMAGES (0 = tout le fichier, défaut 0),
# SANS_WINE=1 pour sauter la partie Windows.
set -uo pipefail

RACINE="$(cd "$(dirname "$0")/.." && pwd)"
cd "$RACINE"
VIDEOS="$HOME/.cache/projekt/video-test"
RESULTATS="$VIDEOS/resultats"
IMAGES="${SONDE_IMAGES:-0}"
mkdir -p "$VIDEOS" "$RESULTATS"
: > "$RESULTATS/linux.txt"
: > "$RESULTATS/wine.txt"

echo "== Préparation de ffmpeg (linux)"
eval "$(bash scripts/ffmpeg-dev.sh linux)" || exit 1
FFMPEG_LINUX="$FFMPEG_DIR"
if [ -z "${SANS_WINE:-}" ]; then
  echo "== Préparation de ffmpeg (win)"
  FFMPEG_WIN="$(bash scripts/ffmpeg-dev.sh win-gpl | sed -n 's/^export FFMPEG_DIR="\(.*\)"$/\1/p')"
  [ -n "$FFMPEG_WIN" ] || exit 1
fi

echo "== Vidéos d'essai"
gen() { # nom taille codec
  local sortie="$VIDEOS/$1.mp4"
  [ -s "$sortie" ] && return 0
  "$FFMPEG_LINUX/bin/ffmpeg" -hide_banner -loglevel error -y -f lavfi \
    -i "testsrc2=size=$2:rate=60" -t 10 -c:v "$3" -pix_fmt yuv420p "$sortie" || return 1
}
gen h264-1080p60 1920x1080 libx264 || exit 1
gen hevc-1080p60 1920x1080 libx265 || exit 1
gen h264-4k60 3840x2160 libx264 || exit 1
FICHIERS=("$VIDEOS/h264-1080p60.mp4" "$VIDEOS/hevc-1080p60.mp4" "$VIDEOS/h264-4k60.mp4")

echo "== Compilation de la sonde (linux)"
cargo build --release -p projekt-video --features ffmpeg --bin projekt-video-probe --quiet || exit 1
SONDE_LINUX="$(cargo metadata --format-version 1 --no-deps | sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')/release/projekt-video-probe"

CODE=0
echo "== Sonde sous Linux"
for hw in cuda vaapi aucun; do
  for f in "${FICHIERS[@]}"; do
    echo "--- linux $hw $(basename "$f")" | tee -a "$RESULTATS/linux.txt"
    sortie="$("$SONDE_LINUX" "$f" --hw "$hw" --images "$IMAGES" 2>&1)"; rc=$?
    echo "$sortie" | tee -a "$RESULTATS/linux.txt"
    if [ "$hw" = aucun ] && [ $rc -ne 0 ]; then CODE=1; fi
  done
done

if [ -z "${SANS_WINE:-}" ]; then
  echo "== Compilation de la sonde (x86_64-pc-windows-gnu)"
  # bindgen (ffmpeg-sys-next) doit lire les en-têtes Windows de mingw-w64 pour D3D11/D3D12.
  # Deux problèmes, contournés par des en-têtes vides hors du dépôt (types inutiles ici) :
  #  - mingw-w64 n'a pas d3d12video.h, que libavutil/hwcontext_d3d12va.h inclut ;
  #  - les intrinsèques AMX de clang (tirées par immintrin.h) génèrent une structure
  #    invalide en Rust (packed + align).
  STUBS="$(dirname "$FFMPEG_WIN")/stubs"
  mkdir -p "$STUBS"
  for h in d3d12video amxintrin amxcomplexintrin amxfp16intrin amxtf32intrin amxfp8intrin \
           amxbf16intrin amxavx512intrin amxmovrsintrin amxtransposeintrin amxint8intrin amxtileintrin; do
    [ -f "$STUBS/$h.h" ] || echo "/* vide : voir scripts/video-probe.sh */" > "$STUBS/$h.h"
  done
  if ! BINDGEN_EXTRA_CLANG_ARGS_x86_64_pc_windows_gnu="-I$STUBS" \
      FFMPEG_DIR="$FFMPEG_WIN" PKG_CONFIG_ALLOW_CROSS=1 PKG_CONFIG_PATH="$FFMPEG_WIN/lib/pkgconfig" \
      PKG_CONFIG_SYSROOT_DIR="" \
      cargo build --release --target x86_64-pc-windows-gnu -p projekt-video --features ffmpeg \
      --bin projekt-video-probe --quiet; then
    echo "ECHEC de la compilation croisée Windows" | tee -a "$RESULTATS/wine.txt"
    exit 1
  fi
  CIBLE_DIR="$(dirname "$(dirname "$SONDE_LINUX")")"
  SORTIE_WIN="$CIBLE_DIR/win-probe"
  rm -rf "$SORTIE_WIN"; mkdir -p "$SORTIE_WIN"
  cp "$CIBLE_DIR/x86_64-pc-windows-gnu/release/projekt-video-probe.exe" "$SORTIE_WIN/"
  cp "$FFMPEG_WIN"/bin/*.dll "$SORTIE_WIN/"

  echo "== Sonde sous Wine"
  export WINEPREFIX="$HOME/.wine-projekt" WINEDEBUG=-all WINEDLLOVERRIDES="mscoree,mshtml="
  for hw in d3d11va cuda aucun; do
    for f in "${FICHIERS[@]}"; do
      echo "--- wine $hw $(basename "$f")" | tee -a "$RESULTATS/wine.txt"
      # Chemin Windows (Z: est la racine Linux sous Wine).
      sortie="$(cd "$SORTIE_WIN" && timeout 300 wine projekt-video-probe.exe "Z:${f//\//\\}" --hw "$hw" --images "$IMAGES" 2>&1)"; rc=$?
      echo "$sortie" | tee -a "$RESULTATS/wine.txt"
      echo "(code de sortie $rc)" | tee -a "$RESULTATS/wine.txt"
    done
  done
fi

echo "== Résumé (lignes RESULTAT : accélérateur, codec, étape, fichier, images, i/s)"
grep -h '^RESULTAT' "$RESULTATS/linux.txt" "$RESULTATS/wine.txt" | sed "s#$VIDEOS/##"
echo "Résultats complets : $RESULTATS/"
exit $CODE
