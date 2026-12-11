---
title: Projection
description: "Warp the image onto a quadrilateral with the Corner Pin node, to fit a projection onto a surface."
sidebar:
  order: 15
---

The **Corner Pin** node (`texture.corner_pin`) warps the image onto any quadrilateral, in perspective. It is the tool for projection mapping: fit the image onto a wall, a tilted screen, a box.

## The four corners

Each corner is set by an `(x, y)` position as a fraction of the image: `top_left`, `top_right`, `bottom_right` and `bottom_left`. By default, they sit at the four corners of the image (0,0), (1,0), (1,1) and (0,1): nothing changes. Values can go outside the 0 to 1 range (from -2 to 3) to reach beyond the frame.

| Parameter | What it does |
|---|---|
| `quality` | Fast (1 sample), Medium (4 samples) or High (16 samples): the number of samples per pixel, to smooth the edges |
| `mask` | makes everything outside the quadrilateral transparent |

## Example: fit an image onto a tilted surface

1. Connect your source (a **Video** or a **Text**) to a **Corner Pin**.
2. Connect it to **Screen Output**, fullscreen on the projector.
3. Adjust the four corners one by one until the image fits the surface. For example, for a trapezoid: `top_left` (0.15, 0.1), `top_right` (0.85, 0.0), `bottom_right` (1.0, 1.0), `bottom_left` (0.0, 0.9).
4. Save: the setting is part of the project.

Corners can be modulated too: a channel can make the image dance on its quadrilateral.
