---
title: Included example
description: The example project that ships with Projekt and what it shows.
sidebar:
  order: 9
---

Projekt ships with an example project, `demo.projekt`, in the `examples/v3` folder. Open it from the start screen, or with **File**, **Open…**. Change it as much as you like, and use **Save as…** to keep your versions apart.

## The `demo.projekt` project

It is as simple as it gets, and a good starting point ([First project](../premier-projet/)). Its nodes have French names, given in the project file:

| Node | What it does |
|---|---|
| **Bruit** (noise) | An animated noise texture. |
| **Ondes** (waves) | A WGSL **Shader** that draws circular waves from the center, tinted by the noise. |
| **Mélange** (mix) | Mixes the two images. |
| **Sortie** (output) | Sends the result to the screen or the projector. |

The code of the "Ondes" shader is short: open it with the node's code button to read and change it (see [Write a shader](../shader/)).

To get the image without opening a window:

```
projekt --snapshot examples/v3/demo.projekt demo.png
```

## Going further

The other pages of the guide show step by step how to build your own projects: video, 3D, sound, Ableton Live, feedback, text and shapes. Each setup they describe can be rebuilt with a few nodes, from an empty project or from `demo.projekt`.

## How to use it

1. Open the example and **click each node**: the right panel shows what it controls.
2. Disconnect a node (right-click, **Disconnect all inputs**), then press Ctrl+Z: the picture changes, and you see what the node added.
3. Copy nodes into a project of your own: select them, **Ctrl+C**, then **Ctrl+V** in the other project.
