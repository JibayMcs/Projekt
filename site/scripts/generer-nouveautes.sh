#!/bin/sh
# Génère site/src/content/docs/nouveautes.mdx à partir de CHANGELOG.md :
# une section par version (## [X.Y.Z] - date), les titres ### descendent d'un niveau.
set -eu

SITE=$(cd "$(dirname "$0")/.." && pwd)
ROOT=$(cd "$SITE/.." && pwd)
CHANGELOG="${1:-$ROOT/CHANGELOG.md}"
OUT="$SITE/src/content/docs/nouveautes.mdx"

[ -f "$CHANGELOG" ] || { echo "generer-nouveautes : $CHANGELOG introuvable, page inchangée." >&2; exit 0; }

{
  printf -- '---\ntitle: Nouveautés\ndescription: Historique des versions de Projekt.\n---\n\n'
  printf '{/* Page générée depuis CHANGELOG.md par scripts/generer-nouveautes.sh */}\n\n'
  awk '
    /^## \[/ { on = 1 }
    !on { next }
    /^## \[/ { sub(/^## /, "## "); print; next }
    /^### /  { sub(/^### /, "### "); print; next }
    { gsub(/</, "\\&lt;"); gsub(/\{/, "\\{"); print }
  ' "$CHANGELOG"
} > "$OUT"
echo "generer-nouveautes : $OUT écrit" >&2
