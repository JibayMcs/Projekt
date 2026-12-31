---
title: Projection
description: "Fit a projection onto a surface: four-point corner pin, grid warp, surface editor, drawn mask, edge blend between projectors, mapping mode on the output and the multi-projector assistant."
sidebar:
  order: 15
---

Video mapping means making the image fit the surface it is projected onto: a wall, a tilted screen, a box, a facade. Projekt provides five nodes for this, a mapping mode that works directly on the output window, and an assistant that splits one image over several projectors.

## Choosing the node

| Node | For | What it does |
|---|---|---|
| **Corner Pin** (`texture.corner_pin`) | a flat surface seen at an angle | warps the image in perspective onto a quadrilateral |
| **Grid Warp** (`texture.grid_warp`) | a curved or irregular surface | warps the image with a grid of control points |
| **Drawn Mask** (`texture.mask_shape`) | cutting out an area: window, door, object | masks the image inside an outline drawn by hand |
| **Edge Blend** (`texture.edge_blend`) | the overlap between two projectors | softens one edge of the image so it fades into the neighbour |
| **Surfaces** (`texture.surfaces`) | several areas of one output | a source, a shape and an opacity per surface ([surface editor](#surface-editor)) |

These nodes chain: a source (a **Video**, a **Text**), then one or more of these nodes, then a **Screen Output**. Order matters: the alignment is set on the output of the node, and a node that moves the image placed after it shifts the alignment (see [Mapping mode on the output](#mapping-mode-on-the-output)).

## Corner Pin

Each corner is set by an `(x, y)` position as a fraction of the image: `top_left`, `top_right`, `bottom_right` and `bottom_left`. By default, they sit at the four corners of the image (0,0), (1,0), (1,1) and (0,1): nothing changes. Values can go outside the 0 to 1 range (from -2 to 3) to reach beyond the frame.

| Parameter | What it does |
|---|---|
| `quality` | Fast (1 sample), Medium (4 samples) or High (16 samples): the number of samples per pixel, to smooth the edges. High is the default |
| `mask` | makes everything outside the quadrilateral transparent (on by default) |

Example: fit an image onto a tilted surface.

1. Connect your source to a **Corner Pin**.
2. Connect it to a **Screen Output**, fullscreen on the projector.
3. Adjust the four corners one by one, or in mapping mode, until the image fits the surface. For example, for a trapezoid: `top_left` (0.15, 0.1), `top_right` (0.85, 0.0), `bottom_right` (1.0, 1.0), `bottom_left` (0.0, 0.9).
4. Save: the setting is part of the project.

Corners can be modulated too: a channel can make the image dance on its quadrilateral.

## Grid Warp

The grid is a network of control points that you move to fit a curved surface.

| Parameter | What it does |
|---|---|
| `cols` and `rows` | number of columns and rows of points, from 2 to 17 (3 by default) |
| `points` | the point positions, each between -2 and 3 |
| `interpolation` | **Linear** (default): the warp is linear between the points. **Smooth (bicubic)**: the curve passes through each point and smooths the whole |
| `subdivision` | mesh fineness, from 4 to 64 (16 by default): the finer, the smoother the warp, at the cost of computation |
| `mask` | transparent outside the surface (on by default) |
| `show_grid` | draws the grid over the image, to see it while aligning |

If you change `cols` or `rows` and the number of points no longer matches, the points are resampled and a warning reports it. The simplest way to adjust is in mapping mode: drag the points on the output.

## Drawn Mask

The mask is a closed outline, drawn point by point, that cuts out an area of the image.

| Parameter | What it does |
|---|---|
| `points` | the outline vertices, up to 256 points, each between -1 and 2: the outline can extend beyond the frame |
| `smooth` | from 0 (polygon, sharp corners) to 1 (smooth curve through the points) |
| `feather` | softens the edge, from 0 (sharp edge) to 0.25 |
| `invert` | inverts the area: keeps what is outside the outline |
| `opacity` | mask opacity, from 0 to 1 |

The input is optional:

- **with an image connected**: the output is that image, masked (transparent outside the outline);
- **without an input**: the output is the mask alone, white inside the shape and transparent elsewhere. Useful to see or adjust the shape.

The outline fills by the even-odd rule: where two loops of the outline cross, there is a hole. A mask with fewer than 3 points cuts nothing.

## Edge Blend

When two projectors overlap, the shared edge is twice as bright. Edge Blend makes a soft ramp on each side of the image, so the overlap does not show.

| Parameter | What it does |
|---|---|
| `left`, `right`, `top`, `bottom` | width of the blend on each edge, from 0 to 0.5 (fraction of the image). 0: no blend on that edge |
| `curve` | shape of the ramp, from 0.1 to 4 (1 by default) |
| `gamma` | projector gamma, from 1 to 3 (2.2 by default): the compensation that makes two complementary ramps add up to an even light |
| `black_level` | lifts the blacks of the blend zones, from 0 to 0.2 (0 by default). Only acts inside the blend zones |
| `show_zones` | dims the image and colors the blend zones (red where the weight is 0, green where it is 1), to locate them |

An edge with a blend width of 0 stays sharp.

## Surface editor

The **Surfaces** node (`texture.surfaces`) holds every surface of an output: quads, triangles, ellipses, polygons and grids. Each has its source (inputs 1 to 8), its region in that image, its opacity, its edge feather and its blend mode. The **Channels** input drives the opacity of each surface, by name or by rank.

### Corner Pin, Grid Warp or Surfaces

| Case | Recommended node |
|---|---|
| A single flat surface, the whole image | **Corner Pin**: the most direct, and its corners can be driven by channels |
| A single curved or irregular surface, the whole image | **Grid Warp** |
| Several areas to fill (windows, doors, faces of an object), each with its image | **Surfaces**: one node instead of a Corner Pin, Mask and Composite chain per area |

The **Corner Pin** and **Grid Warp** nodes are unchanged.

### Example: a facade with windows

1. Connect an image or a video to input 1 of a **Surfaces** node, and the node to a **Screen Output** in full screen on the projector.
2. In its settings, **Starting layout**: choose the **Columns**, the **Rows** and the **Spacing**, then **Add 15 quads** (the number follows your settings). **Split the image between them** gives each window its share of the image.
3. Click **Align with the mouse**: the viewer shows all the outlines. Click a surface, then drag its corners onto the real window.
4. In the list of the panel, rename, hide, reorder or search for a surface. The surface chosen in the list is the one of the mapping mode.
5. Set its source, region, opacity, feather and blend under **Chosen surface**.

![Mapping mode on a facade: every surface is outlined, the chosen one shows its points](../../../../assets/guide/surfaces.png)

With a camera, the windows can also be placed directly on a photo of the facade: see [Calibrate with a camera](../calibrage-camera/#placing-the-surfaces-on-the-photo).

### Mapping mode commands on surfaces

| Command | Effect |
|---|---|
| Click | chooses a surface; a second click at the same place takes the one below |
| **Shift** + click or rectangle | several points |
| Drag | moves the chosen points or the surface, snapping to the points and edges of the other surfaces and to the edges and centre of the output |
| **Ctrl** during a gesture | suspends snapping; **S** turns it off or on |
| Right click | actions: duplicate, lock, order, remove, add a point to a polygon |
| **N**, **Ctrl+D**, **Delete** | add a quad, duplicate, remove |
| **Page Up** / **Page Down** | bring forward or send back (with **Shift**: to the very front or back) |
| **L** | lock: the surface can be chosen but no longer moves |
| Arrows | one output pixel (with **Shift**: a tenth) |

The **Surface** button of the mode bar adds a quad, a triangle, an ellipse, a polygon or a grid. A whole gesture is a single undo.

A folded or flattened surface is not drawn and the node says so with a warning, without freezing the rest. A triangle does not correct perspective: use a quad for that.

## Mapping mode on the output

Mapping mode aligns the projection directly on the image, with the mouse and the keyboard, without going through the parameters. The handles are shown either on the output window or on the viewer of the main window.

**Entering the mode**: press **M** in the output window (the handles are shown on that window), or click the **Mapping mode** button of the Viewer tab (the handles are shown on the viewer). The quickest way: select the alignment node and click **Align with the mouse** at the top of its parameters, the viewer opens with the handles of that node. The button is greyed out while the node feeds no **Screen Output**. The mode applies to one output at a time, on only one of these two surfaces: **M** in the output window brings the handles back there.

**On the viewer**, the mode shows the image of the output being aligned (the one already in the mode, otherwise the open output, otherwise the first one), with black bars if its format differs from the panel's. The handles, clicks and keys are the same as on the output window, without opening that window. The keys go to the mode only while no text field has the keyboard; a click outside the image (header, other panels) leaves the handles alone. The **Mapping mode** button leaves the mode.

**In the performance view** (F10), mapping mode is unavailable: the output window keeps showing the image, but neither **M** nor the viewer button opens the mode, a mode already on closes, and the handles, the arrow keys and Ctrl+Z / Ctrl+Y change nothing while the view is active.

**The target**: it is the last selected node if it is one of the alignment nodes upstream of the output (Corner Pin, Grid Warp, Drawn Mask, Edge Blend, Surfaces, and the [Aligned Projector](../calage-3d/)), otherwise the one nearest to the output. **Tab** moves to the next target. A banner at the top of the window (or of the viewer) shows the target.

| Control | Effect |
|---|---|
| Click on a point | selects that point. **Shift**: adds or removes the point from the selection |
| Drag a point | moves the selection. A whole gesture is a single undo step |
| Click on a line | Grid: selects the two ends of the line. Corner Pin and mask: selects the whole outline, which then moves as one |
| Drag a blend edge | adjusts the width of that edge |
| Drag over empty space | rectangle selection. **Shift**: adds to the rectangle |
| Double-click on a mask line | adds a point on that line |
| Right-click on a mask point | removes that point (three points remain at minimum) |
| **Delete** | removes the point under the pointer, otherwise the selection (mask) |
| Arrow keys | moves the selection by one pixel of the output. With **Shift**, a tenth of a pixel. A burst of arrows (key held down, or presses less than 0.6 s apart with nothing else in between) is a single undo step; presses further apart are undone one by one. An arrow that moves nothing (no selection, handle at its limit) adds nothing to the history |
| **G** | shows the test pattern (black background, white lines, frame) in place of the image |
| **Ctrl+Z** / **Ctrl+Y** (or **Ctrl+Shift+Z**) | undo / redo, while the mode is active in this window (in the main window, these shortcuts always work) |
| **Escape** or **M** | leaves the mode. Escape leaves the mode before leaving fullscreen. On the viewer: **Escape** or the **Mapping mode** button |

A few details:

- The handles are drawn on the interface only (output window or viewer). They do not go into the render: NDI, Spout and export do not see them.
- The test pattern changes nothing in the project: it only replaces the image on screen.
- If a node that warps or moves the image (crop, mirror, transform, another alignment node) sits between the target and the output, the banner says so: the alignment will be shifted.

## Multi-projector assistant

For an image too wide for one projector, the assistant splits it over several projectors side by side, with a blend on each overlap.

1. Select a node that produces a texture, then open the **Projection** menu > **Multi-projector assistant…** (the entry is greyed out without a selected texture).
2. Set:
   - **Number of projectors**: from 2 to 8;
   - **Layout**: horizontal or vertical;
   - **Overlap**: from 0 to 0.5 (0.15 by default), the part of a projector image shared with its neighbour;
   - the **screen** of each projector: one of the detected screens, or none.
3. Click **Create**.

In the performance view, the assistant neither opens nor applies.

The assistant inserts, in a single undo step, a **Projectors** component. For each projector N, it creates a chain:

- **Crop N** (`texture.crop`): the part of the image this projector shows;
- **Blend N** (`texture.edge_blend`): the blend on the inner edges, as wide as the overlap;
- **Warp N** (`texture.grid_warp`): a neutral grid, to be warped afterwards;
- **Projector N** (**Screen Output**): on the chosen screen.

The tiles cover the whole image: the first projector starts at 0, the last one ends at 1. The outer edge of the first and last tiles has no blend.

Then align each projector: enter mapping mode on its **Projector N**, and **Tab** moves from its **Warp N** to its **Blend N**. For a blend, the banner warns that the warp after it deforms the image: align the warp first, then check the blend with the test pattern.

## Alignment tips

1. **Start with the test pattern (G)**. It shows the edges, the geometry and the overlap zones without the content. Do it on the real projector, not only on the editor screen.
2. **Geometry first.** Corner Pin sets the general perspective, Grid Warp fixes the fine defects. A rough alignment with few points is often enough.
3. **Quality.** Keep High (16 samples) for the show: it is the default.
4. **Overlap.** Turn on `show_zones` on the blend to see where each projector starts and ends, and adjust the widths until the overlap fades out.
5. **Gamma.** Set `gamma` to your projector's (2.2 by default). It is what makes the light in the overlap even.
6. **Black level.** Raise `black_level` in small steps, by eye, on a black background. It only acts inside the blend zones: the rest of the image is unchanged.
7. **Save** after each alignment session: corners, points, masks and blends are part of the project.
