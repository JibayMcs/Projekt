---
title: 3D alignment of a projector
description: "Find the position and optics of a projector from points of a 3D model of the building, placed with the mouse or clicked on the photo."
sidebar:
  order: 17
  hidden: true
---

If you have a **3D model** of the building or object, Projekt finds where the projector is and how its optics are set: the **3D Render** of the model then lands on the facade. The **Aligned Projector** node (`channels.projector_align`) links to the `camera` input of a 3D Render.

:::caution[Not tried on a real projector]
The computation was checked by simulation (building, projector and camera with known poses). It has not been tried with a real projector on a real facade yet.
:::

## The steps

1. Place the model with its **Transform** nodes in a **3D Render**, connected to the **Screen Output** of the projector in full screen.
2. On the 3D Render, **Align on the facade...**: the Aligned Projector node is created and linked to `camera`.
3. In the model window, click a **vertex** that is easy to recognise on the real facade (a window corner).
4. On the output, in mapping mode (**M** in the output window, or **Align with the mouse** on the node), click the same place on the real facade. Arrows: 1 px, **Shift**: 0.1 px; **F** overlays the wireframe of the model.
5. Repeat until you get a result, and watch the mean error. A point reported as **suspect** contradicts the others: wrong vertex or misplaced cross.

![The model window with the chosen points and the photo of the facade](../../../../assets/guide/calage-3d.png)

## How many points

| To find | Distinct points at least |
|---|---|
| Position and focal length (known lens shift) | 4 |
| Position and lens shift (known focal length) | 5 |
| Everything | 6, at least one outside the plane of the others |

A few more points give a check: without them, a wrong point cannot be spotted.

## Flat facade

A flat facade cannot give both the focal length and the lens shift: tick **Known field of view** (read on the projector data sheet) or **Known lens shift**. Projekt refuses rather than guess, and says why: points in a line, facade seen head-on with a free focal length, two possible projectors, and so on. With all points in one plane, a mirrored image cannot be told from rear projection: check the position shown on the node.

A mean error above the **Accepted mean error** (5 px by default) is shown, but the alignment is declared invalid.

## Markers on the photo

If the project has a [camera measurement](../calibrage-camera/) of this output, **Place on the photo** saves you from clicking on the facade: choose a vertex on the model, then click the same place on the photo. The measurement gives the projector pixel. Both methods mix and correct each other.

A place that is unlit, saturated, contradictory or outside the image is **refused**, with the reason. On the edge of a relief, the measurement drops a band of a few pixels: prefer vertices on flat parts, or place that point with the mouse. Projekt cannot detect that a projector or camera moved since the measurement: the date is shown, measure again if needed.
