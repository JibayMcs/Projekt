#!/bin/sh
# Lance les tests du coeur Projekt Link puis compile le crate du plugin (nih-plug, VST3),
# pour qu'une erreur de compilation du plugin fasse echouer la gate.
[ -f plugins/projekt-link/Cargo.toml ] || { echo "Pas de plugin."; exit 0; }
set -e
cd plugins/projekt-link
cargo test --quiet
(cd plugin && cargo build --quiet)
