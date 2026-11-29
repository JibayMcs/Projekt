#!/bin/sh
# Construit toutes les versions de la doc dans site/dist :
#   /dev/        arbre courant
#   /vX.Y.Z/     les 5 tags les plus récents qui contiennent site/
#   /            copie de la release la plus récente (ou de dev s'il n'y a aucun tag)
#   /versions.json
# Les tags sont construits via `git worktree` dans un dossier temporaire.
set -eu

SITE=$(cd "$(dirname "$0")/.." && pwd)
ROOT=$(git -C "$SITE" rev-parse --show-toplevel)
DIST="$SITE/dist"
TMP=$(mktemp -d)
MAX_TAGS=5

cleanup() {
  for w in "$TMP"/wt-*; do
    [ -d "$w" ] && git -C "$ROOT" worktree remove --force "$w" >/dev/null 2>&1 || true
  done
  git -C "$ROOT" worktree prune >/dev/null 2>&1 || true
  rm -rf "$TMP"
}
trap cleanup EXIT

# build_one DOSSIER_SITE BASE VERSION SORTIE
build_one() {
  (
    cd "$1"
    [ -d node_modules ] || npm ci --no-audit --no-fund
    PROJEKT_DOC_BASE="$2" PROJEKT_DOC_VERSION="$3" npm run build -- --base "$2" --outDir "$4"
  )
}

# Données de la CI (téléchargements, latest.json) : non versionnées, donc absentes des
# worktrees des tags. On les copie dans chaque arbre avant construction pour que ses pages
# (ex. /telechargements/) les lisent ; seule la racine les sert ensuite (voir allege).
donnees_ci() {
  for d in telechargements mises-a-jour; do
    if [ -d "$SITE/public/$d" ]; then
      mkdir -p "$1/public"
      rm -rf "$1/public/$d"
      cp -a "$SITE/public/$d" "$1/public/$d"
    fi
  done
}

# Les binaires et le manifeste de mise à jour ne servent qu'à la racine.
allege() {
  rm -rf "$1/mises-a-jour" "$1"/telechargements/v[0-9]*
}

rm -rf "$DIST"
mkdir -p "$DIST"

# Tags vX.Y.Z contenant site/, du plus récent au plus ancien.
TAGS=""
N=0
for t in $(git -C "$ROOT" tag --list 'v[0-9]*.[0-9]*.[0-9]*' --sort=-version:refname); do
  git -C "$ROOT" cat-file -e "$t:site/package.json" 2>/dev/null || continue
  TAGS="$TAGS $t"
  N=$((N + 1))
  [ "$N" -ge "$MAX_TAGS" ] && break
done

JSON=""
add_json() { # version chemin date derniere
  [ -n "$JSON" ] && JSON="$JSON,"
  JSON="$JSON{\"version\":\"$1\",\"chemin\":\"$2\",\"date\":\"$3\",\"derniere\":$4}"
}

LATEST=""
for t in $TAGS; do
  v=${t#v}
  wt="$TMP/wt-$v"
  git -C "$ROOT" worktree add --detach "$wt" "$t" >/dev/null
  date=$(git -C "$ROOT" log -1 --format=%cs "$t")
  donnees_ci "$wt/site"
  if [ -z "$LATEST" ]; then
    LATEST=$t
    build_one "$wt/site" "/" "$v" "$TMP/root"
    add_json "$v" "/$t/" "$date" true
  else
    add_json "$v" "/$t/" "$date" false
  fi
  build_one "$wt/site" "/$t/" "$v" "$TMP/out-$t"
  allege "$TMP/out-$t"
  mkdir -p "$DIST/$t"
  cp -a "$TMP/out-$t/." "$DIST/$t/"
done

# Version dev (arbre courant).
build_one "$SITE" "/dev/" "${PROJEKT_DOC_VERSION:-}" "$TMP/out-dev"
allege "$TMP/out-dev"
mkdir -p "$DIST/dev"
cp -a "$TMP/out-dev/." "$DIST/dev/"
DEV_DATE=$(date +%Y-%m-%d)
JSON_ALL="{\"version\":\"dev\",\"chemin\":\"/dev/\",\"date\":\"$DEV_DATE\",\"derniere\":false}"
[ -n "$JSON" ] && JSON_ALL="$JSON_ALL,$JSON"

# Racine : release la plus récente, sinon dev.
if [ -z "$LATEST" ]; then
  build_one "$SITE" "/" "${PROJEKT_DOC_VERSION:-}" "$TMP/root"
fi
cp -a "$TMP/root/." "$DIST/"

printf '[%s]\n' "$JSON_ALL" > "$DIST/versions.json"
echo "Versions construites : dev${TAGS}"
