---
title: What MCP lets you do
description: What Claude can do in Projekt, and why everything can be undone.
sidebar:
  order: 1
---

**MCP** (Model Context Protocol) is a standard that lets an assistant use tools. Projekt provides about twenty of them (see the [list of tools](../outils-mcp/)). The server is **built into the application**: there is no extra program to install, it starts with Projekt.

## What Claude can do

- **Read** your graph: the nodes, their parameters, their links, the errors.
- **Change** the graph: add, connect, adjust, rename, arrange and group nodes.
- **Write shaders** (WGSL or GLSL) and get the compile error, if any.
- **Create a standard 3D scene** in one request.
- **Connect the music**: bind parameters to the channels of the audio analysis or of Ableton, read the values live.
- **Look at the result**: a snapshot of a node or of the output, right now or at a given time.
- **Measure** the GPU cost of each node.
- **Save** or **open** a project, open an example.

## Claude changes the graph in front of you

Claude works on the **graph open in your window**, not on a copy. Its changes show up in the editor on the next frame.

## Everything can be undone

- **Ctrl+Z** in Projekt undoes Claude's last change, like one of your own actions.
- A **batch** of changes (`apply_commands`, `set_params`) is **a single step**: one Ctrl+Z undoes the whole batch.
- An invalid batch is not applied at all: all or nothing.
- Claude can undo **its own** changes with `undo`. It refuses to undo something you did yourself, unless you explicitly ask for it.
- Autosave only writes the session copy: your `.projekt` file is only changed by **Ctrl+S** or if you ask Claude to save.

## Security

The server only listens on your computer (`127.0.0.1`) and refuses requests whose `Host` or `Origin` header is not local. Nothing is open to the network, and there is nothing to set up in the firewall.

## Server settings

| Setting | Effect |
| --- | --- |
| `projekt --no-mcp [project]` | does not start the server for this session |
| `PROJEKT_MCP=0` variable (or `false`, `off`, `no`) | does not start the server |
| `PROJEKT_MCP_PORT=5000` variable | listens on another port (47811 by default) |

If the port is already taken (by another instance of Projekt, for example), Projekt does not crash: the status bar shows the port and how to change it, and the editor works normally.
