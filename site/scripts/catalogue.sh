#!/bin/sh
# Régénère site/src/data/catalogue.json (français) et catalogue.en.json (anglais) : le
# catalogue de tous les types de nœuds, lu dans le registre du binaire projekt (même source que
# l'outil MCP describe_capabilities). Les fichiers sont versionnés : les pages « Référence des
# nœuds » du site se construisent à partir d'eux.
# À relancer à chaque modification d'un nœud, et à chaque release (scripts/release.sh le fait).
set -eu

cd "$(dirname "$0")/../.."
cargo run --release --quiet -p projekt-app -- --lang fr --catalog-json site/src/data/catalogue.json
cargo run --release --quiet -p projekt-app -- --lang en --catalog-json site/src/data/catalogue.en.json
