#!/bin/sh
# Prépare une release : sh scripts/release.sh X.Y.Z
# Vérifie l'arbre propre et la branche main, met la version dans Cargo.toml (workspace) et
# Cargo.lock, exige une section X.Y.Z dans CHANGELOG.md (français) et dans CHANGELOG.en.md
# (anglais), régénère le catalogue du site s'il existe, committe « Release X.Y.Z » et pose le tag annoté vX.Y.Z.
# Ne pousse rien : la commande à lancer est affichée à la fin.
set -eu

cd "$(dirname "$0")/.."

VERSION=${1:-}
case "$VERSION" in
  [0-9]*.[0-9]*.[0-9]*) ;;
  *) echo "usage : sh scripts/release.sh X.Y.Z" >&2; exit 2 ;;
esac
case "$VERSION" in
  *[!0-9.]*) echo "version invalide : $VERSION (attendu X.Y.Z, chiffres seulement)" >&2; exit 2 ;;
esac
TAG="v$VERSION"

BRANCHE=$(git rev-parse --abbrev-ref HEAD)
[ "$BRANCHE" = main ] || { echo "release : il faut être sur la branche main (actuelle : $BRANCHE)" >&2; exit 1; }
[ -z "$(git status --porcelain)" ] || { echo "release : l'arbre de travail n'est pas propre" >&2; exit 1; }
if git rev-parse -q --verify "refs/tags/$TAG" >/dev/null; then
  echo "release : le tag $TAG existe déjà" >&2; exit 1
fi

# Les deux CHANGELOG (français et anglais) doivent avoir une section pour cette version
# (vérifié avant toute modification).
MANQUANTS=""
for journal in CHANGELOG.md CHANGELOG.en.md; do
  if ! grep -q "^## \[$VERSION\] - [0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]" "$journal"; then
    echo "release : $journal n'a pas de section « ## [$VERSION] - AAAA-MM-JJ »" >&2
    MANQUANTS=1
  fi
done
if [ -n "$MANQUANTS" ]; then
  echo "release : les notes de version s'écrivent en français et en anglais ; compléter d'abord" >&2
  exit 1
fi

# Version du workspace : première ligne « version = » de la section [workspace.package].
AVANT=$(sed -n '/^\[workspace\.package\]/,/^\[/{s/^version *= *"\(.*\)"/\1/p}' Cargo.toml | head -n1)
[ -n "$AVANT" ] || { echo "release : version introuvable dans [workspace.package] de Cargo.toml" >&2; exit 1; }
echo "release : $AVANT -> $VERSION"

TMP=$(mktemp)
trap 'rm -f "$TMP"' EXIT
awk -v v="$VERSION" '
  /^\[/ { dans = ($0 == "[workspace.package]") }
  dans && !fait && /^version *=/ { print "version = \"" v "\""; fait = 1; next }
  { print }
' Cargo.toml > "$TMP"
cat "$TMP" > Cargo.toml

# Cargo.lock : ne met à jour que les membres du workspace, sans réseau.
cargo update --workspace --offline --quiet
# The Projekt Link plugin has its own lockfiles that pull workspace crates (projekt-dsp,
# projekt-i18n): resolving them offline refreshes those versions too.
for manifest in plugins/projekt-link/Cargo.toml plugins/projekt-link/plugin/Cargo.toml; do
  [ -f "$manifest" ] && cargo metadata --offline --format-version 1 --manifest-path "$manifest" >/dev/null
done

if [ -f site/scripts/catalogue.sh ]; then
  echo "release : régénération de site/src/data/catalogue.json"
  sh site/scripts/catalogue.sh
fi

# La page Nouveautés du site est générée depuis CHANGELOG.md (français) et CHANGELOG.en.md (anglais).
if [ -f site/scripts/generer-nouveautes.sh ]; then
  sh site/scripts/generer-nouveautes.sh
fi

git add -A
git commit -q -m "Release $VERSION"
git tag -a "$TAG" -m "Projekt $VERSION"

echo "release : $TAG prêt (commit « Release $VERSION », tag annoté)."
echo "Pour publier (la CI construit et signe les binaires) :"
echo "  git push origin main $TAG"
