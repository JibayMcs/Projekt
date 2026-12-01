#!/bin/sh
# Compile Projekt Link pour Windows x64 (cible x86_64-pc-windows-gnu, mingw) et assemble le bundle VST3
# dans plugins/projekt-link/dist/Projekt Link.vst3/Contents/x86_64-win/Projekt Link.vst3
set -eu

cd "$(dirname "$0")"
TARGET=x86_64-pc-windows-gnu
NAME="Projekt Link"

# Liaison statique de libgcc, winpthread et du runtime C : seules des DLL systeme Windows sont importees.
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="-C target-feature=+crt-static -C link-arg=-static-libgcc -C link-arg=-static"

# CARGO_TARGET_DIR (shared by several worktrees): one subdirectory per checkout, as in
# scripts/check-rust.sh, so that another worktree's DLL is never picked up.
if [ -n "${CARGO_TARGET_DIR:-}" ]; then
  case "$CARGO_TARGET_DIR" in
    */by-checkout/*) ;;
    *) CARGO_TARGET_DIR="$CARGO_TARGET_DIR/by-checkout/$(basename "$(cd ../.. && pwd -P)")"; export CARGO_TARGET_DIR ;;
  esac
  # A relative CARGO_TARGET_DIR is read by cargo from plugin/, where it runs.
  case "$CARGO_TARGET_DIR" in
    /*) CARGO_OUT="$CARGO_TARGET_DIR" ;;
    *) CARGO_OUT="plugin/$CARGO_TARGET_DIR" ;;
  esac
else
  CARGO_OUT="plugin/target"
fi

(cd plugin && cargo build --release --target "$TARGET")

DLL="$CARGO_OUT/$TARGET/release/projekt_link.dll"
[ -f "$DLL" ] || { echo "DLL introuvable : $DLL" >&2; exit 1; }

OUT="dist/$NAME.vst3/Contents/x86_64-win"
rm -rf "dist/$NAME.vst3"
mkdir -p "$OUT"
cp "$DLL" "$OUT/$NAME.vst3"

# Verification : la DLL ne doit importer que des DLL systeme Windows.
echo "DLL importees :"
IMPORTS=$(x86_64-w64-mingw32-objdump -p "$OUT/$NAME.vst3" | sed -n 's/^[[:space:]]*DLL Name: //p' | sort -u)
echo "$IMPORTS"
BAD=$(echo "$IMPORTS" | grep -viE '^(kernel32|user32|advapi32|ntdll|ws2_32|msvcrt|api-ms-win-[a-z0-9-]+|ucrtbase|bcrypt|userenv|shell32|ole32|oleaut32|gdi32|opengl32|comdlg32|secur32|crypt32|iphlpapi|rpcrt4|synchronization|ncrypt|bcryptprimitives)\.dll$' || true)
if [ -n "$BAD" ]; then
  echo "ERREUR : DLL non systeme importees :" >&2
  echo "$BAD" >&2
  exit 1
fi
echo "Bundle : plugins/projekt-link/dist/$NAME.vst3"
