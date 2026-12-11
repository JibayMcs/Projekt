#!/bin/sh
# Signe les archives d'une release et écrit release.json (contrat latest.json du site).
#
# Usage :
#   sh scripts/signer-release.sh X.Y.Z DOSSIER
#       DOSSIER contient Projekt-X.Y.Z-windows-x64.zip et Projekt-X.Y.Z-linux-x64.tar.gz, et
#       facultativement Projekt-X.Y.Z-windows-x64-setup.exe (installateur Windows).
#       Écrit dans DOSSIER : <fichier>.sha256 pour chacun et release.json.
#       Les archives restent la source de mise à jour (champ « assets ») ; l'installateur est
#       un téléchargement distinct (champ « installateurs », ignoré par les anciennes versions).
#   sh scripts/signer-release.sh --notes X.Y.Z
#       Affiche sur la sortie standard les notes de la release GitHub : la section de cette
#       version dans CHANGELOG.en.md, un séparateur, puis celle de CHANGELOG.md.
#
# Dans release.json, « notes » porte la section française (seul champ lu par les versions déjà
# installées) et « notes_en » la section anglaise. Les deux sections sont obligatoires.
#
# La clé privée ed25519 (PEM, openssl) est lue dans la variable d'environnement
# PROJEKT_SIGNING_KEY (contenu PEM), ou dans le fichier désigné par PROJEKT_SIGNING_KEY_FILE.
# La signature porte sur les octets de l'archive (openssl pkeyutl -sign -rawin), en base64.
# Variables facultatives : PROJEKT_RELEASE_DATE (AAAA-MM-JJ, défaut : aujourd'hui, UTC),
# PROJEKT_CHANGELOG et PROJEKT_CHANGELOG_EN (défaut : CHANGELOG.md et CHANGELOG.en.md à la
# racine du dépôt).
set -eu

RACINE=$(cd "$(dirname "$0")/.." && pwd)
CHANGELOG=${PROJEKT_CHANGELOG:-$RACINE/CHANGELOG.md}
CHANGELOG_EN=${PROJEKT_CHANGELOG_EN:-$RACINE/CHANGELOG.en.md}

notes() {
  # Corps de la section « ## [$1] » du fichier $2 jusqu'à la section suivante, sans lignes
  # vides aux bords.
  awk -v v="$1" '
    /^## \[/ { if (dans) exit; dans = (index($0, "## [" v "]") == 1); next }
    dans { print }
  ' "$2" | awk '{ if (!NF && !debut) next; debut = 1; lignes[++n] = $0 }
    END { while (n > 0 && lignes[n] == "") n--; for (i = 1; i <= n; i++) print lignes[i] }'
}

# Remplit TEXTE (français) et TEXTE_EN (anglais), ou échoue si une section manque.
lire_notes() {
  TEXTE=$(notes "$1" "$CHANGELOG")
  [ -n "$TEXTE" ] || { echo "signer-release : pas de section $1 dans $CHANGELOG" >&2; exit 1; }
  TEXTE_EN=$(notes "$1" "$CHANGELOG_EN")
  [ -n "$TEXTE_EN" ] || { echo "signer-release : pas de section $1 dans $CHANGELOG_EN" >&2; exit 1; }
}

if [ "${1:-}" = "--notes" ]; then
  VERSION=${2:?usage : $0 --notes X.Y.Z}
  lire_notes "$VERSION"
  printf '%s\n\n---\n\n%s\n' "$TEXTE_EN" "$TEXTE"
  exit 0
fi

VERSION=${1:?usage : $0 X.Y.Z DOSSIER}
DOSSIER=${2:?usage : $0 X.Y.Z DOSSIER}
[ -d "$DOSSIER" ] || { echo "signer-release : dossier introuvable : $DOSSIER" >&2; exit 1; }
DOSSIER=$(cd "$DOSSIER" && pwd)

lire_notes "$VERSION"

# Clé privée dans un fichier temporaire à droits restreints, effacé en sortie.
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
umask 077
if [ -n "${PROJEKT_SIGNING_KEY_FILE:-}" ]; then
  cp "$PROJEKT_SIGNING_KEY_FILE" "$TMP/cle.pem"
elif [ -n "${PROJEKT_SIGNING_KEY:-}" ]; then
  printf '%s\n' "$PROJEKT_SIGNING_KEY" > "$TMP/cle.pem"
else
  echo "signer-release : définir PROJEKT_SIGNING_KEY (PEM) ou PROJEKT_SIGNING_KEY_FILE" >&2
  exit 1
fi

DATE=${PROJEKT_RELEASE_DATE:-$(date -u +%Y-%m-%d)}
BASE_URL="https://projekt.jibaymcs.fr/telechargements/v$VERSION"
NOTES_FICHIER="$TMP/notes.txt"
printf '%s\n' "$TEXTE" > "$NOTES_FICHIER"
NOTES_EN_FICHIER="$TMP/notes-en.txt"
printf '%s\n' "$TEXTE_EN" > "$NOTES_EN_FICHIER"

LIGNES="$TMP/assets.tsv"
: > "$LIGNES"
INSTALLATEURS="$TMP/installateurs.tsv"
: > "$INSTALLATEURS"
for PAIRE in "windows-x64:Projekt-$VERSION-windows-x64.zip:assets" "linux-x64:Projekt-$VERSION-linux-x64.tar.gz:assets" "windows-x64:Projekt-$VERSION-windows-x64-setup.exe:installateurs"; do
  PLATEFORME=${PAIRE%%:*}
  RESTE=${PAIRE#*:}
  NOM=${RESTE%%:*}
  CHAMP=${RESTE#*:}
  FICHIER="$DOSSIER/$NOM"
  if [ ! -f "$FICHIER" ]; then
    [ "$CHAMP" = "installateurs" ] && continue
    echo "signer-release : archive manquante : $FICHIER" >&2
    exit 1
  fi
  SHA=$(sha256sum "$FICHIER" | cut -d' ' -f1)
  TAILLE=$(wc -c < "$FICHIER" | tr -d ' ')
  openssl pkeyutl -sign -rawin -inkey "$TMP/cle.pem" -in "$FICHIER" -out "$TMP/sig.bin"
  SIGNATURE=$(base64 -w0 < "$TMP/sig.bin")
  printf '%s  %s\n' "$SHA" "$NOM" > "$FICHIER.sha256"
  CIBLE="$LIGNES"
  [ "$CHAMP" = "installateurs" ] && CIBLE="$INSTALLATEURS"
  printf '%s\t%s\t%s\t%s\t%s\n' "$PLATEFORME" "$BASE_URL/$NOM" "$SHA" "$TAILLE" "$SIGNATURE" >> "$CIBLE"
  echo "signer-release : $NOM signé ($TAILLE octets)" >&2
done

python3 - "$VERSION" "$DATE" "$NOTES_FICHIER" "$LIGNES" "$DOSSIER/release.json" "$INSTALLATEURS" "$NOTES_EN_FICHIER" <<'PY'
import json, sys
version, date, notes_f, lignes_f, sortie, inst_f, notes_en_f = sys.argv[1:]
def lire(chemin):
    r = {}
    for l in open(chemin, encoding="utf-8"):
        p, url, sha, taille, sig = l.rstrip("\n").split("\t")
        r[p] = {"url": url, "sha256": sha, "taille": int(taille), "signature": sig}
    return r
assets = lire(lignes_f)
installateurs = lire(inst_f)
doc = {
    "version": version,
    "date": date,
    "notes": open(notes_f, encoding="utf-8").read().strip(),
    "notes_en": open(notes_en_f, encoding="utf-8").read().strip(),
    "page": "https://projekt.jibaymcs.fr/nouveautes/",
    "page_en": "https://projekt.jibaymcs.fr/en/nouveautes/",
    "assets": assets,
}
if installateurs:
    doc["installateurs"] = installateurs
with open(sortie, "w", encoding="utf-8") as f:
    json.dump(doc, f, ensure_ascii=False, indent=2)
    f.write("\n")
PY
echo "signer-release : $DOSSIER/release.json écrit" >&2
