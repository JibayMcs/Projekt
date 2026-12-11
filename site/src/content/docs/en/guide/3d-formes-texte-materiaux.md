---
title: "3D: shapes, text and materials"
description: "Lines, circles, sweep, extrude, 3D text, wireframe, point or shader materials, depth output and ambient occlusion."
sidebar:
  order: 17
---

The 3D scene (**3D Render** node, `texture.render3d`) is fed with geometry. Version 0.5 adds shape generators, 3D text, new render modes and an occlusion pass.

## Shape generators

They all have an `output` output (the geometry) and a `preview` output (a thumbnail).

- **Line** (`geometry.line`): a series of points (`points`, one `x y z` point per line, `closed` to close it) or a segment from `a` to `b`. `render` chooses Ribbon (width `width`, turned toward `facing`, usually the camera), Tube (`width`, `radial_segments`) or Path only, with no surface, to be used as the path of a Sweep.
- **Circle** (`geometry.circle`): a circle or a regular polygon (`kind`, `sides`), complete or as an arc (`start_angle`, `sweep_angle`). `render`: Filled, Outline (ribbon) or Path only. With `rise`, the arc climbs along Z and becomes a helix: connected to a Sweep, it makes a coil spring.
- **Sweep** (`geometry.sweep`): moves a profile along a path (inputs `path` and `profile`). With no profile connected, it uses a circle of `radius`; otherwise the 2D shape of the input. `scale_start`, `scale_end` and `twist` make the shape grow and twist along the path.
- **Extrude** (`geometry.extrude`): gives thickness (`depth`) to a flat shape connected to `shape`, with a `bevel` and `smooth_angle` for shading.
- **3D Text** (`geometry.text`): text with volume: `text`, `font`, `size`, `depth`, `bevel`, `line_spacing`, `align`. `curve_detail` sets how smooth the letter curves are.

## glTF models: pick a mesh or a material

**glTF Import** (`geometry.import_gltf`) loads a `.gltf` or `.glb` file (`file`, `scale`) and merges the whole scene into a single geometry, with the color and texture of the first part.

To take only one part of it, for example the screen of a monitor, fill in:

- `mesh_filter`: names of meshes (or glTF nodes) to keep;
- `material_filter`: names of materials to keep.

Separate several names with commas; `*` stands for any characters (`Screen*`). Names are case-sensitive, and both filters apply together. The info of the node lists the names available in the file.

The kept part has its own UVs, texture, color and emitted light. For a monitor, place two nodes on the same file (it is only read once):

1. `material_filter` = `ScreenMat`, then a **Material**: connect your video to `emission`, and set `emission_intensity` to 1. The image follows the UVs of the model's screen.
2. `material_filter` = the list of the other materials, straight into the **3D Render**.

With a **Material** on a filtered part, a connected texture replaces the one in the file; with no texture connected, the one in the file stays. Its `emission_intensity` is 0 by default: set it to 1 to keep the glow of the model.

## Materials

The **Material** node (`geometry.material`) gets a `render_mode`:

| Mode | Effect |
|---|---|
| Surface | solid, lit rendering (the previous mode) |
| Wireframe | edges only: `wire_width`, `wire_color`, `wire_edges_only` (sharp edges without the diagonals of the triangles) |
| Points | one point per vertex: `point_size`, `point_round`, `point_attenuation` (distant points get smaller) |

The **Shader Material** (`geometry.shader_material`) lets you write the surface in WGSL. The `code` parameter holds the function `material(s: Surface) -> vec4<f32>`; `p1` to `p8` and `c1`, `c2` can be adjusted and modulated as in the Shader node. `emissive` gives the surface its own light. The `color`, `emission` and `displacement` inputs accept textures, and `tex1` to `tex4` are four more texture inputs, read by the shader.

The shader always sees the same names: `color_tex`, `emission_tex`, `displacement_tex` (empty if their input is not connected), `tex1` to `tex4`, and the function `sample_tex(t, uv)` which returns the color of texture `t` at the surface coordinate `uv`. An input with nothing connected is empty: it returns transparent black.

```wgsl
fn material(s: Surface) -> vec4<f32> {
    // The texture connected to tex1, at the surface position on the object.
    return sample_tex(tex1, s.uv);
}
```

## Instances: every copy a bit different

The **Instances** node (`geometry.instances`) copies a geometry hundreds of times, for almost the cost of one. For a wall of screens or a crowd, it is much lighter than one object per copy.

**Place the copies freely.** Set `layout` to **Points** and connect a geometry to the `points` input (an imported OBJ or point cloud, for example): there is one copy per point. `point_normal` turns each copy along the normal of its point, `point_color` gives it the color of the point.

**Give each copy its own time and value.**

- `time_step` offsets each copy from the previous one, in seconds;
- `value` is a free number, shared by all copies;
- the `times` and `values` inputs receive channels: the first channel goes to the first copy, the second to the second, and so on (they start over if there are not enough);
- with points, `point_value` and `point_time` also read a piece of data from the point (U, V or a color).

**Read them in the material.** In the **Shader Material**, the surface `s` contains `s.instance_index` (the number of the copy, starting at 0), `s.instance_time` (its offset in seconds) and `s.instance_value` (its value).

```wgsl
fn material(s: Surface) -> vec4<f32> {
    // One hue per copy, blinking at its own time.
    let hue = f32(s.instance_index) * 0.13;
    let color = 0.5 + 0.5 * cos(6.283 * (vec3<f32>(hue) + vec3<f32>(0.0, 0.33, 0.67)));
    emissive = color * (0.5 + 0.5 * sin(3.0 * (s.temps + s.instance_time)));
    return vec4<f32>(0.0, 0.0, 0.0, 1.0);
}
```

## Depth and ambient occlusion

The **3D Render** has a second output, `depth`: the distance of each pixel, from 0 (near plane) to 1 (far plane). Use it with **Luma Blur** (depth of field) or with **Ambient Occlusion (SSAO)** (`texture.ssao`):

- inputs `depth` (from the render) and `image` (the `output` output of the same render);
- `near`, `far` and `fov` must be the same as those of the 3D Render;
- `radius` and `intensity` set the shading in hollows and contact areas, `samples` the quality, `blur` the smoothing;
- `show_occlusion` shows the occlusion alone, to help you adjust it.

## Example: a wireframe "P2" in front of a torus, with occlusion

1. A **3D Text** (`text` = `P2`, `depth` 0.45, `bevel` 0.04) into a **3D Transform**, then a **Material** with `render_mode` set to Wireframe, cyan `wire_color`, `wire_width` 2.
2. A **Torus** into a 3D Transform (`position_y` -0.9, `rotation_x` 70, `scale` 1.3).
3. Both into `object1` and `object2` of a **3D Render** (`distance` 5, `elevation` 12).
4. The `output` output into the `image` input of an **Ambient Occlusion (SSAO)**, the `depth` output into its `depth` input (`radius` 0.7, `intensity` 1.6).

The solid torus gets contact shadows; the wireframe text stays crisp.

![A wireframe "P2" in front of a torus, with ambient occlusion](../../../../assets/guide/p2-showcase.png)

See also [Video, 3D and datamosh](../video-3d-datamosh/) and [Advanced image](../image-avancee/).
