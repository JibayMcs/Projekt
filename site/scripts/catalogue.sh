#!/bin/sh
# Régénère site/src/data/catalogue.json : le catalogue de tous les types de nœuds, lu dans le
# registre du binaire projekt (même source que l'outil MCP describe_capabilities). Le fichier
# est versionné : les pages « Référence des nœuds » du site se construisent à partir de lui.
# À relancer à chaque modification d'un nœud, et à chaque release (scripts/release.sh le fait).
set -eu

cd "$(dirname "$0")/../.."
cargo run --release --quiet -p projekt-app -- --catalogue-json site/src/data/catalogue.json
