#!/bin/sh
# Assemble le dossier « Claude » du paquet Windows (Claude Desktop) : README, configuration
# d'exemple, script d'installation PowerShell et la skill projekt-vj (dossier skills/projekt-vj,
# et archive projekt-vj.zip à importer). Utilisé par la CI de release (job Windows) et par
# scripts/paquet-windows.sh, qui y ajoute les médias du clip.
#
# Usage : sh scripts/paquet-claude.sh DESTINATION
#   DESTINATION ne doit pas exister ; le dossier est créé.
set -eu

RACINE=$(cd "$(dirname "$0")/.." && pwd)
D=${1:?usage : $0 DESTINATION}
[ ! -e "$D" ] || { echo "paquet-claude : $D existe déjà" >&2; exit 1; }

cp -r "$RACINE/paquet/windows/Claude" "$D"
( cd "$D/skills" && zip -qr ../projekt-vj.zip projekt-vj )
# Script PowerShell : fins de ligne Windows.
sed -i 's/$/\r/' "$D/installer-mcp-claude-desktop.ps1"
