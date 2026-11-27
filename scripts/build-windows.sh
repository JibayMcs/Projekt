#!/bin/sh
# Compile Projekt v3 (binaire projekt) pour Windows x64, cible x86_64-pc-windows-gnu (mingw),
# puis assemble le dossier livrable dist/windows/Projekt/ :
#   projekt.exe, examples/v3/, README.txt
# Le runtime mingw (libgcc, libstdc++, winpthread) est lie statiquement : seules des DLL
# systeme Windows sont importees. Meme methode que plugins/projekt-link/build-windows.sh.
set -eu

cd "$(dirname "$0")/.."
RACINE=$(pwd)
TARGET=x86_64-pc-windows-gnu
DIST="$RACINE/dist/windows/Projekt"

export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="-C target-feature=+crt-static -C link-arg=-static-libgcc -C link-arg=-static"

cargo build --release -p projekt-app --bin projekt --target "$TARGET"

EXE="$RACINE/target/$TARGET/release/projekt.exe"
[ -f "$EXE" ] || { echo "EXE introuvable : $EXE" >&2; exit 1; }

# Verification : le .exe ne doit importer que des DLL systeme Windows.
# (vulkan-1.dll et d3dcompiler_47.dll ne sont pas importees : elles sont chargees a l'execution.)
IMPORTS=$(x86_64-w64-mingw32-objdump -p "$EXE" | sed -n 's/^[[:space:]]*DLL Name: //p' | sort -u)
echo "DLL importees par projekt.exe :"
echo "$IMPORTS" | sed 's/^/  /'
BAD=$(echo "$IMPORTS" | grep -viE '^(kernel32|user32|gdi32|advapi32|ntdll|ws2_32|msvcrt|ucrtbase|api-ms-win-[a-z0-9-]+|bcrypt|bcryptprimitives|userenv|shell32|shlwapi|shcore|ole32|oleaut32|combase|imm32|winmm|dwmapi|uxtheme|dxgi|d3d12|d3d11|dwrite|opengl32|comdlg32|version|setupapi|cfgmgr32|crypt32|secur32|iphlpapi|rpcrt4|synchronization|psapi|powrprof|hid|msimg32|usp10|wininet|winhttp)\.dll$' || true)
if [ -n "$BAD" ]; then
  echo "ERREUR : DLL non systeme importees :" >&2
  echo "$BAD" >&2
  exit 1
fi

rm -rf "$DIST"
mkdir -p "$DIST/examples"
cp "$EXE" "$DIST/projekt.exe"
cp -r "$RACINE/examples/v3" "$DIST/examples/v3"

cat > "$DIST/README.txt" <<'EOF'
Projekt v3 - Windows x64
========================

Contenu :
  projekt.exe              l'application (interface, GPU via wgpu)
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
Aucune DLL MinGW n'est necessaire : le programme n'importe que des DLL systeme.
Voir docs/windows-v3.md dans le depot pour les essais effectues et les points restants.
EOF

echo "Bundle : dist/windows/Projekt/ (projekt.exe, examples/v3, README.txt)"
