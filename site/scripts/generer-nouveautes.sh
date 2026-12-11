#!/bin/sh
# Génère la page Nouveautés à partir des CHANGELOG : une section par version (## [X.Y.Z] - date),
# les titres ### descendent d'un niveau.
#   CHANGELOG.md     -> src/content/docs/nouveautes.mdx
#   CHANGELOG.en.md  -> src/content/docs/en/nouveautes.mdx (rien si le fichier n'existe pas)
# Usage : generer-nouveautes.sh [CHANGELOG [CHANGELOG_ANGLAIS]]. Sans argument, ceux du dépôt ;
# avec un seul, la page anglaise n'est pas touchée.
set -eu

SITE=$(cd "$(dirname "$0")/.." && pwd)
ROOT=$(cd "$SITE/.." && pwd)
if [ $# -eq 0 ]; then
  set -- "$ROOT/CHANGELOG.md" "$ROOT/CHANGELOG.en.md"
fi
DOCS="$SITE/src/content/docs"

# generer SOURCE SORTIE TITRE DESCRIPTION COMMENTAIRE
generer() {
  mkdir -p "$(dirname "$2")"
  {
    printf -- '---\ntitle: "%s"\ndescription: "%s"\n---\n\n' "$3" "$4"
    printf '{/* %s */}\n\n' "$5"
    awk '
      /^## \[/ { on = 1 }
      !on { next }
      /^## \[/ { sub(/^## /, "## "); print; next }
      /^### /  { sub(/^### /, "### "); print; next }
      { gsub(/</, "\\&lt;"); gsub(/\{/, "\\{"); print }
    ' "$1"
  } > "$2"
  echo "generer-nouveautes : $2 écrit" >&2
}

if [ -f "$1" ]; then
  generer "$1" "$DOCS/nouveautes.mdx" "Nouveautés" "Historique des versions de Projekt." \
    "Page générée depuis CHANGELOG.md par scripts/generer-nouveautes.sh"
else
  echo "generer-nouveautes : $1 introuvable, page inchangée." >&2
fi

if [ -n "${2:-}" ] && [ -f "$2" ]; then
  generer "$2" "$DOCS/en/nouveautes.mdx" "What's new" "Version history of Projekt." \
    "Generated from CHANGELOG.en.md by scripts/generer-nouveautes.sh"
fi
