#!/bin/sh
# Construit toutes les versions de la doc dans site/dist :
#   /dev/        arbre courant
#   /vX.Y.Z/     les 5 tags les plus récents dont le contenu de doc existe
#   /            dernière release construite (son contenu, avec le design de main)
#   /versions.json
#
# Design (configuration, package.json, composants, styles, polices, accueil) : toujours celui de
# main. Contenu (site/src/content/docs/** et site/src/data/catalogue*.json) : celui de chaque tag.
# Chaque version a ses deux langues : le français à sa racine, l'anglais sous en/.
# Un tag est lu avec `git archive` ; aucun worktree n'est créé.
set -eu

SITE=$(cd "$(dirname "$0")/.." && pwd)
ROOT=$(git -C "$SITE" rev-parse --show-toplevel)
DIST="$SITE/dist"
TMP=$(mktemp -d)
MAX_TAGS=5
trap 'rm -rf "$TMP"' EXIT

# build_one DOSSIER_SITE BASE VERSION SORTIE
build_one() {
  (
    cd "$1" || exit 1
    [ -d node_modules ] || npm ci --no-audit --no-fund
    PROJEKT_DOC_BASE="$2" PROJEKT_DOC_VERSION="$3" npm run build -- --base "$2" --outDir "$4"
  )
}

# Données de la CI : non versionnées, donc absentes des tags. Les pages ne lisent que
# mises-a-jour/latest.json : seul ce dossier est copié dans le site d'un tag. Les binaires
# (telechargements/, plusieurs centaines de Mo par release) ne sont servis qu'à la racine et y
# sont ajoutés après sa construction (voir binaires_racine) : les copier dans chaque version
# remplissait le disque de la CI.
donnees_ci() {
  if [ -d "$SITE/public/mises-a-jour" ]; then
    mkdir -p "$1/public"
    rm -rf "$1/public/mises-a-jour"
    cp -a "$SITE/public/mises-a-jour" "$1/public/mises-a-jour"
  fi
}

# Binaires de la CI dans le site de la racine (liens durs si possible).
binaires_racine() {
  # The /telechargements/ page shares the folder: release folders are merged next to it. A root
  # built from the current tree (no tag) already has them, copied from public/.
  [ -d "$SITE/public/telechargements" ] || return 0
  mkdir -p "$1/telechargements"
  for r in "$SITE/public/telechargements"/*; do
    [ -e "$1/telechargements/$(basename "$r")" ] && continue
    cp -al "$r" "$1/telechargements/" 2>/dev/null || cp -a "$r" "$1/telechargements/"
  done
}

# Les binaires et le manifeste de mise à jour ne servent qu'à la racine.
allege() {
  rm -rf "$1/mises-a-jour" "$1"/telechargements/v[0-9]*
}

# site_de_tag VERSION TAG : dossier de construction d'un tag. Il contient le site de main
# (configuration, composants, styles, dépendances),
# et le contenu du tag à la place de celui de main. L'accueil reste celui de main.
site_de_tag() {
  dossier="$TMP/site-$1"
  mkdir -p "$dossier"
  tar -C "$SITE" --exclude=./node_modules --exclude=./dist --exclude=./.astro -cf - . | tar -C "$dossier" -xf -
  # Dépendances de main, copiées en liens durs (Astro/Vite ne supportent pas un node_modules lié
  # par lien symbolique : il résout les chemins réels). Repli sur une copie si le FS diffère.
  cp -al "$SITE/node_modules" "$dossier/node_modules" 2>/dev/null || cp -a "$SITE/node_modules" "$dossier/node_modules"

  rm -rf "$dossier/src/content/docs" "$dossier/src/data/catalogue.json" "$dossier/src/data/catalogue.en.json"
  mkdir -p "$dossier/src/content" "$dossier/src/data"
  git -C "$ROOT" archive "$2" site/src/content/docs | tar -C "$dossier/src/content" --strip-components=3 -xf -
  if git -C "$ROOT" cat-file -e "$2:site/src/data/catalogue.json" 2>/dev/null; then
    git -C "$ROOT" show "$2:site/src/data/catalogue.json" > "$dossier/src/data/catalogue.json"
  else
    # Tag sans référence des nœuds : la collection n'ajoute aucune page de référence.
    printf '{"format":1,"projekt":"%s","node_types":[]}\n' "$1" > "$dossier/src/data/catalogue.json"
  fi
  # Référence anglaise : seulement si le tag a son catalogue anglais.
  if git -C "$ROOT" cat-file -e "$2:site/src/data/catalogue.en.json" 2>/dev/null; then
    git -C "$ROOT" show "$2:site/src/data/catalogue.en.json" > "$dossier/src/data/catalogue.en.json"
  fi
  # Home pages: the custom ones of main (src/pages/, already copied with the site), so a tag's
  # own docs index is dropped.
  rm -f "$dossier/src/content/docs/index.mdx" "$dossier/src/content/docs/en/index.mdx"
  # Release notes pages: regenerated from the tag's own CHANGELOG.md and CHANGELOG.en.md (the
  # committed page can lag behind the CHANGELOG).
  if git -C "$ROOT" cat-file -e "$2:CHANGELOG.md" 2>/dev/null && [ -f "$dossier/src/content/docs/nouveautes.mdx" ]; then
    git -C "$ROOT" show "$2:CHANGELOG.md" > "$TMP/changelog-$1.md"
    # Absent du tag : le script ne touche pas la page anglaise.
    git -C "$ROOT" show "$2:CHANGELOG.en.md" > "$TMP/changelog-$1.en.md" 2>/dev/null || rm -f "$TMP/changelog-$1.en.md"
    (cd "$dossier" && sh scripts/generer-nouveautes.sh "$TMP/changelog-$1.md" "$TMP/changelog-$1.en.md" 2>/dev/null)
  fi

  donnees_ci "$dossier"
  echo "$dossier"
}

rm -rf "$DIST"
mkdir -p "$DIST"

[ -d "$SITE/node_modules" ] || (cd "$SITE" && npm ci --no-audit --no-fund)

# Tags vX.Y.Z dont le contenu de doc existe, du plus récent au plus ancien.
TAGS=""
N=0
for t in $(git -C "$ROOT" tag --list 'v[0-9]*.[0-9]*.[0-9]*' --sort=-version:refname); do
  git -C "$ROOT" cat-file -e "$t:site/src/content/docs" 2>/dev/null || continue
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
CONSTRUITS=""
for t in $TAGS; do
  v=${t#v}
  dossier=$(site_de_tag "$v" "$t")
  if ! build_one "$dossier" "/$t/" "$v" "$TMP/out-$t"; then
    echo "AVERTISSEMENT : $t est ignoré, son contenu ne passe pas le schéma actuel des collections (erreur ci-dessus). Les autres versions sont construites." >&2
    continue
  fi
  allege "$TMP/out-$t"
  mkdir -p "$DIST/$t"
  cp -a "$TMP/out-$t/." "$DIST/$t/"
  CONSTRUITS="$CONSTRUITS $t"
  date=$(git -C "$ROOT" log -1 --format=%cs "$t")
  if [ -z "$LATEST" ]; then
    # Première version construite : sa doc sert aussi à la racine.
    LATEST=$t
    build_one "$dossier" "/" "$v" "$TMP/root"
    add_json "$v" "/$t/" "$date" true
  else
    add_json "$v" "/$t/" "$date" false
  fi
  # Place libérée au fil des versions (dépendances copiées, sortie déjà dans dist).
  rm -rf "$TMP/out-$t" "$dossier"
done

# Version dev (arbre courant).
build_one "$SITE" "/dev/" "${PROJEKT_DOC_VERSION:-}" "$TMP/out-dev"
allege "$TMP/out-dev"
mkdir -p "$DIST/dev"
cp -a "$TMP/out-dev/." "$DIST/dev/"
DEV_DATE=$(date +%Y-%m-%d)
JSON_ALL="{\"version\":\"dev\",\"chemin\":\"/dev/\",\"date\":\"$DEV_DATE\",\"derniere\":false}"
[ -n "$JSON" ] && JSON_ALL="$JSON_ALL,$JSON"

# Racine : dernière release construite, sinon dev.
if [ -z "$LATEST" ]; then
  build_one "$SITE" "/" "${PROJEKT_DOC_VERSION:-}" "$TMP/root"
fi
binaires_racine "$TMP/root"
cp -a "$TMP/root/." "$DIST/"

printf '[%s]\n' "$JSON_ALL" > "$DIST/versions.json"
echo "Versions construites : dev${CONSTRUITS}"
