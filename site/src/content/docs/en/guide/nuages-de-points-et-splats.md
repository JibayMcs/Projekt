---
title: "Point clouds and Gaussian splats"
description: "Import scans (PLY, XYZ, LAS, LAZ), Meshroom results and Gaussian splats, animate them with point nodes, lidar sweep and 3D rendering."
sidebar:
  order: 21
---

Projekt can display scans: point clouds from a lidar or from photogrammetry, textured meshes from Meshroom and **Gaussian splat** scenes. They are all **geometries**: you connect them to a **3D Render** (`texture.render3d`), alone or with other objects, and you can cut, color, scatter or reveal them before rendering.

In the tables, the first name is the one shown in the right panel and the name in parentheses is the parameter identifier.

## Import

A file path is relative to the project. In all three import nodes, the file is watched: if it changes on disk, it is read again while Projekt is running.

| You have | Node |
|---|---|
| a `.ply`, `.xyz`, `.pts`, `.txt`, `.csv`, `.las` or `.laz` point cloud | **Import Point Cloud** |
| the `texturedMesh.obj` from Meshroom | **Import OBJ** |
| the Meshroom SfM cloud exported as `.ply` | **Import Point Cloud** |
| `.ply` (3DGS), `.splat` or `.spz` Gaussian splats | **Import Gaussian Splats** |

Each import has an `output` (the geometry) and a `preview` output (a thumbnail, set by **Preview**, Shaded or Wireframe, and by the preview resolution).

### Import Point Cloud (`geometry.import_point_cloud`)

The colors of the file are kept, otherwise intensity is shown in gray. A PLY that contains faces (a photogrammetry mesh) stays a surface. A Gaussian splat PLY is refused, with a message that points to the **Import Gaussian Splats** node.

| Parameter | Role | Default |
|---|---|---|
| **File** (`file`) | the file to read | empty |
| **Center on the bounding box** (`center`) | brings the scan to the origin | on |
| **Normalize size** (`normalize`) | scales the longest side to the wanted size | on |
| **Size** (`size`) | longest side, if normalized | 1 |
| **Up axis of the file** (`up_axis`) | Automatic (Z for LAS and LAZ, Y otherwise), Y up, Z up | Automatic |
| **Maximum points** (`max_points`) | decimates the cloud evenly while reading; 0 keeps everything; a mesh is kept whole | 2,000,000 (8 million at most) |

A text file has one point per line, with fields separated by spaces, commas or semicolons. Without a header line naming the columns, the layout depends on the number of fields: `x y z`, `x y z intensity`, `x y z r g b`, or `x y z intensity r g b` (the PTS format).

The georeferenced coordinates of a LAS or LAZ keep their precision: turn on **Center on the bounding box** and **Normalize size** to bring them in front of the camera.

### Import a Meshroom result

Meshroom produces three kinds of results, each with its own node.

**The textured mesh (OBJ).** Take the `texturedMesh.obj` with its `.mtl` file and its images, and keep them together in the same folder. The **Import OBJ** node (`geometry.import_obj`) reads materials and textures; several textures are packed into a single atlas (8192 px at most).

| Parameter | Role | Default |
|---|---|---|
| **File** (`file`) | the `.obj` file | empty |
| **Center on the origin** (`center`) | brings the model to the origin | on |
| **Normalize size** (`normalize`) | scales the largest dimension to the wanted size | on |
| **Size** (`size`) | largest dimension | 2 |
| **Up axis of the file** (`up_axis`) | Y or Z | Y |
| **Flip V (textures)** (`flip_v`) | change it if the texture appears upside down | on |

**The SfM cloud (PLY).** Export the sparse cloud from Meshroom as PLY, then open it with **Import Point Cloud**. Remove stray points far from the subject with **Crop Points**.

**The Gaussian splats (PLY).** The PLY produced by the Meshroom splatting pipeline opens with **Import Gaussian Splats**.

If a scan comes in lying on its side or upside down, change **Up axis of the file** on import, or add a **3D Transform** after it.

### Import Gaussian Splats (`geometry.import_splats`)

Reads 3DGS PLY files (Meshroom, gsplat, nerfstudio, Postshot), `.splat` and `.spz` (versions 2 and 3), with colors that change with the viewing angle (spherical harmonics).

| Parameter | Role | Default |
|---|---|---|
| **File** (`file`) | `.ply`, `.splat` or `.spz` | empty |
| **Center the scene** (`center`) | brings the scene to the origin, without being pulled away by a few very distant floating points | on |
| **Normalize size** (`normalize`) | scales the longest side to the wanted size | on |
| **Size of the longest side** (`size`) | if normalized | 2 |
| **Up axis of the file** (`up_axis`) | Y up, Z up, Y down (trained scenes: Meshroom, gsplat...), Automatic (detected from the scene) | Automatic |
| **Maximum number of splats** (`max_splats`) | even decimation while reading | 3,000,000 (8 million at most) |
| **Maximum spherical harmonics degree** (`sh_degree`) | 0 to 3; lower means less memory and less detailed reflections | 3 |
| **Splat size multiplier** (`scale_multiplier`) | makes splats bigger or thinner | 1 |
| **Opacity multiplier** (`opacity_multiplier`) | makes the scene more or less dense | 1 |

By default, the scene is normalized (longest side at 2) and its up axis is detected: a scene captured while walking (garden, room, street) is thinner vertically than horizontally, and its sky is brighter than its ground. If the scene stays on its side or upside down, choose the axis by hand.

A 360 degree capture is surrounded by a sky dome: seen from outside, the 3D Render camera only shows this dome. Put the target of 3D Render at the center of the capture and reduce the distance (around 0.1) to end up inside the scene.

## Rendering in the 3D scene

Connect the geometry to an input `object1` to `object16` of **3D Render**. Clouds, splats and meshes live together in the same scene.

- **Point cloud** (vertices without triangles): it is always drawn as points, round and 2 pixels wide. To change that, add a **Material** (`geometry.material`) with **Render mode** set to Points: **Points: diameter (pixels)**, **Points: round shape (otherwise square)** and **Points: falloff with distance**. Points without normals (most scans) are not lit: their color is shown as is.
- **Textured mesh**: a normal surface, lit by the scene.
- **Gaussian splats**: drawn after all the meshes, sorted on the GPU from farthest to nearest. An opaque mesh in front hides them. Fog applies, but **Material** has no effect on them: to recolor them, use **Point Color**.

Two limits to know:

- splats do not write to the `depth` output of 3D Render: ambient occlusion and a depth blur only see the meshes;
- each splat geometry is sorted separately. If two scenes interpenetrate, combine them before rendering with a **Merge** (`geometry.merge`).

To mix a point cloud and a mesh, connect them to two different `object` inputs of 3D Render rather than to a Merge.

The **3D Transform** and **Instances** nodes work on splats as they do on meshes.

## Point nodes

They take a geometry on their `input` and give `output` and `preview`. They act on a point cloud, on the vertices of a mesh or on Gaussian splats (judged by their center). Except for **Point Color**, a mesh comes out as a point cloud: its triangles are removed (**Point Noise** and **Scatter Points** at 0 leave the input as it is, though). For a dense cloud from a mesh, go through **Mesh to Points** first.

### On the graphics card or on the processor

**Point Noise**, **Scatter Points** and **Point Color** (except in Texture projection mode) do not rewrite the points: they add a deformation to the geometry, which **3D Render** computes on the graphics card at render time. You can animate them live on millions of points or splats, for example by driving **Amount** with sound, and you can chain them.

The other nodes that read the points, such as **Crop Points**, **Decimate Points**, **Lidar Sweep**, **Mesh to Points**, **3D Deform** or **Merge**, need the final positions and colors. Placed after a noise, a scatter or a coloring, they make the result be computed on the processor at that point, every time it changes: with an animation, that is every frame.

**To keep things fast, put noise, scatter and coloring last in the chain**, just before rendering:

**Import** → **Crop** / **Decimate** / **Lidar Sweep** → **Point Noise** → **Scatter Points** → **Point Color** → **Material** → **3D Render**

**3D Transform**, **Instances**, **Material** and **Shader Material** do not read the points: they can go after at no cost. Another order is still possible when the effect calls for it (**Scatter Points** before **Lidar Sweep**, for example): if the upstream settings do not move, the computation only happens once.

The result is also computed on the processor in two other cases: a **Material** in Wireframe mode, and more than 16 deformations stacked on the same geometry.

### Decimate Points (`geometry.points_decimate`)

Keeps only some of the points.

| Parameter | Role | Default |
|---|---|---|
| **Mode** (`mode`) | One in N, Target count, Proportion | One in N |
| **Value** (`value`) | N, number of points, or proportion from 0 to 1, depending on the mode | 2 |
| **Random choice (otherwise even)** (`random`) | at random instead of at even steps; raising the value of a Target count or a Proportion only adds points | off |
| **Seed** (`seed`) | for the random choice | 1 |

### Crop Points (`geometry.points_crop`)

Cuts the cloud with a volume.

| Parameter | Role | Default |
|---|---|---|
| **Shape** (`shape`) | Box, Sphere, Vertical cylinder, Half-space / plane | Box |
| **Center (or point on the plane)** (`center`) | position of the volume | 0, 0, 0 |
| **Size** (`size`) | dimensions of the box; Y gives the height of the cylinder | 1, 1, 1 |
| **Radius** (`radius`) | sphere and cylinder | 0.5 |
| **Box rotation** (`rotation`) | in degrees | 0, 0, 0 |
| **Plane normal (kept side)** (`normal`) | direction of the side you keep | 0, 1, 0 |
| **Invert** (`invert`) | keeps the outside | off |
| **Soft edge** (`soft`) | fades the points near the edge | off |
| **Fade width** (`fade_width`) | thickness of this fade | 0.1 |

### Point Noise (`geometry.points_noise`)

Moves the points with an animated 3D noise, computed on the graphics card at render time.

| Parameter | Role | Default |
|---|---|---|
| **Noise type** (`mode`) | Curl (swirls, without clumps) or Value noise | Curl |
| **Amplitude** (`amplitude`) | strength of the displacement; 0 leaves the cloud intact | 0.1 |
| **Frequency** (`frequency`) | fineness of the pattern | 1.5 |
| **Speed** (`speed`) | speed of the animation | 0.5 |
| **Seed** (`seed`) | another random draw | 0 |
| **Amount per axis** (`axis_amount`) | strength on X, Y and Z | 1, 1, 1 |
| **Octaves** (`octaves`) | 1 to 4 layers of detail | 1 |

### Scatter Points (`geometry.points_scatter`)

Makes the cloud explode or implode, on the graphics card at render time. The result does not depend on time: **Amount** is what you drive.

| Parameter | Role | Default |
|---|---|---|
| **Amount (0 intact, 1 scattered)** (`amount`) | progress of the explosion | 0 |
| **Distance (negative: implosion)** (`distance`) | travel at amount 1 | 1 |
| **Direction** (`mode`) | Radial from the center, Along an axis, Random | Radial |
| **Center** (`center`) | origin of the explosion | 0, 0, 0 |
| **Axis** (`axis`) | for the Along an axis mode | 0, 1, 0 |
| **Turbulence** (`turbulence`) | wandering during the travel | 0.2 |
| **Turbulence frequency** (`turbulence_scale`) | fineness of this wandering | 1.5 |
| **Start time spread** (`delay`) | the points do not all leave at the same time | 0.3 |
| **Force spread** (`spread`) | they do not all go as far | 0.5 |
| **Seed** (`seed`) | another random draw | 1 |
| **Gravity (fall)** (`gravity`) | height fallen at amount 1 | 0 |
| **Shrink splats** (`shrink`) | splats get smaller as they leave | 0 |
| **Fade out** (`fade`) | points fade away as they leave | 0 |

### Wave on points (`geometry.deform`, Wave mode)

The **Wave** mode of `geometry.deform` moves points in a direction, following an animated wave computed on the graphics card at render time. There are two shapes:

- **Radial**: rings spread from a center, and each point moves along its radius (or the direction you give).
- **Plane**: a sine along a propagation axis.

The result is a point cloud: a mesh in Wave mode comes out as its vertices, as with point noise. The noise, twist, bend and inflate parameters only apply to the **Noise, twist, bend, inflate** mode (the default), which keeps the triangles.

| Parameter | Role | Default |
|---|---|---|
| **Mode** (`mode`) | Noise, twist, bend, inflate, or Wave | Noise, twist, bend, inflate |
| **Wave shape** (`wave_shape`) | Radial or Plane | Radial |
| **Center** (`center`) | origin of the rings, and of the phase for the Plane shape | 0, 0, 0 |
| **Propagation axis** (`axis`) | for the Plane shape | 0, 1, 0 |
| **Displacement direction** (`direction`) | a vector; zero: radial (Radial shape) or along the axis (Plane shape) | zero |
| **Wavelength** (`wavelength`) | distance between two crests | 1 |
| **Phase** (`phase`) | offset of the wave, in degrees | 0 |
| **Propagation speed** (`speed`) | in units per second | 1 |
| **Amplitude** (`amplitude`) | displacement at the crests; 0 leaves the cloud intact | 0.2 |
| **Falloff with distance** (`attenuation`) | loss of amplitude per unit of distance from the center; 0: none | 0 |
| **Pulse** (`impulse`) | a single ring instead of a series of waves | off |
| **Ring width** (`ring_width`) | total width of the ring, in Pulse mode | 1 |

For a single ring that starts from the center of an object and dies out with distance, use the Radial shape, **Pulse**, a positive **Propagation speed** and a non-zero **Falloff with distance**. To animate continuously, bind **Phase** or **Propagation speed** to a channel (an oscillator, a curve, sound).

### Point Color (`geometry.points_color`)

Recolors a cloud, the vertices of a mesh (triangles are kept) or splats. An optional `texture` input is used for projection. The Height, Distance to a point, Along an axis and Solid color modes are computed on the graphics card at render time; the Texture projection mode is still computed on the processor (and makes the deformations placed before it be computed there too).

| Parameter | Role | Default |
|---|---|---|
| **Mode** (`mode`) | Height, Distance to a point, Along an axis, Solid color, Texture projection | Height |
| **Number of gradient colors** (`count`) | 2 to 4 | 3 |
| **Color 1** to **Color 4** (`color_1` to `color_4`) | the colors of the gradient | blue, red, green, yellow |
| **Position 1** to **Position 4** (`position_1` to `position_4`) | their place from 0 to 1 | 0, 1, 0.5, 0.75 |
| **Solid color** (`color`) | for the Solid color mode | white |
| **Point (distance)** (`point`) | for the Distance to a point mode | 0, 0, 0 |
| **Axis direction** (`direction`) | for the Along an axis mode | 1, 0, 0 |
| **Texture projection axis** (`projection_axis`) | X, Y or Z | Z |
| **Automatic range** (`auto_range`) | the gradient covers the whole cloud | on |
| **Minimum (manual range)** and **Maximum (manual range)** (`range_min`, `range_max`) | if the range is not automatic | 0 and 1 |
| **Blend with the original color** (`blend`) | Replace, Multiply, Add | Replace |
| **Amount** (`mix`) | mix with the original | 1 |
| **Opacity (multiplies the alpha of the points)** (`alpha`) | transparency | 1 |
| **Splats: remove view-dependent reflections** (`clear_view_dependent`) | the new color stays the same from every angle | on |

The **Automatic range** is measured on the points as they are before the noises and scatters placed upstream: the gradient does not shift while they animate.

Texture projection lags one or two frames behind. On a large animated cloud, it is expensive: prefer a gradient.

### Mesh to Points (`geometry.mesh_to_points`)

Samples the surface of a mesh evenly into a colored cloud (from its texture, otherwise its vertex colors, otherwise the instance color). A point cloud goes through unchanged; splats become colored points placed at their centers.

| Parameter | Role | Default |
|---|---|---|
| **Number of points (on the surface)** (`count`) | density of the cloud | 200,000 (8 million at most) |
| **Seed** (`seed`) | another random draw; raising the number only adds points | 1 |
| **Scatter off the surface** (`jitter`) | thickness along the normal | 0 |

### Lidar Sweep (`geometry.points_sweep`)

A sweeping front reveals the points: they appear as it passes, stay for a while, then fade away. Hidden points are removed.

| Parameter | Role | Default |
|---|---|---|
| **Front shape** (`shape`) | Plane along an axis, Sphere from a center, Rotation around an axis | Plane |
| **Axis (plane, rotation)** (`axis`) | X, Y or Z | Y |
| **Center (sphere, rotation)** (`center`) | origin of the front | 0, 0, 0 |
| **Speed (passes per second, 0 = manual position)** (`speed`) | speed of the sweep | 0.25 |
| **Position (if speed is zero)** (`position`) | place of the front from 0 to 1, by hand or from a channel | 0.5 |
| **Repeat** (`loop_mode`) | Loop or Back and forth | Loop |
| **Persistence** (`persistence`) | how long a point stays, in seconds | 1 |
| **Fade duration** (`fade`) | then how long it takes to fade, in seconds | 1 |
| **Head width (share of the path)** (`head_width`) | colored band behind the front | 0.03 |
| **Head color** (`head_color`) | color of this band | light turquoise |
| **Measurement noise** (`noise`) | random jitter of the points | 0 |

## Points to texture (`geometry.points_to_texture`)

Writes the points of a geometry (vertices then splats) into two pictures, one pixel per point, row by row: `output` holds the positions (alpha 1 where the pixel holds a point), `colors` the colors, and `channels` the number of points, the overflow, the size and the bounding box. This is how you read a cloud in a [shader or a Compute](../shader/). The pictures are 16-bit floats: normalized positions are more precise than raw ones. To process the points one by one downstream, give both nodes the same resolution and turn off **Automatic size**.

## Recipes

Modulations work as everywhere else: the link icon at the end of the parameter row (**Bind to a channel**), then **Scale**, **Offset** and **Clamp** (see [Nodes and links](../noeuds-liens/)).

### A splat scan that disintegrates to the music

1. **Import Gaussian Splats**: your file, **Normalize size** on, size 2.
2. **Crop Points**: Sphere, radius fitted to the subject, **Soft edge**, to remove the surroundings.
3. **Scatter Points**: **Distance** 1.5, **Turbulence** 0.4, **Gravity (fall)** 0.3, **Shrink splats** 0.6, **Fade out** 0.7.
4. **3D Render**: the scatter on `object1`, `distance` around 4, a dark background.
5. An **Audio Analysis** (`audio.analysis`) followed by a **Smoothing** (`channels.smoothing`, `rise` 0.02, `fall` 0.4).
6. Bind **Amount** (`amount`) to the `bass` channel of the Smoothing: scale 1, offset 0, **Clamp** between 0 and 1. Raise the scale if the scan moves too little.
7. For a constant shiver, add a **Point Noise** before the scatter and bind its **Amplitude** to the `mids` channel, with a small scale (0.1).

Since the scatter only depends on the amount, the scan re-forms exactly as soon as the sound drops.

### A lidar sweep over a photogrammetry scan

1. **Import OBJ**: the `texturedMesh.obj` from Meshroom.
2. **Mesh to Points**: 600,000 points, **Scatter off the surface** 0.002.
3. **Lidar Sweep**: Plane along an axis, Y axis, speed 0.2, **Repeat** Back and forth, **Persistence** 1.5, **Fade duration** 2, head width 0.04, **Measurement noise** 0.003.
4. **3D Render**, with a slowly turning camera (`rotation`, in degrees per second).
5. A **Bloom** (`texture.bloom`) on the output makes the head of the sweep glow.

Variation: the **Rotation around an axis** shape for a rotating beam. With the speed at 0, bind **Position (if speed is zero)** to a channel to move the front at the pace you like. Add a **Point Color** in Height mode before the sweep for the look of a lidar survey.

### The retro screen

1. Start from the `output` of any scene, for example the sweep above.
2. Connect it to a **CRT Screen** (`texture.crt`): **Style** Consumer TV, curvature 0.25, scanline intensity 0.5, **RGB convergence error** 1.5.
3. For a vintage terminal: **Style** Green monochrome, **Glow** 0.5.
4. Put the CRT last, just before the output, so that lines and mask stay sharp.

All its settings are described in [Advanced image](../image-avancee/#crt-screen-texturecrt).

## Performance

- **Limit on import.** **Maximum points** and **Maximum number of splats** are the most effective settings. Start low (500,000), then go up.
- **Deform last.** **Point Noise**, **Scatter Points** and **Point Color** (except texture) run on the graphics card: put them after the nodes that compute on the processor, just before rendering (see [On the graphics card or on the processor](#on-the-graphics-card-or-on-the-processor)).
- **Decimate early.** **Lidar Sweep** recomputes the points on the processor every frame while it moves, and the graphics card draws faster when there are fewer points. Put **Crop Points** and **Decimate Points** right after the import.
- **A still scene costs less.** Splats are only sorted again when the camera, the scene, their deformations or the image size change.
- **Graphics memory.** A splat geometry is limited by the graphics card, often around 4 million. If Projekt reports too many splats for this GPU, lower **Maximum number of splats**.
- **Make splats lighter.** A **Maximum spherical harmonics degree** of 0 or 1 greatly reduces the memory used by a scene.
- **Instances.** Every copy of splats counts in the sort: ten copies cost as much as a cloud ten times bigger.
- **Mesh to Points.** Set **Number of points** as low as you can: the point size of a **Material** often makes up for a less dense cloud.

The info line of **3D Render** shows the number of splats drawn.

See also [3D: shapes, text and materials](../3d-formes-texte-materiaux/), [Advanced image](../image-avancee/) and the [Node reference](../../reference/).
