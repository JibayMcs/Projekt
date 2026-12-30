---
title: Depth camera
description: "Use a simulated or recorded depth as a texture and a point cloud. No real sensor is supported."
sidebar:
  order: 33
  hidden: true
---

:::caution[No real sensor]
Projekt supports **no depth camera** (Kinect, RealSense, iPhone or any other) and ships no driver. The node reads a **simulated** scene or a **recording** in the `.pjdepth` format. It helps you prepare a piece; it does not film people live.
:::

## Depth camera (`texture.depth_camera`)

**Source**: *Simulated* (a synthetic scene that follows the timeline) or *Recording* (a `.pjdepth` file, played in a loop).

| Output | Content |
|---|---|
| `output` | the depth in gray levels: `near` black, `far` white |
| `color` | the color picture aligned with the depth |
| `channels` | state, frames per second and optics of the camera |

Settings: **Near**, **Far**, **Invert**, **Fill holes**, **Horizontal mirror**, **Fit**.

## Do something with it

- **Depth points** (`geometry.depth_points`): link `output` to `depth`, `color` to `color` and `channels` to `optics`: you get a 3D point cloud, to send to **Render 3D** or to the [point nodes](../nuages-de-points-et-splats/). The cloud is one or two frames late.
- **Ambient occlusion**: link `output` to `depth` and copy `near`, `far` and the vertical field of view shown on the node.
- **3D relief**: link `output` to `depth` and `color` to `color`, then check **Invert** so that what is near stands out.
