#!/bin/sh
# Gate de Projekt v3 : compile et teste le workspace Cargo racine (s'il existe),
# puis le plugin Projekt Link (coeur + crate VST3).
set -e
if [ -f Cargo.toml ]; then
  cargo build --workspace --all-targets --quiet
  cargo test --workspace --quiet
fi
sh scripts/test-plugin.sh
