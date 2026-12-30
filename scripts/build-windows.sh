#!/bin/sh
# Compile Projekt v3 (binaire projekt) pour Windows x64, cible x86_64-pc-windows-gnu (mingw),
# puis assemble le dossier livrable dist/windows/Projekt/ :
#   projekt.exe, les DLL ffmpeg LGPL (decodage video), examples/v3/, README.txt
# Le runtime mingw (libgcc, libstdc++, winpthread) est lie statiquement : seules des DLL
# systeme Windows sont importees. Meme methode que plugins/projekt-link/build-windows.sh.
set -eu

cd "$(dirname "$0")/.."
RACINE=$(pwd)
TARGET=x86_64-pc-windows-gnu
DIST="$RACINE/dist/windows/Projekt"

export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="-C target-feature=+crt-static -C link-arg=-static-libgcc -C link-arg=-static"

# Video : build partage LGPL de ffmpeg (scripts/ffmpeg-dev.sh win, voir docs/video-v3.md).
# Le build est liee dynamiquement (DLL a livrer a cote de projekt.exe, LGPL oblige).
FFMPEG_WIN=$(bash "$RACINE/scripts/ffmpeg-dev.sh" win | sed -n 's/^export FFMPEG_DIR="\(.*\)"$/\1/p')
[ -n "$FFMPEG_WIN" ] && [ -d "$FFMPEG_WIN/bin" ] || { echo "ffmpeg Windows introuvable (scripts/ffmpeg-dev.sh win)" >&2; exit 1; }
# bindgen (ffmpeg-sys-next) lit les en-tetes Windows de mingw-w64 pour D3D11/D3D12. Deux
# problemes, contournes par des en-tetes vides hors du depot (types inutiles ici) :
#  - mingw-w64 n'a pas d3d12video.h, que libavutil/hwcontext_d3d12va.h inclut ;
#  - les intrinseques AMX de clang (tirees par immintrin.h) generent une structure
#    invalide en Rust (packed + align).
STUBS="$(dirname "$FFMPEG_WIN")/stubs"
mkdir -p "$STUBS"
for h in d3d12video amxintrin amxcomplexintrin amxfp16intrin amxtf32intrin amxfp8intrin \
         amxbf16intrin amxavx512intrin amxmovrsintrin amxtransposeintrin amxint8intrin amxtileintrin; do
  [ -f "$STUBS/$h.h" ] || echo "/* vide : voir scripts/build-windows.sh */" > "$STUBS/$h.h"
done
export BINDGEN_EXTRA_CLANG_ARGS_x86_64_pc_windows_gnu="-I$STUBS"
export FFMPEG_DIR="$FFMPEG_WIN"
export PKG_CONFIG_ALLOW_CROSS=1
export PKG_CONFIG_PATH="$FFMPEG_WIN/lib/pkgconfig"
export PKG_CONFIG_SYSROOT_DIR=""

# Fonctionnalites par defaut de projekt-app, dont la video (feature `video`).
cargo build --release -p projekt-app --bin projekt --target "$TARGET"

# CARGO_TARGET_DIR (s'il est defini, relatif a la racine) remplace le dossier target/.
CIBLE_CARGO="${CARGO_TARGET_DIR:-target}"
case "$CIBLE_CARGO" in /*) ;; *) CIBLE_CARGO="$RACINE/$CIBLE_CARGO" ;; esac
EXE="$CIBLE_CARGO/$TARGET/release/projekt.exe"
[ -f "$EXE" ] || { echo "EXE introuvable : $EXE" >&2; exit 1; }

# Verification : le .exe ne doit importer que des DLL systeme Windows et les DLL ffmpeg.
# (vulkan-1.dll et d3dcompiler_47.dll ne sont pas importees : elles sont chargees a l'execution.)
IMPORTS=$(x86_64-w64-mingw32-objdump -p "$EXE" | sed -n 's/^[[:space:]]*DLL Name: //p' | sort -u)
echo "DLL importees par projekt.exe :"
echo "$IMPORTS" | sed 's/^/  /'
BAD=$(echo "$IMPORTS" | grep -viE '^(kernel32|user32|gdi32|advapi32|ntdll|ws2_32|msvcrt|ucrtbase|api-ms-win-[a-z0-9-]+|bcrypt|bcryptprimitives|userenv|shell32|shlwapi|shcore|ole32|oleaut32|combase|imm32|winmm|dwmapi|uxtheme|dxgi|d3d12|d3d11|dwrite|opengl32|comdlg32|version|setupapi|cfgmgr32|mmdevapi|propsys|crypt32|secur32|iphlpapi|rpcrt4|synchronization|psapi|powrprof|hid|msimg32|usp10|wininet|winhttp|av[a-z]+-[0-9]+|sw[a-z]+-[0-9]+)\.dll$' || true)
if [ -n "$BAD" ]; then
  echo "ERREUR : DLL non systeme importees :" >&2
  echo "$BAD" >&2
  exit 1
fi

rm -rf "$DIST"
mkdir -p "$DIST/examples"
cp "$EXE" "$DIST/projekt.exe"

# DLL ffmpeg LGPL : toutes celles du build (seules celles importees sont chargees). Les
# outils (ffmpeg.exe, ffplay.exe, ffprobe.exe) ne sont pas livres.
cp "$FFMPEG_WIN"/bin/*.dll "$DIST/"
cp "$FFMPEG_WIN/LICENSE.txt" "$DIST/LICENSE-ffmpeg.txt"
for dll in $(echo "$IMPORTS" | grep -iE '^(av|sw)'); do
  [ -f "$DIST/$dll" ] || { echo "ERREUR : $dll importee mais absente du build ffmpeg" >&2; exit 1; }
done
case "$(basename "$(readlink -f "$FFMPEG_WIN/..")")" in
  win-lgpl) ;;
  *) echo "ERREUR : le build ffmpeg livre n'est pas le build LGPL ($FFMPEG_WIN)" >&2; exit 1 ;;
esac
cp -r "$RACINE/examples/v3" "$DIST/examples/v3"

cat > "$DIST/README.txt" <<'EOF'
Projekt v3 - Windows x64
========================

Contenu :
  projekt.exe              l'application (interface, GPU via wgpu)
  av*.dll, sw*.dll         ffmpeg (build LGPL, DLL separees) : lecture video (noeud Video),
                           decodage materiel D3D11VA puis NVDEC, sinon logiciel
  LICENSE-ffmpeg.txt       licence de ffmpeg
  examples/v3/demo.projekt projet de demonstration

Utilisation (invite de commandes, dans ce dossier) :
  projekt.exe --info
      affiche l'adaptateur GPU choisi et son backend (DX12 ou Vulkan)
  projekt.exe --snapshot examples\v3\demo.projekt sortie.png
      rend le projet sans fenetre et ecrit un PNG
  projekt.exe
      lance l'interface

Variable d'environnement :
  PROJEKT_BACKEND=dx12     force DX12 (ou vulkan, metal, gl)

Prerequis : Windows 10 ou 11 x64 avec un pilote GPU recent (DX12 ou Vulkan).
Aucune DLL MinGW n'est necessaire : hors ffmpeg, le programme n'importe que des DLL systeme.

ffmpeg : les DLL fournies sont celles du build LGPL de BtbN (FFmpeg-Builds). Elles sont liees
dynamiquement : vous pouvez les remplacer par celles d'une autre version LGPL de FFmpeg 8.1
(memes numeros de DLL). Le code source de FFmpeg est sur https://ffmpeg.org/.

Profondeur par IA (bouton "Calculer la profondeur" des noeuds Video et Image, ou
projekt.exe --depth) : le modele et ses bibliotheques ne sont PAS dans ce dossier. Projekt
propose de les telecharger la premiere fois (environ 85 Mo), apres votre accord, et verifie leur
empreinte SHA-256. Licences : Depth Anything V2 Small, Apache-2.0 ; ONNX Runtime et son greffon
WebGPU, MIT ; dxcompiler.dll, LLVM ; D3D12Core.dll, Microsoft DirectX.
Ces bibliotheques demandent le runtime Visual C++ x64 de Microsoft, absent de certains Windows
neufs : https://aka.ms/vs/17/release/vc_redist.x64.exe. Le reste de Projekt n'en a pas besoin.

Voir docs/windows-v3.md dans le depot pour les essais effectues et les points restants.
EOF

echo "Bundle : dist/windows/Projekt/ (projekt.exe, DLL ffmpeg LGPL, examples/v3, README.txt)"
