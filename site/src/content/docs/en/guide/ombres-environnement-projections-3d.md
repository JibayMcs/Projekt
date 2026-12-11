---
title: Shadows, environment and 3D projections
description: "Spotlights and cast shadows, lighting from an HDR image and sky, metallic materials, 360, fisheye and cubemap rendering for domes and VR."
sidebar:
  order: 27
  hidden: true
---

This page adds to [3D: shapes, text and materials](../3d-formes-texte-materiaux/). Everything is set on the **Light**, **Material** and **3D Render** (`texture.render3d`) nodes.

## Spotlights and cast shadows

The **Light** node has a new `type`, **Spotlight**: a cone of light placed at `position` and pointed toward `direction`. `spot_angle` sets its opening and `spot_blend` softens its edge (0: sharp).

For shadows, tick `cast_shadows` on a **directional** light or a **spotlight** (ambient and point lights have none).

| Light setting | Effect |
|---|---|
| `shadow_resolution` | shadow detail: 512, 1024, 2048 or 4096 |
| `shadow_softness` | softens the edge (0: sharp) |
| `shadow_bias` | raise it if dark stripes appear, lower it if the shadow detaches from the object |

Each **Material** chooses whether its object casts a shadow (`cast_shadows`) and whether it receives them (`receive_shadows`).

If the shadow of a directional light lacks detail, untick `cast_shadows` on the large floor: it still receives shadows, and the detail goes to the objects. Gaussian splats neither cast nor receive shadows.

## Environment lighting and sky

Connect a 360 panoramic (equirectangular) image to the `environment` input of **3D Render**: it lights the objects and is reflected on them. An `.hdr` or `.exr` file loaded by the **Image** node gives the richest result, but any texture of the project works, even an animated one.

| 3D Render setting | Effect |
|---|---|
| `environment_intensity` | strength of the light from the environment |
| `environment_rotation` | turns the environment around the vertical axis |
| `environment_background` | shows the environment as the background (sky), otherwise the background color |

With an environment, the default lighting goes away; your lights add to it.

On the **Material**, `metallic` (0 to 1) turns the surface into metal. With low roughness, it reflects the sky like chrome.

## 360 projections: domes and VR

The `projection` setting of **3D Render** films the scene in every direction from the camera.

| `projection` | Resulting image |
|---|---|
| **Perspective** | the usual camera |
| **Equirectangular 360** | full panorama, render it in 2:1 (for example 4096 x 2048) |
| **Fisheye (dome)** | a disc for a dome, `fisheye_angle` from 180 to 360° |
| **Cross cubemap** | the six faces of a cube, in a 4 x 3 grid |

The three 360 modes cost about six renders: keep an eye on [performance](../sortie-performance/).

## Convert a 360 image

The **360 Projection** node (`texture.projection`) converts an existing image, for example a 360 video. Choose the projection of the input (`source`) and of the output (`projection`), then aim the view with `yaw` (right), `pitch` (up) and `roll`.

- 360 video on a normal screen: `source` Equirectangular, `projection` Perspective, `fov` around 70.
- 360 video in a dome: `source` Equirectangular, `projection` Fisheye.
