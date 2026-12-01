#!/bin/sh
# Generates the application icons (PNG sizes and multi-size .ico) from the official brand SVGs.
# Output (versioned, regenerate after any logo change): crates/projekt-app/assets/icons/
#
# Sources (site/src/assets/brand/, never edited here):
#   favicon.svg       simplified small-size drawing, used for 16 and 24 px
#   projekt-icon.svg  rounded square icon, used for every size from 32 px
#
# Tools: rsvg-convert (librsvg) or resvg to rasterize, ImageMagick (`convert` or `magick`)
# for the .ico. Without a rasterizer, ImageMagick's internal SVG renderer is the fallback
# (enough for these flat shapes). Usage: sh scripts/brand-icons.sh
set -eu
cd "$(dirname "$0")/.."
BRAND=site/src/assets/brand
OUT=crates/projekt-app/assets/icons
mkdir -p "$OUT"

IM=""
if command -v magick >/dev/null 2>&1; then IM=magick; elif command -v convert >/dev/null 2>&1; then IM=convert; fi

raster() { # raster SVG SIZE OUTPUT
  if command -v rsvg-convert >/dev/null 2>&1; then
    rsvg-convert -w "$2" -h "$2" -o "$3" "$1"
  elif command -v resvg >/dev/null 2>&1; then
    resvg -w "$2" -h "$2" "$1" "$3"
  elif [ -n "$IM" ]; then
    # Rasterize large then downscale: the internal renderer anti-aliases poorly at density 72.
    $IM -background none -density $((72 * 4 * $2 / 256 + 1)) "$1" -resize "${2}x${2}" -define png:color-type=6 "$3"
  else
    echo "no SVG rasterizer found (rsvg-convert, resvg or ImageMagick)" >&2; exit 1
  fi
}

for s in 16 24; do raster "$BRAND/favicon.svg" "$s" "$OUT/projekt-$s.png"; done
for s in 32 48 64 128 256 512 1024; do raster "$BRAND/projekt-icon.svg" "$s" "$OUT/projekt-$s.png"; done

[ -n "$IM" ] || { echo "ImageMagick is required for the .ico" >&2; exit 1; }
$IM "$OUT/projekt-16.png" "$OUT/projekt-24.png" "$OUT/projekt-32.png" "$OUT/projekt-48.png" \
    "$OUT/projekt-64.png" "$OUT/projekt-256.png" "$OUT/projekt.ico"
echo "icons written to $OUT"
