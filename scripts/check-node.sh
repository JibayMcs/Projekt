#!/bin/sh
# Quick check run after each node task: English code, then the tests of the two crates the IDEuh
# gate does not run (translation catalog and application).
set -e
cd "$(dirname "$0")/.."
# One Cargo target subdirectory per checkout, see scripts/check-rust.sh.
if [ -n "$CARGO_TARGET_DIR" ]; then
  case "$CARGO_TARGET_DIR" in
    */by-checkout/*) ;;
    *) CARGO_TARGET_DIR="$CARGO_TARGET_DIR/by-checkout/$(basename "$(pwd -P)")"; export CARGO_TARGET_DIR ;;
  esac
fi
sh scripts/check-english.sh
cargo test -p projekt-i18n -p projekt-app --quiet
