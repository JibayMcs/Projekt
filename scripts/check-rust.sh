#!/bin/sh
# Gate de Projekt v3 : compile et teste le workspace Cargo racine (s'il existe),
# puis le plugin Projekt Link (coeur + crate VST3).
set -e
# Cargo names the artifacts of workspace crates by a hash that ignores the checkout path: when
# several worktrees share one CARGO_TARGET_DIR they overwrite each other's artifacts, and Cargo's
# mtime-based freshness check can then reuse another worktree's build (old catalog, foreign nodes,
# baked paths of a deleted worktree). Give each checkout its own subdirectory of the shared one.
if [ -n "$CARGO_TARGET_DIR" ]; then
  case "$CARGO_TARGET_DIR" in
    */by-checkout/*) ;;
    *) CARGO_TARGET_DIR="$CARGO_TARGET_DIR/by-checkout/$(basename "$(pwd -P)")"; export CARGO_TARGET_DIR ;;
  esac
fi
if [ -f Cargo.toml ]; then
  cargo build --workspace --all-targets --quiet
  cargo test --workspace --quiet
fi
sh scripts/test-plugin.sh
