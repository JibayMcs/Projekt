---
title: Light and glow
description: "The Bloom, Hue / Saturation and Mirror nodes: make the image glow, change its colors, make it symmetrical."
sidebar:
  order: 12
---

Three image nodes that bring any source to life. They take an image as input (`input`) and give one back (`output`).

## Bloom

The **Bloom** node (`texture.bloom`) makes bright areas glow, like the halo around a neon tube.

| Parameter | What it does |
|---|---|
| `threshold` | the brightness from which an area glows |
| `knee` | how soft that threshold is (0: sharp, 1: very gradual) |
| `intensity` | the strength of the glow |
| `radius` | the width of the glow |
| `levels` | the number of blur scales (5 to 7): the more there are, the wider and softer the glow |
| `hue`, `saturation` | hue and saturation of the glow only |

## Hue / Saturation

The **Hue / Saturation** node (`texture.hsv`) shifts the hue (`hue`, from -1 to 1, a full turn), and sets the saturation (`saturation`) and brightness (`value`). With `colorize`, the whole image takes the chosen hue.

## Mirror

The **Mirror** node (`texture.mirror`) has four modes (`mode`): Horizontal, Vertical, Both and Kaleidoscope. In Kaleidoscope mode, `segments` sets the number of slices, `angle` rotates the pattern and `center` moves its center.

## Example: a neon star in a kaleidoscope

1. Add a **Shape** (`texture.shape`) set to Star, with a white outline (`outline_width`), over a dark **Gradient** using a **Composite** node.
2. Connect the result to a **Bloom**: `threshold` 0.6, `intensity` 1.5. The white outline starts to glow.
3. Connect the Bloom to a **Mirror** in Kaleidoscope mode (`segments` 6).
4. Add a **Hue / Saturation** after it, and bind its `hue` to an LFO or a music channel: the colors rotate with the rhythm of the track.
5. Connect it all to the **Screen Output**.
