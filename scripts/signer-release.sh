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
#       Affiche sur la sortie standard la section de CHANGELOG.md de cette version.
#
# La clé privée ed25519 (PEM, openssl) est lue dans la variable d'environnement
# PROJEKT_SIGNING_KEY (contenu PEM), ou dans le fichier désigné par PROJEKT_SIGNING_KEY_FILE.
# La signature porte sur les octets de l'archive (openssl pkeyutl -sign -rawin), en base64.
# Variables facultatives : PROJEKT_RELEASE_DATE (AAAA-MM-JJ, défaut : aujourd'hui, UTC),
# PROJEKT_CHANGELOG (défaut : CHANGELOG.md à la racine du dépôt).
set -eu

RACINE=$(cd "$(dirname "$0")/.." && pwd)
CHANGELOG=${PROJEKT_CHANGELOG:-$RACINE/CHANGELOG.md}

notes() {
  # Corps de la section « ## [$1] » jusqu'à la section suivante, sans lignes vides aux bords.
  awk -v v="$1" '
    /^## \[/ { if (dans) exit; dans = (index($0, "## [" v "]") == 1); next }
    dans { print }
  ' "$CHANGELOG" | awk '{ if (!NF && !debut) next; debut = 1; lignes[++n] = $0 }
    END { while (n > 0 && lignes[n] == "") n--; for (i = 1; i <= n; i++) print lignes[i] }'
}

if [ "${1:-}" = "--notes" ]; then
  VERSION=${2:?usage : $0 --notes X.Y.Z}
  TEXTE=$(notes "$VERSION")
  [ -n "$TEXTE" ] || { echo "signer-release : pas de section $VERSION dans $CHANGELOG" >&2; exit 1; }
  printf '%s\n' "$TEXTE"
  exit 0
fi

VERSION=${1:?usage : $0 X.Y.Z DOSSIER}
DOSSIER=${2:?usage : $0 X.Y.Z DOSSIER}
[ -d "$DOSSIER" ] || { echo "signer-release : dossier introuvable : $DOSSIER" >&2; exit 1; }
DOSSIER=$(cd "$DOSSIER" && pwd)

TEXTE=$(notes "$VERSION")
[ -n "$TEXTE" ] || { echo "signer-release : pas de section $VERSION dans $CHANGELOG" >&2; exit 1; }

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

python3 - "$VERSION" "$DATE" "$NOTES_FICHIER" "$LIGNES" "$DOSSIER/release.json" "$INSTALLATEURS" <<'PY'
import json, sys
version, date, notes_f, lignes_f, sortie, inst_f = sys.argv[1:]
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
    "page": "https://projekt.jibaymcs.fr/nouveautes/",
    "assets": assets,
}
if installateurs:
    doc["installateurs"] = installateurs
with open(sortie, "w", encoding="utf-8") as f:
    json.dump(doc, f, ensure_ascii=False, indent=2)
    f.write("\n")
PY
echo "signer-release : $DOSSIER/release.json écrit" >&2
