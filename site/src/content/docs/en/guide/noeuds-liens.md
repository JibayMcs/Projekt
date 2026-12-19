---
title: Nodes and links
description: Port types, links, parameters and modulations (value = channel x scale + offset).
sidebar:
  order: 5
---

## The four port types

Every input and output of a node has a type. You can only connect ports of the same type, or types that Projekt knows how to convert (see [Connecting different types](#connecting-different-types)). The colors of the wires guide you.

| Type | What travels | Example nodes |
|---|---|---|
| **Texture** | an image | Noise, Blur, Mix, Shader, Video |
| **Channels** | numbers that move (bass, tempo, position...) | Audio Analysis, LFO, Clock, Ableton Transport |
| **Geometry** | 3D objects | Sphere, 3D Transform, Material |
| **Value** | a single number | LFO |

"(opt.)" next to an input name means it is optional: the node works without it.

## Connect two nodes

1. Click the dot of an output (on the right of a node) and keep the button pressed.
2. Drag to the dot of an input (on the left of another node) and release.
3. To remove a link: right-click the wire, **Disconnect**.

An input accepts only one wire. An output can feed as many as you like.

**Example.** Connect the `output` of a **Noise** node to the `input` of a **Blur** node, then the `output` of **Blur** to the `input` of **Screen Output**: you get blurred noise in fullscreen.

## Connecting different types

Some types convert on their own. When you connect an output to an input of another type, Projekt inserts the matching converter node halfway between the two nodes, and connects both wires. A single Ctrl+Z undoes the whole thing. If the input already had a wire, the converter replaces it.

| Output | Input | Inserted node |
|---|---|---|
| **Texture** | **Channels** | Texture to Channels |
| **Channels** | **Texture** | Channels to Texture |
| **Geometry** | **Texture** | 3D Render (renders the geometry as an image) |

### What is still refused

Other pairs cannot be connected: the wire is refused and a message explains why. Here is what to do instead:

- **Texture to geometry**: connect the texture to the `color` input of a **Material**, which applies it to the geometry.
- **Channels to geometry**: bind the channels to a setting of a geometry node (see [Dropping a Channels wire on a setting](#dropping-a-channels-wire-on-a-setting)), or go through a texture.
- **Geometry to channels**: first render the geometry to a texture with **3D Render**, then convert the texture with **Texture to Channels**.
- **Any other pair** (for example a **Value** to a texture): connect ports of the same type.

### The other converters

These nodes also change the type, but they are not inserted automatically: add them by hand, then connect them.

- **Texture to channels**: **Blob Tracking**, **Optical Flow**, **Pixel Map**, **Hand Tracking** (camera image).
- **Channels to texture**: **Channel Trail**.

### Highlighted ports while dragging

When you drag a wire from an output, the inputs that can receive it stay bright, circled with a thicker line. The others fade. Ports on the same side as the starting point do not change. The highlighting takes converters into account: a **Texture** output lights up **Channels** inputs too.

### Port tooltips

Hover over a port name: the first line gives its name and type. Below, there is one line per converter that gets inserted with this port. On an output: "Dropping on a Channels input inserts Texture to Channels". On an input: "A Texture output dropped here inserts Texture to Channels". A port without a converter only shows its first line.

## Parameters

Click a node: its settings appear in the right panel. A **parameter** is a setting: a slider, a checkbox, a list of choices, a color, some text.

Real examples:

- **Blur**: `radius` (in pixels), `quality`, `directional`, `angle`.
- **Mix**: `factor` (0 for input `a`, 1 for input `b`).
- **Noise**: `scale`, `speed`, `seed`.
- **Threshold**: `threshold`, `softness`, `low_color`, `high_color`.

### Fine-tune a number

You can set a number field in two ways: click in it to type the value, or drag the mouse to change it. For precise adjustment, hold **Shift** while dragging: the change is ten times finer. When the value is not a whole number, the field shows at least three decimals.

## Modulations: make a setting move

A **modulation** (also called a **binding**) connects a parameter to a **channel**. The parameter then follows that channel: the music, an oscillator or time moves it on its own.

The value of the parameter becomes:

```
value = channel x scale + offset
```

- **channel**: the number provided by the source node, on every frame.
- **scale**: the multiplier. It sets the strength of the effect. Use a negative number to invert it.
- **offset**: what gets added afterwards. It is the resting value.
- **Clamp** (optional): a minimum and a maximum, applied last.

### Step by step: a pulsing blur

We want the blur radius to move from 2 to 30 pixels on its own.

1. Add an **LFO** node (`value.lfo`, an oscillator). It has a `shape` (sine, triangle, square, sawtooth), a `frequency` in Hz and an `amplitude`.
2. Click the **Blur** node. In the right panel, click the link icon at the end of the **Radius** row (tooltip **Bind to a channel**).
3. In the menu that opens, choose the source node (your LFO), then its channel.
4. The link icon lights up in green. Click it again: the menu now shows the source, the channel, and the **Scale** and **Offset** settings. If the LFO goes from -1 to 1, a scale of 14 and an offset of 16 give: -1 x 14 + 16 = 2, and 1 x 14 + 16 = 30. The radius swings between 2 and 30.
5. In the same menu, tick **Clamp** to make sure you never go past the limits of the parameter.

To remove the modulation, open that menu and click **Unbind**: the parameter goes back to its base value.

![Parameters panel: a color with two bound components, and the menu of its link icon](../../../../assets/guide/modulations.png)

A modulated parameter shows a green line under its name telling where its value comes from (for example `R <- LFO lent.value`), its link icon stays lit, and the node shows a small green banner. A **color** is bound component by component: the menu of its link icon offers a submenu for **R**, **G**, **B** and **A**.

Right-clicking the link icon opens the MIDI menu (**Learn MIDI**, **Forget MIDI**, see [Playing live](../jouer-en-live/)). Right-clicking elsewhere on a setting row offers **Add to panel**, to place it in a control panel.

### Dropping a Channels wire on a setting

Instead of going through the link icon, you can bind a setting with a wire:

1. Select the node you want to drive: the right panel shows its parameters.
2. Drag from the **Channels** output of a source node (for example an **Audio Analysis**) and drop the wire on a setting in the right panel.
3. If the source has only one channel, the setting is bound right away, with a scale of 1 and an offset of 0. If it has several, a small **Channel to bind** menu opens where you dropped the wire: choose the channel. On a color, a **Component to bind** menu first asks which one to bind (**R**, **G**, **B**, **A** or **All**).

The drop is refused, with a message, if the setting cannot be bound to a channel, if the source is at another level of the project (in a different component than the driven node), or if the source and the node are the same. Then adjust **Scale**, **Offset** and **Clamp** as for any binding.

### Where do channels come from?

All the nodes in the Channels, Ableton or Audio categories:

- **Audio Analysis** (`audio.analysis`): `bass`, `mids`, `treble`, `level`, `bass_attack`, `mids_attack`, `treble_attack`.
- **Ableton Transport** (`ableton.transport`): `playing`, `bpm`, `beats`, `beat`, `bar`, `pulse`.
- **Clock** (`channels.clock`): an adjustable tempo (`tempo`, `numerator`, `denominator`), without Ableton.
- **Constant** (`channels.constant`): fixed values that you name, for example `value = 1`.
- **Smoothing** (`channels.smoothing`): softens a jumpy channel (`rise`, `fall`).

For music, see the [Sound and Ableton](../../musique/) section.

**Example.** To make a flash follow the bass: bind the `factor` parameter of a **Mix** to the `bass` channel of an **Audio Analysis**, with a scale of 0.8 and an offset of 0.

## The size of a node

The body of a node, its preview, has an automatic size. To make it bigger or smaller, drag the handle in the bottom right corner of the node: the preview follows the size you choose. **Double-click** the handle to go back to the automatic size. Each drag is undone in one go with Ctrl+Z.

## Find your way in a big project

- Give your nodes a clear **name** (double-click the title).
- Surround groups of nodes with a colored **frame**, add **notes**.
- Group things that belong together into a **component** (Ctrl+G): "Source", "Effects", "Audio".
- **Ctrl+R** arranges the nodes in columns from left to right.
- Select a group with a **rectangle selection** (hold the right button on the background, drag, release), then group it (Ctrl+G) or frame it.

## What's next

[Write a shader](../shader/), to create your own effect.
