#!/usr/bin/env bash
# Contrôle de bout en bout de l'export du clip MP4 (Linux).
#
# 1. construit l'app (E2E_SKIP_BUILD=1 pour sauter cette étape) ;
# 2. lance Projekt (Electron, sans bac à sable, fenêtres cachées) dans un dossier de données temporaire ;
# 3. produit une capture avec le Master simulé (scripts/link-send.ts master, 10 s d'audio) ;
# 4. pilote l'export par /projekt/control comme le plugin Master : un premier export annulé en
#    cours de route (aucun fichier ne doit rester), puis l'export complet en 1920x1080 30 i/s,
#    suivi dans /projekt/status ; Projekt quitte à la fin (PROJEKT_EXPORT_QUIT=1) ;
# 5. vérifie le MP4 avec ffprobe : flux h264 et aac, durée à 0,1 s près de l'audio, images = durée x fps.
#
# Variables : E2E_SECONDS (10), E2E_SIZE (1920x1080), E2E_FPS (30), E2E_KEEP=1 (garde le dossier
# temporaire), PROJEKT_EXPORT_ENCODER (libx264 ou h264_nvenc pour forcer l'encodeur),
# PROJEKT_FFMPEG (binaire ffmpeg à utiliser), E2E_APP (exécutable empaqueté à lancer à la place des
# sources, par exemple release/linux-unpacked/projekt : vérifie aussi le ffmpeg embarqué du paquet). Sans écran (DISPLAY et WAYLAND_DISPLAY vides), xvfb-run est utilisé.
set -euo pipefail
cd "$(dirname "$0")/.."

SECONDS_AUDIO=${E2E_SECONDS:-10}
SIZE=${E2E_SIZE:-1920x1080}
FPS=${E2E_FPS:-30}
WIDTH=${SIZE%x*}
HEIGHT=${SIZE#*x}

command -v ffprobe >/dev/null || { echo "Erreur : ffprobe introuvable (paquet ffmpeg)." >&2; exit 1; }

if [ "${E2E_SKIP_BUILD:-0}" != 1 ] && [ -z "${E2E_APP:-}" ]; then
  npm run build -w @projekt/app >/dev/null
fi

TMP=$(mktemp -d -t projekt-e2e-export-XXXXXX)
APP_PID=
cleanup() {
  if [ -n "$APP_PID" ] && kill -0 "$APP_PID" 2>/dev/null; then kill "$APP_PID" 2>/dev/null || true; fi
  if [ "${E2E_KEEP:-0}" = 1 ]; then echo "Dossier gardé : $TMP"; else rm -rf "$TMP"; fi
}
trap cleanup EXIT

# Ports libres pour ne pas gêner un Projekt déjà lancé.
free_port() { node -e "const s=require('net').createServer().listen(0,'127.0.0.1',()=>{console.log(s.address().port);s.close()})"; }
export PROJEKT_LINK_PORT=$(free_port)
export PROJEKT_PORT=$(free_port)
export PROJEKT_USER_DATA="$TMP/data"
export PROJEKT_EXPORT_DIR="$TMP/videos"
export PROJEKT_WINDOWED=1 PROJEKT_HIDE_WINDOWS=1 PROJEKT_EXPORT_QUIT=1
# Scène 1 de la table : la démo du dépôt. Le Master simulé envoie « scene 1 » avant la capture,
# le clip doit donc montrer cette scène (et non une image noire).
SCENE=${E2E_SCENE:-$PWD/examples/demo/scene.projekt.json}
mkdir -p "$PROJEKT_USER_DATA"
node -e "require('fs').writeFileSync(process.argv[1], JSON.stringify({ 1: process.argv[2] }))" "$PROJEKT_USER_DATA/scenes-table.json" "$SCENE"

RUN=()
if [ -z "${DISPLAY:-}" ] && [ -z "${WAYLAND_DISPLAY:-}" ]; then
  command -v xvfb-run >/dev/null || { echo "Erreur : aucun écran et xvfb-run absent." >&2; exit 1; }
  RUN=(xvfb-run -a)
fi
echo "Projekt : données $PROJEKT_USER_DATA, Link $PROJEKT_LINK_PORT, pont $PROJEKT_PORT"
if [ -n "${E2E_APP:-}" ]; then APP=("$E2E_APP"); else APP=(node_modules/.bin/electron packages/app); fi
"${RUN[@]}" "${APP[@]}" --no-sandbox >"$TMP/app.log" 2>&1 &
APP_PID=$!

node scripts/e2e-export-control.ts wait
echo "Capture : $SECONDS_AUDIO s d'audio (Master simulé)"
node scripts/link-send.ts master "$SECONDS_AUDIO"
node scripts/e2e-export-control.ts export "$WIDTH" "$HEIGHT" "$FPS" --cancel | tee "$TMP/control.log"
CLIP=$(sed -n 's/^FICHIER //p' "$TMP/control.log" | tail -n 1)

# PROJEKT_EXPORT_QUIT=1 : Projekt quitte seul après l'export.
for _ in $(seq 1 50); do kill -0 "$APP_PID" 2>/dev/null || break; sleep 0.2; done
if kill -0 "$APP_PID" 2>/dev/null; then echo "Erreur : Projekt n'a pas quitté après l'export." >&2; tail -n 30 "$TMP/app.log" >&2; exit 1; fi
APP_PID=

[ -n "$CLIP" ] && [ -f "$CLIP" ] || { echo "Erreur : clip introuvable." >&2; tail -n 30 "$TMP/app.log" >&2; exit 1; }
WAV=$(ls "$PROJEKT_USER_DATA"/captures/*/audio.wav | tail -n 1)
echo "Clip : $CLIP"

probe() { ffprobe -v error -select_streams "$1" -show_entries "$2" -of default=nw=1:nk=1 "$3" | head -n 1; }
VCODEC=$(probe v:0 stream=codec_name "$CLIP")
ACODEC=$(probe a:0 stream=codec_name "$CLIP")
PIXFMT=$(probe v:0 stream=pix_fmt "$CLIP")
VFRAMES=$(ffprobe -v error -select_streams v:0 -count_frames -show_entries stream=nb_read_frames -of default=nw=1:nk=1 "$CLIP")
VDUR=$(probe v:0 stream=duration "$CLIP")
ADUR=$(probe a:0 stream=duration "$CLIP")
FDUR=$(ffprobe -v error -show_entries format=duration -of default=nw=1:nk=1 "$CLIP")
WDUR=$(probe a:0 stream=duration "$WAV")
# Luminance moyenne (0 à 255) de l'image du milieu : la scène doit être rendue.
FFMPEG_BIN=${PROJEKT_FFMPEG:-$(command -v ffmpeg || echo packages/app/vendor/ffmpeg/linux-x64/ffmpeg)}
YAVG=$("$FFMPEG_BIN" -hide_banner -nostdin -ss "$(node -e "console.log(Number(process.argv[1]) / 2)" "$WDUR")" -i "$CLIP" -frames:v 1 \
  -vf signalstats,metadata=print:key=lavfi.signalstats.YAVG -f null - 2>&1 | sed -n 's/.*YAVG=//p' | tail -n 1)
FASTSTART=$(node -e "
const b=require('fs').readFileSync(process.argv[1]);
console.log(b.indexOf('moov') < b.indexOf('mdat') ? 'oui' : 'non');" "$CLIP")

echo "Vidéo : $VCODEC $PIXFMT, $VFRAMES images, $VDUR s ; audio : $ACODEC $ADUR s ; fichier : $FDUR s ; audio.wav : $WDUR s ; faststart : $FASTSTART ; luminance moyenne : $YAVG"
node -e "
const [vc, ac, pf, frames, vdur, fdur, wdur, fps, fast, yavg] = process.argv.slice(1);
const errors = [];
if (vc !== 'h264') errors.push('flux vidéo ' + vc + ' au lieu de h264');
if (ac !== 'aac') errors.push('flux audio ' + ac + ' au lieu de aac');
if (pf !== 'yuv420p') errors.push('format ' + pf + ' au lieu de yuv420p');
const expected = Math.round(Number(wdur) * Number(fps));
if (Number(frames) !== expected) errors.push(frames + ' images au lieu de ' + expected + ' (durée x fps)');
if (Math.abs(Number(vdur) - Number(wdur)) > 0.1) errors.push('durée vidéo ' + vdur + ' s, audio ' + wdur + ' s');
if (Math.abs(Number(fdur) - Number(wdur)) > 0.1) errors.push('durée du fichier ' + fdur + ' s, audio ' + wdur + ' s');
if (!(Number(yavg) > 20)) errors.push('image du milieu noire (luminance ' + yavg + ') : la scène n\\'est pas rendue');
if (fast !== 'oui') errors.push('pas de +faststart (moov après mdat)');
if (errors.length) { console.error('ÉCHEC : ' + errors.join(' ; ')); process.exit(1); }
console.log('OK : MP4 h264 + aac, ' + frames + ' images, durée juste.');
" "$VCODEC" "$ACODEC" "$PIXFMT" "$VFRAMES" "$VDUR" "$FDUR" "$WDUR" "$FPS" "$FASTSTART" "$YAVG"
grep -h '^Export :\|^\[export\]' "$TMP/app.log" || true
