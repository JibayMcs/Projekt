<p align="center">
  <img src="docs/readme/banner.png" alt="Projekt: real-time visuals, driven by music" width="100%">
</p>

# Projekt

> **Heads up: Projekt is not stable yet.** It is a personal project under active development,
> built around my current obsession with projection mapping and live visuals. Things change
> quickly, project files may break between versions, some nodes are half-finished, and the
> interface and documentation are in French only for now. Use it, play with it, but don't put
> it in front of a paying audience without testing your show first.

Projekt is a real-time visual creation tool in the spirit of TouchDesigner: you build a graph
of typed nodes (Texture, Channels, Geometry, Value) and watch the result live on one or several
outputs. It is written in native Rust, renders with wgpu, draws its interface with egui and
talks to Ableton Live through its own VST3 plugin, **Projekt Link**.

It can also be driven by an AI agent: an MCP server is built into the application, so an agent
can read the graph, edit it with undoable changes and look at the render.

Website and user guide (French): <https://projekt.jibaymcs.fr>

<p align="center">
  <img src="site/src/assets/showcase/interface-graphe.webp" alt="The Projekt node editor" width="49%">
  <img src="site/src/assets/showcase/rendu-beyond-matter.webp" alt="A render from the BEYOND MATTER project" width="49%">
</p>

## What it does today

- **Node graph editor**: about 150 node types, multi-selection, copy and paste, comments and
  frames, components (sub-graphs) with exposed parameters and a local library.
- **Textures**: shaders (WGSL and GLSL), feedback, blur, displacement, keying, datamosh,
  particles, text, video (ffmpeg), camera input, screen capture and more.
- **Projection mapping**: one window per output, each on its own screen, fullscreen with F11,
  corner pin, lens distortion, projection and layout nodes. Outputs also go to NDI, Spout,
  v4l2loopback, files and WebSocket.
- **3D**: meshes, glTF and OBJ import, instancing, lights, materials, point clouds and gaussian
  splats, with a free-flying camera to frame the scene.
- **Live input**: audio analysis, Ableton Live (transport, notes, levels, macros) through
  Projekt Link, MIDI, OSC, HTTP, WebSocket, keyboard, mouse, gamepads, Leap Motion, hand
  tracking from a camera, DMX output.
- **Scripting**: a Rhai script node for channel logic.
- **AI control**: built-in MCP server on `127.0.0.1:47811`.

## Status

Projekt is versioned `0.x` on purpose. Expect:

- breaking changes in project files and node parameters, sometimes without a migration;
- nodes that work in the cases I tested and fail in others;
- a Windows build that is cross-compiled from Linux and mostly tested under Wine;
- a French-only interface and guide.

Bug reports are welcome, with the project file and the steps to reproduce if possible.
The previous TypeScript/Electron version (v2) is no longer developed; it lives in the git tag
`v2-typescript`.

## Install

Prebuilt Linux (`.tar.gz`) and Windows (`.zip`) builds are attached to each
[GitHub release](https://github.com/JibayMcs/Projekt/releases). On Linux, the archive contains
`install.sh`, a per-user installer (no sudo) that sets up the app in `~/.local/opt/projekt`
with a launcher and a desktop entry. Once installed, Projekt checks for new versions at startup
and can update itself.

## Build from source

Rust stable 1.88 or newer is required (edition 2024).

On Debian or Ubuntu, install the system headers first:

```
sudo apt install pkg-config libpulse-dev libasound2-dev libudev-dev
sudo apt install libavcodec-dev libavformat-dev libavutil-dev libswscale-dev libclang-dev
```

- `libpulse-dev`: required, audio capture from PulseAudio and PipeWire monitors.
- `libasound2-dev`: ALSA, used by `cpal`.
- `libudev-dev`: gamepad detection (`gilrs`).
- `libav*-dev` and `libclang-dev`: video playback through ffmpeg, enabled by default.
  `cargo build --no-default-features` builds without it (see `docs/video-v3.md`).

Then:

```
cargo build --workspace                     # build everything
cargo run -p projekt-app                    # open the editor (restores the last session)
cargo run -p projekt-app -- file.projekt    # open a project
cargo run -p projekt-app -- --info          # print the GPU adapter, then quit
cargo run -p projekt-app -- --snapshot examples/v3/demo.projekt out.png   # headless render
```

`PROJEKT_BACKEND=vulkan|dx12|metal|gl` forces the graphics backend.

The Windows target (`x86_64-pc-windows-gnu`) is built from Linux with
`bash scripts/build-windows.sh`; see `docs/windows-v3.md`.

## Repository layout

| Path | Content |
|---|---|
| `crates/projekt-graph` | Node graph model, no GPU |
| `crates/projekt-engine` | Graph evaluation and wgpu rendering |
| `crates/projekt-app` | The `projekt` binary: editor, outputs, MCP server |
| `crates/projekt-audio`, `projekt-dsp` | Audio capture and analysis |
| `crates/projekt-video` | Video decoding (ffmpeg) |
| `crates/projekt-mcp` | MCP server tools |
| `crates/projekt-link` | Receives Projekt Link OSC, shared Ableton state |
| `crates/projekt-i18n` | Interface strings (French) |
| `plugins/projekt-link` | The Projekt Link VST3 plugin (separate Cargo workspace) |
| `site/` | Website and user guide (Astro) |
| `examples/v3/` | Example projects |
| `docs/` | Developer notes (French) |

Each node type lives in two files and needs no central list: its definition in
`crates/projekt-graph/src/nodes/` and its operator in `crates/projekt-engine/src/operators/`,
both registered automatically with `inventory`. See `docs/ajouter-un-noeud.md`.

## MCP server

Projekt listens on `http://127.0.0.1:47811/mcp` (streamable HTTP). The `.mcp.json` file at the
root of the repository declares it for Claude Code as `projekt-v3`. Disable it with
`projekt --no-mcp` or `PROJEKT_MCP=0`, change the port with `PROJEKT_MCP_PORT`. Tools and
details: `docs/mcp-v3.md`.

## Tests

```
sh scripts/check-rust.sh                    # build and test the workspace, then the plugin
PROJEKT_NO_GPU=1 sh scripts/check-rust.sh   # skip the render tests on a machine without GPU
```

## License

MIT, see `LICENSE`. Bundled third-party components and their licenses are listed in
`THIRD_PARTY.md`.

<p align="center">
  <img src="docs/readme/logo.png" alt="Projekt" width="260">
</p>
