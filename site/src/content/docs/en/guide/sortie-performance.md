---
title: Output and performance
description: Send the image to a screen or a projector, keep an eye on smoothness, and the command line tools.
sidebar:
  order: 8
---

## Send the image to a screen

The **Screen Output** node (`output.screen`) is the way out. Each node of this type has its **own window**. So you can have one output for the projector and another for a monitor screen.

1. Connect the image you want to the `input` of Screen Output.
2. **Output** menu: tick the window of the output. A window opens ("Open all outputs" opens them all).
3. Next to it, choose the **screen**: this is the `screen` parameter of the node. `0` means "the screen where the window is", `1` the first detected screen, `2` the second, and so on.
4. Press **F11** (or tick "Fullscreen" in the menu): the output fills the chosen screen.

**Example for a gig.** Your laptop is screen 1, the projector is screen 2. Set `screen` to 2 on Screen Output, then press F11. The image is on the projector, and the editor stays on your laptop.

Did you plug in the projector after launch? **Output** menu, **Detect screens**.

### Resolution

You set the project resolution in the **Output** menu (1920 x 1080 for a new project). Set it to the resolution of your projector. A lower resolution makes the project lighter.

## Keep an eye on smoothness

For a live show, you need a steady image. Projekt shows you where you stand.

- **The toolbar** shows the **frames per second** (fps) with a dot: green (all good), amber (tight), red (struggling). A bar shows the cost compared with the budget of a frame at 60 fps.
- **The Performance panel**: **View** menu, tick "Performance panel". It gives the GPU time per frame, the output frame rate, and the list of nodes **sorted by cost**. Click a node in the list to select it in the editor.
- **Cost on nodes**: **View** menu, "GPU cost on nodes". Each node shows a small time badge, colored by its share of the budget.

### What to do if it struggles?

1. Open the Performance panel and find the node at the top of the list.
2. Reduce what it costs: a smaller blur `radius`, a lower `quality`, fewer 3D objects, `msaa` set to None.
3. Lower the project resolution (**Output** menu).
4. Switch the node preview mode to "Output only" or "Frozen": only the nodes that feed the output (and pinned previews) are computed, the thumbnails of the other nodes stop moving. In "Frozen", even the thumbnails of the outputs stay still, unless you pin them. It is the lightest mode for a show.
5. For a heavy video (4K), check that hardware decoding is active (see [troubleshooting](../depannage/)).

### Render frame rate

In the toolbar, you can limit the frame rate: `Display sync` (default, one frame per screen refresh), `30`, `60` or `120` frames per second, or `Unlimited`. **Unlimited** mode is for measuring what a frame really costs: don't use it during a show.

## Command line options

You can also start Projekt from a terminal (a command prompt on Windows). Here are the useful options.

| Command | Effect |
|---|---|
| `projekt my-project.projekt` | opens the interface on this project |
| `projekt --version` | shows the version, then quits |
| `projekt --info` | shows the chosen graphics card and engine, then quits |
| `projekt --snapshot project.projekt image.png` | renders the output to a PNG file, without opening a window |
| `projekt --snapshot project.projekt image.png --snapshot-position 300` | same, simulating Ableton stopped at position 300 (in quarter notes); `--bpm`, `--link-slot` and `--warmup` [complete the simulation](../enregistrer-exporter-video/#simulate-ableton-and-replay-state) |
| `projekt --bench project.projekt` | measures, without a window, what the project costs frame by frame (300 frames simulated at 60 fps), then quits; see below |
| `projekt --no-mcp` | does not start the MCP server (only useful if you don't use Claude) |
| `projekt --help` | shows this help |

On Linux, replace `projekt` with `./projekt.sh` in all these commands (the launcher sets up access to the ffmpeg libraries of the archive, see its `README.txt`).

**`--info`** answers, for example, with the name of your graphics card. If you see the integrated card instead of the powerful one, see the [Install](../installer/) page.

**`--snapshot`** is handy to create a project thumbnail, or to check a project without opening it. Example:

```
projekt --snapshot examples/v3/demo.projekt demo.png
```

A node in error (a missing video, for example) is reported in the terminal, and the image is rendered anyway.

**`--bench`** is for comparing two settings, or two versions of Projekt, on the same project. It shows the CPU time per frame (average, 95th percentile, maximum), the GPU time, the most expensive nodes and the number of nodes recomputed per frame. The project is only read. Useful options:

- `--preview-mode all|output|hover|frozen`: measures the load of a preview mode (`all`, every preview animated, the default; `output` or `frozen` for the load of a show);
- `--frames 600`: number of measured frames;
- `--json report.json`: also writes the report to a file, to compare later.

```
projekt --bench my-project.projekt --preview-mode frozen --json report.json
```

On Windows, type `projekt.exe` instead of `projekt`, from the Projekt folder.

### Choose the graphics backend: PROJEKT_BACKEND

Projekt picks the graphics backend on its own. If your computer misbehaves, you can force one with the `PROJEKT_BACKEND` variable. Possible values: `vulkan`, `dx12` (Windows), `metal` (Mac), `gl`.

On Windows (command prompt), in the Projekt folder:

```
set PROJEKT_BACKEND=vulkan
projekt.exe
```

On Linux:

```
PROJEKT_BACKEND=vulkan ./projekt.sh
```

To check that your choice is taken into account, first run `projekt --info` (`./projekt.sh --info` on Linux) the same way: the line it prints gives the backend in use.

## What's next

Open the [included example](../exemples/) to try all this on a real project.
