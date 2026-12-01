#!/bin/sh
# Récupère les 3 dernières releases non préliminaires du dépôt et prépare :
#   site/public/telechargements/vX.Y.Z/   archives, installateur Windows (setup.exe), empreintes .sha256
#   site/public/mises-a-jour/latest.json  copie du release.json de la plus récente
# Rien n'est écrit s'il n'y a aucune release.
#
# Mode normal : `gh` + GH_TOKEN (ou GITHUB_TOKEN), dépôt GITHUB_REPOSITORY.
# Mode simulation : PROJEKT_RELEASES_LOCAL=DOSSIER contenant un sous-dossier vX.Y.Z par
# release (archives + release.json) ; `gh` n'est alors pas utilisé.
set -eu

SITE=$(cd "$(dirname "$0")/.." && pwd)
PUB="$SITE/public"
NB=${PROJEKT_RELEASES_NB:-3}
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

rm -rf "$PUB/telechargements" "$PUB/mises-a-jour"

# Tags à récupérer, du plus récent au plus ancien.
if [ -n "${PROJEKT_RELEASES_LOCAL:-}" ]; then
  TAGS=$(ls "$PROJEKT_RELEASES_LOCAL" | grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$' | sort -V -r | head -n "$NB" || true)
else
  : "${GITHUB_REPOSITORY:?GITHUB_REPOSITORY manquant}"
  export GH_TOKEN="${GH_TOKEN:-${GITHUB_TOKEN:-}}"
  TAGS=$(gh release list --repo "$GITHUB_REPOSITORY" --exclude-drafts --exclude-pre-releases \
    --limit 30 --json tagName --jq '.[].tagName' \
    | grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$' | sort -V -r | head -n "$NB" || true)
fi

if [ -z "$TAGS" ]; then
  echo "recuperer-releases : aucune release, rien à publier." >&2
  exit 0
fi

PREMIER=""
for t in $TAGS; do
  d="$TMP/$t"
  mkdir -p "$d"
  if [ -n "${PROJEKT_RELEASES_LOCAL:-}" ]; then
    cp -a "$PROJEKT_RELEASES_LOCAL/$t/." "$d/"
  else
    gh release download "$t" --repo "$GITHUB_REPOSITORY" --dir "$d" --pattern '*'
  fi
  mkdir -p "$PUB/telechargements/$t"
  for f in "$d"/*; do
    [ "$(basename "$f")" = "release.json" ] && continue
    cp "$f" "$PUB/telechargements/$t/"
  done
  if [ -z "$PREMIER" ]; then
    PREMIER=$t
    [ -f "$d/release.json" ] || { echo "recuperer-releases : release.json absent de $t." >&2; exit 1; }
    mkdir -p "$PUB/mises-a-jour"
    cp "$d/release.json" "$PUB/mises-a-jour/latest.json"
  fi
  echo "recuperer-releases : $t récupérée ($(ls "$PUB/telechargements/$t" | wc -l) fichiers)" >&2
done
echo "recuperer-releases : latest.json = $PREMIER" >&2
