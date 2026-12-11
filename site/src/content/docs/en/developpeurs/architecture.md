---
title: Architecture
description: The Projekt crates, their role and the path of a change.
---

Projekt is a Cargo repository (workspace): a user interface application, a graph model and a
rendering engine, plus an MCP server, the Ableton Live receiver and video.

| Crate | Role |
| --- | --- |
| `projekt-app` | Application and `projekt` binary: egui interface, command line, built-in MCP server. |
| `projekt-graph` | Node graph model, without GPU: nodes, links, parameters, components, undoable history, type registry. |
| `projekt-engine` | Graph evaluation and wgpu rendering: one operator per node. |
| `projekt-mcp` | MCP server (local streamable HTTP): tools to read and change the graph. |
| `projekt-link` | OSC receiver for the Projekt Link plugin and shared Ableton state (notes, macros, level, transport). |
| `projekt-audio` | Audio input capture and analysis outside the renderer: bass, mids, treble bands, level, onsets. |
| `projekt-video` | Video decoding (types always present, ffmpeg decoder behind the `ffmpeg` feature). |

The Projekt Link plugin (`plugins/projekt-link`) is a separate library, which also builds
as a VST3 for Ableton Live.

## The path of a change

1. An action comes from the interface, or from an MCP tool. The MCP server never touches the
   graph: it sends a request over a channel, which the application handles on its own thread.
2. Every change goes through `History` (`projekt-graph`): it can be undone, and a batch of
   commands applies as a single unit.
3. The engine (`projekt-engine`) recomputes the nodes whose inputs, parameters or resolution
   have changed, in graph order. Each node produces a texture, a value, channels or a geometry
   depending on its type.
4. The interface shows the output and the state of each node (errors, warnings).

## Where the node types are

A node type is a definition (`crates/projekt-graph/src/nodes/`) and an operator
(`crates/projekt-engine/src/operators/`). Both are discovered at compile time, without a central
list: see [Add a node](../ajouter-un-noeud/).

## Network ports

- `47810`: receiver for the Projekt Link plugin (OSC).
- `47811`: built-in MCP server, listening on `127.0.0.1`. `--no-mcp` or `PROJEKT_MCP=0`
  disable it; `PROJEKT_MCP_PORT` changes the port.

Automated tests use other ports (see [Testing](../essais/)).
