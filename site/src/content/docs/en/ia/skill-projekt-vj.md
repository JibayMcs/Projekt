---
title: The projekt-vj skill
description: "A skill that teaches Claude to work with Projekt: method, shaders, audio channels and Ableton."
sidebar:
  order: 4
---

A **skill** is a small guide that Claude reads when it needs it. The **`projekt-vj`** skill teaches it to control Projekt well: in which order to use the tools, how to write a shader, which audio channels exist, how to check with snapshots.

It kicks in as soon as you talk about Projekt, a `.projekt` file, visuals, a music video or VJing.

:::note
The skill is written in French and asks Claude to answer in French. If you prefer English, just tell Claude.
:::

## What it teaches

- **The method**: read before acting (`get_graph`, `describe_node`, `get_channels`), change in batches (`apply_commands`, `set_params`), check (`get_errors` then `snapshot`), undo cleanly (`undo`), save only when asked.
- **The commands** of `apply_commands`: add, connect, adjust, bind a modulation...
- **WGSL shaders**: the `image(uv, t)` function, the `p1` to `p8` parameters, the `c1` and `c2` colors, the `a` and `b` inputs.
- **The channels** of the audio analysis, the audio player and Ableton, including the choice of source (system output, external sound card, file).
- **Feedback** (trails, echoes) and performance.
- **The working style**: say what will change, make one batch, show the snapshot, never delete your nodes without saying so.

## Install the skill in Claude Desktop

1. Find the **`projekt-vj.zip`** archive in the `Claude` folder of the Windows package (the `skills/projekt-vj` folder contains the same skill, unzipped).
2. In Claude Desktop: **Settings, Capabilities** (or "Skills").
3. Choose to upload a skill and select `projekt-vj.zip`.
4. Check that skills are turned on in the settings (code execution must be turned on).

## With Claude Code

Copy the `projekt-vj` folder (the one that contains `SKILL.md`) into the `skills` folder of your Claude Code configuration, or into `.claude/skills` in the folder where you work.

## Give the context of a project

The skill is general. For a specific music video, add a file with explanations: the role of each node, artistic intentions, rules to follow. Write it in a `CLAUDE.md` file next to the project: for example the graph node by node, the parameters of the main shader and the structure of the song.

- **Claude Code** reads this file automatically when you open the folder.
- **Claude Desktop**: create a **Project** and paste the content of the file into its **instructions**.

A good context file contains: what each important node does (with its number), which channels drive which parameters, what must not be touched, and how to check a change.
