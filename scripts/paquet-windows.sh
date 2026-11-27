#!/bin/sh
# Assemble l'archive d'essai Windows « Deus Ex Solaris » :
#   dist/Projekt-Windows-DeusExSolaris-<date>.zip
# contenant Projekt (dist/windows/Projekt, produit par scripts/build-windows.sh), le clip
# (examples/v3/deus-ex-solaris.*, soleil.projekt, la video, le mp3), la doc Claude Desktop et la
# skill (paquet/windows/).
#
# Usage : sh scripts/paquet-windows.sh <video soleil.mp4> <morceau.mp3>
# La video et le mp3 ne sont pas versionnes : on donne leurs chemins.
set -eu

cd "$(dirname "$0")/.."
RACINE=$(pwd)
VIDEO=${1:?chemin de la video du Soleil (mp4)}
MP3=${2:?chemin du mp3 de Deus Ex Solaris}
[ -f "$VIDEO" ] || { echo "video introuvable : $VIDEO" >&2; exit 1; }
[ -f "$MP3" ] || { echo "mp3 introuvable : $MP3" >&2; exit 1; }
[ -f "$RACINE/dist/windows/Projekt/projekt.exe" ] || { echo "lancer d'abord scripts/build-windows.sh" >&2; exit 1; }

NOM="Projekt-Windows-DeusExSolaris"
TRAVAIL="$RACINE/dist/paquet"
P="$TRAVAIL/$NOM"
rm -rf "$TRAVAIL"
mkdir -p "$P"

# Application (sans lien symbolique : la video des exemples n'est pas livree en double).
cp -rL "$RACINE/dist/windows/Projekt" "$P/Projekt"
find "$P/Projekt/examples" -name '*.mp4' -delete

# Le clip.
C="$P/Deus Ex Solaris"
mkdir -p "$C/media" "$C/audio"
cp "$RACINE/examples/v3/deus-ex-solaris.projekt" "$RACINE/examples/v3/deus-ex-solaris.wgsl" \
   "$RACINE/examples/v3/soleil.projekt" "$C/"
cp "$RACINE/paquet/windows/Deus Ex Solaris/CLAUDE.md" "$C/"
cp -L "$VIDEO" "$C/media/soleil.mp4"
cp -L "$MP3" "$C/audio/Deus Ex Solaris.mp3"

# Claude Desktop : README, configuration, script, skill (dossier et archive a importer).
cp -r "$RACINE/paquet/windows/Claude" "$P/Claude"
( cd "$P/Claude/skills" && zip -qr ../projekt-vj.zip projekt-vj )

cp "$RACINE/paquet/windows/LISEZMOI.md" "$P/"
# Lanceur : fins de ligne Windows.
printf '@echo off\r\nrem Ouvre Projekt sur le clip Deus Ex Solaris.\r\ncd /d "%%~dp0Projekt"\r\nstart "" projekt.exe "%%~dp0Deus Ex Solaris\\deus-ex-solaris.projekt"\r\n' \
  > "$P/Lancer Deus Ex Solaris.bat"
sed -i 's/$/\r/' "$P/Claude/installer-mcp-claude-desktop.ps1"

ARCHIVE="$RACINE/dist/$NOM-$(date +%Y-%m-%d).zip"
rm -f "$ARCHIVE"
( cd "$TRAVAIL" && zip -qr -9 "$ARCHIVE" "$NOM" )
echo "Archive : $ARCHIVE ($(du -h "$ARCHIVE" | cut -f1))"
