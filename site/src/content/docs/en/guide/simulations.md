---
title: Simulations
description: "Smoke and ink with the Fluid node, living patterns with the Reaction-Diffusion node: ports, settings, recipes."
sidebar:
  order: 31
  hidden: true
---

Two texture nodes compute a simulation on the graphics card. Their state builds up from one frame to the next: for exports and `--snapshot`, Projekt warms them up, and the same project gives the same picture from one render to the next.

## Fluid (`texture.fluid`)

Ink and smoke that flow and swirl. With nothing linked, three colored jets turn around: the node is never black.

| Port | Role |
|---|---|
| `emission` | injected color, according to its brightness; it also heats the fluid |
| `velocity` (input) | velocity field that drags the fluid, for example an **Optical Flow** |
| `obstacles` | mask: white is solid |
| `output` | the ink, at the output resolution |
| `velocity` (output) | the velocity field, in the chosen format |

Useful settings: **Simulation resolution** (half resolution by default), **Pressure iterations**, **Vorticity**, **Viscosity**, **Velocity** and **Color dissipation**, **Color injection rate**, **Buoyancy** (heat rises), **Gravity**, **Edges** (Closed, Open, Wrapping) and **Reset**.

**Example: smoke driven by a camera.** Link a **Camera** to an **Optical Flow**, and its `flow` output to the `velocity` input of the Fluid. Choose the same format on both sides, with the vector scale set to per frame at 60 fps in the Optical Flow: your gestures stir the smoke.

The produced velocity field is useful elsewhere: **Displace** format into the Displace node (raise the **Produced velocity field gain** to make it visible), **Datamosh** into the `motion` input of a Datamosh, **uv per second** into particles.

A relay linked to a secondary output shows the main output: to see the field on screen, send it through a picture node (**Levels**, **Shader**...).

At 1920 x 1080 and 60 frames per second, half resolution costs about 3.5 ms per frame on a laptop RTX 4070, full resolution about 12 ms. Below 15 frames per second the simulation slows down.

## Reaction-Diffusion (`texture.reaction_diffusion`)

Living patterns (Gray-Scott model): coral, spots, maze, waves, dividing cells.

| Port | Role |
|---|---|
| `seed` | sows the pattern where the picture is bright |
| `modulation` | red: feed, green: kill; 0.5 changes nothing |
| `output` | two colors, or the raw output for a **Color map** |

The **Preset** chooses the pattern (**Custom** lets you set **Feed** and **Kill**). Changing it transforms the pattern live, without starting over. **Speed** goes from 0 to 4, **Simulation scale** makes the patterns bigger when lowered, **Edges** wraps or closes the grid, **Seed** and **Reset** start again.

**Example: growing text.** Link a **Text** node to `seed` and choose **Coral**: the pattern is born inside the letters and then takes over the picture. A grayscale picture on `modulation` changes the pattern from one area to another.
