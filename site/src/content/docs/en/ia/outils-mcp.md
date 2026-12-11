---
title: List of MCP tools
description: All the tools that Projekt makes available to Claude.
sidebar:
  order: 6
---

Tool names and descriptions are in English. A node is identified by its **ID** (a number, visible with `get_graph`). Ports are written `id.port`, for example `12.output`.

## Read

| Tool | Role |
| --- | --- |
| `describe_capabilities` | lists the node types (ports, parameters, ranges, categories) and the command format |
| `describe_node` | describes a node: parameters (value, default, limits, unit, choices, modulation), inputs, outputs, error, current channels |
| `get_graph` | returns the current graph and the component open in the editor |
| `get_errors` | lists the errors per node (invalid shader, file not found...) |
| `get_channels` | current values of the channels of the Channels nodes (audio analysis, LFO...) |
| `get_ableton` | state of Ableton Live received through Projekt Link: tempo, playback, position, slots, macros, levels |
| `get_performance` | CPU and GPU cost of the frame and of each node, actual frame rate of the output, estimated graphics memory ([details](#measure-performance)) |

### Measure performance

`get_performance` returns, without any environment variable:

- `cpu.evaluation_ms`: CPU time to compute the graph per frame, on average (`avg`) and at worst (`max`);
- `cpu.frame_ms`: CPU time of the whole frame, interface included;
- `cpu.nodes`: the CPU cost of each node, with `avg_ms` (per frame), `max_ms` and `recomputed` (number of frames that recomputed it);
- `nodes` and `gpu_frame_ms`: the GPU cost, if the graphics card can measure it;
- `gpu_memory`: the estimated graphics memory.

CPU times cover the last 120 frames (2 seconds at 60 fps). The budget of a frame at 60 fps is 16.7 ms. When the Projekt window is minimized and no output is visible, only the computations requested by the tools are counted. The same figures are in the **View > Performance panel**.

## Change

| Tool | Role |
| --- | --- |
| `apply_commands` | atomic batch of commands: add, remove, connect, disconnect, set, bind a modulation, move, rename, group, expose... All or nothing |
| `set_params` | sets several parameters of several nodes in a single undo step |
| `connect` | connects an output to an input (`from` and `to`) |
| `disconnect` | removes a link |
| `group_nodes` | groups nodes into a component |
| `ungroup` | ungroups a component |
| `expose_param` | exposes the parameter of a contained node on its component |
| `arrange_nodes` | arranges the nodes from left to right following the flow |
| `create_shader` | creates a shader node (WGSL or GLSL) with its code, returns the compile error if any |
| `create_scene_3d` | creates a standard 3D scene at once (render, camera, light, objects with a material) |

## Look

| Tool | Role |
| --- | --- |
| `snapshot` | PNG image of a node or of the output, right now (`max_size`: 512 by default) |
| `snapshot_at` | PNG image at a given time (`time` in seconds or `position` in Ableton quarter notes), without changing what you see; `bpm`, `link_slots` (stems or values per slot) and `warmup` [simulate Ableton and replay state](../../guide/enregistrer-exporter-video/#simulate-ableton-and-replay-state) |
| `set_preview_mode` | sets the preview mode of the nodes (`all`, `output`, `hover`, `frozen`) and pauses the animation |

## Music

| Tool | Role |
| --- | --- |
| `transport` | `play`, `pause` or `seek` (position in seconds) on an Audio Player |
| `subtitles` | reads or retimes the lines of a Subtitles node (`texture.subtitles`): `edits` (index, start, end, text) and `shift` rewrite the `.srt` or `.lrc` file with a `.bak` backup |

## Undo

| Tool | Role |
| --- | --- |
| `undo` | undoes the last change made through MCP (refuses to undo a user action, unless `force`) |
| `redo` | redoes the last undone change |

## Projects

| Tool | Role |
| --- | --- |
| `save_project` | saves the open project (optional `.projekt` `path`, `overwrite` to replace another file) |
| `open_project` | opens a `.projekt` file (refused if the current project has unsaved changes) |
| `list_examples` | lists the example projects |
| `open_example` | opens an example from the list |

## The commands of `apply_commands`

Each command is an object with an `op` field. A node is identified by its ID or by the `ref` of an `add_node` placed earlier in the same batch: you can create and connect in a single call.

| `op` | Effect |
| --- | --- |
| `add_node` | adds a node (`kind`, `ref`, `params`, `position`, `name`) |
| `remove_node` | removes a node |
| `connect` / `disconnect` | connects or disconnects an output and an input |
| `set_param` | sets a parameter (number, boolean, text or array of 2, 3 or 4 numbers) |
| `bind_modulation` | binds a parameter to a channel (`source`, `channel`, `scale`, `offset`, `range`) |
| `unbind_modulation` | removes the modulation of a parameter |
| `move_node` / `rename_node` | moves or renames |
| `group` / `ungroup` | groups into a component or ungroups |
| `expose_param` / `hide_param` | exposes or hides a parameter on a component |

Example:

```json
{
  "commands": [
    {"op": "add_node", "kind": "texture.color", "ref": "c", "params": {"color": [1, 0, 0.2, 1]}},
    {"op": "add_node", "kind": "output.screen", "ref": "s", "position": [240, 0]},
    {"op": "connect", "from": {"node": "c", "port": "output"}, "to": {"node": "s", "port": "input"}}
  ]
}
```

On success, the response gives `applied: true` and the created IDs. On error, nothing is applied and each error is listed with its command.
