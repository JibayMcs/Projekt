#!/bin/sh
# Lance les tests du plugin Projekt Link, s'il existe.
[ -f plugins/projekt-link/Cargo.toml ] || { echo "Pas de plugin."; exit 0; }
cd plugins/projekt-link && exec cargo test --quiet
