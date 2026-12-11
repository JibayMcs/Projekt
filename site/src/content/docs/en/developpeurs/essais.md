---
title: Testing
description: Run the Projekt checks, headless renders and the editor test bench.
---

## The Rust gate

```sh
sh scripts/check-rust.sh
```

This script builds the workspace (`cargo build --workspace --all-targets`), runs all the tests
(`cargo test --workspace`), then those of the Projekt Link plugin (`scripts/test-plugin.sh`). It
must pass before any commit.

Tests that need a GPU fail if there is none. On a machine without a GPU, set
`PROJEKT_NO_GPU=1`: these tests are then skipped, and say so.

## Render a project without a window

```sh
projekt --snapshot examples/v3/demo.projekt rendu.png
projekt --snapshot tests/fixtures/pendules-ableton.projekt rendu.png --snapshot-position 16
```

`--snapshot` renders the output of a project to a PNG, without opening a window, then exits.
`--snapshot-position` sets the simulated Ableton transport to a position, in quarter notes. The
render is then deterministic. `--catalog-json [file]` writes the catalog of node types, without a
window or a GPU.

## The editor test bench

`scripts/gui-test.sh` runs Projekt under a private X server (Xvfb), plays a scenario with
xdotool and saves a PNG screenshot after each step:

```sh
sh scripts/gui-test.sh scripts/gui-test/zoom.scenario
```

It is used to check the node editor without touching the user's screen or session. The window
opens on an X server separate from the current session. The scenario works on a copy of the
project, in a temporary folder, and autosave writes there too. The script exits with 0 if all
checks pass, 1 otherwise, and 2 if the environment or the scenario is incorrect.

Requirements: `xvfb-run`, `xdotool` (`xvfb` and `xdotool` packages), `import` (ImageMagick) and
`python3`, plus the binary from `cargo build --release -p projekt-app`.

Each action of a scenario is one line: `click-node <name>`, `zoom-to <zoom> <x> <y>`,
`check-node <name>`, `key <combination>`, and so on. The actions and variables are described in
`docs/gui-test.md` in the repository.

## Network ports during tests

The test bench sets `PROJEKT_MCP_PORT=47921` and `PROJEKT_LINK_PORT=47920` for the Projekt it
launches. Ports 47810 (Projekt Link) and 47811 (MCP) of your working session must never be used
by a test: check that no instance of Projekt is already running before you start a test suite.
