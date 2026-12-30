---
title: Advanced image
description: "Tiles, remapping, channel mixing, per-pixel math, driven blur, convolution, optical flow and CRT screen."
sidebar:
  order: 15
---

These nodes of the **Texture** category add to the basic effects. The first four transform the image pixel by pixel, the next two blur or filter it, **Optical Flow** measures the motion in a video and **CRT Screen** makes the image look like a cathode-ray tube.

## Tile (`texture.tile`)

Repeats the image in a grid. `columns` and `rows` set the number of copies (1 to 16), `row_offset` shifts every other row (brick pattern), `rotation` rotates each copy, and `mirror` set to "Alternate" flips every other copy so the edges join seamlessly.

## Remap (`texture.remap`)

Moves each pixel of the `input` image to the coordinates read from the `map` image (red = u, green = v, from 0 to 1); `strength` blends the result with the original. The map can come from an animated gradient, from noise, or from the `flow` output of an **Optical Flow** set to "Normalized coordinates (uv)".

## Channel Mix (`texture.channel_mix`)

Recombines the red, green, blue and alpha channels with a 4 x 4 matrix (`rr`, `rg`, ... `aa`) plus an offset per channel (`offset_r`...). The `preset` parameter gives the usual settings: grayscale, invert, swap red and green, red and blue, green and blue, rotate channels.

## Math (`texture.math`)

Applies an operation to each pixel of `a`: Add, Multiply, Power, Absolute value, Clamp, Gamma, Fractional part, Step, Smoothstep. When the `b` input is connected, it replaces the constant `value`; `low` and `high` are used by Clamp, Step and Smoothstep.

## Luma Blur (`texture.luma_blur`)

Blurs each pixel more where the `map` image is brighter, up to `max_radius` pixels. It works as a depth of field blur: connect the `depth` output of a 3D scene to it, or any grayscale texture.

## Convolution (`texture.convolve`)

Runs a 3 x 3 or 5 x 5 kernel (`size`) over the image. The Emboss, Sharpen, Edges and Blur choices of `preset` fill the grid; "Custom" lets you type the 25 coefficients `k00` to `k44`. `bias` makes the result lighter or darker and `strength` blends it with the original image.

## Optical Flow (`texture.optical_flow`)

Estimates, for each pixel, how far it moved between two successive frames of a video or a camera. Three outputs:

| Output | Content |
|---|---|
| `flow` | the displacement map, in the format chosen by `encoding` (RG map centered on 0.5, **Datamosh** motion input, or uv coordinates) |
| `preview` | a readable image: direction is a hue, speed is a brightness (set by `preview_range`) |
| `channels` | the average motion of the image, usable like any other channels |

`working_resolution` picks half or a quarter of the image size (a quarter is much faster), `levels` and `iterations` set the precision on large motions, `threshold` ignores noise and `smoothing` steadies the result over time.

## CRT Screen (`texture.crt`)

Imitates a CRT television or monitor in one pass: curved tube, slightly soft signal, glow, scanlines, phosphor mask and signal defects. One `input` input, one `output` output. Sizes in pixels are pixels of the output image.

**Style** (`style`) sets the tint, the saturation and the phosphor mask:

| Style | Look |
|---|---|
| Consumer TV (default) | slightly warm colors, slot mask |
| PVM monitor | neutral colors, aperture grille |
| Arcade cabinet | saturated colors, shadow mask |
| Green monochrome | shades of green, no mask |
| Amber monochrome | shades of amber, no mask |

| Parameter | What it does | Default |
|---|---|---|
| **Curvature (0 to 1)** (`curvature`) | bulge of the tube | 0.25 |
| **Corner radius** (`corner_radius`) | rounded black corners, 0 to 0.5 | 0.06 |
| **Scanline intensity** (`scanlines`) | contrast of the lines | 0.4 |
| **Number of lines** (`lines`) | 60 to 2160, at most half the image height | 240 |
| **Lines follow the resolution** (`follow_resolution`) | one line for two pixels, ignoring **Number of lines** | off |
| **Phosphor mask** (`mask`) | From the style, None, Aperture grille, Shadow mask, Slot mask | From the style |
| **Mask intensity** (`mask_strength`) | how visible the mask is | 0.35 |
| **Mask size** (`mask_size`) | 3 to 24 pixels | 3 |
| **Glow** (`glow`) | bright areas bleed out | 0.25 |
| **Horizontal blur (bandwidth)** (`softness`) | 0 to 8 pixels | 1 |
| **RGB convergence error** (`convergence`) | shifts red and blue, -10 to 10 pixels | 1 |
| **Vignetting** (`vignette`) | darkens the edges | 0.35 |
| **Noise (grain)** (`noise`) | animated grain | 0.05 |
| **Flicker** (`flicker`) | brightness variations | 0.1 |
| **Hum bar intensity** (`hum_strength`) | dark band scrolling by | 0.12 |
| **Hum bar speed (screens per second)** (`hum_speed`) | -2 to 2; the sign sets the direction | 0.15 |
| **Interlacing** (`interlace`) | lines alternate from one field to the next | off |
| **Brightness compensation** (`brightness`) | makes up for the light lost to the lines and the mask | 1.35 |
| **Contrast compensation** (`contrast`) | adjusts the contrast | 1.05 |

Judge the lines and the mask at full size: in a small thumbnail, they can create moiré patterns. Put the CRT at the end of the chain, before the **Screen Output**. For a still picture, set `noise`, `flicker` and `hum_strength` to 0 and leave `interlace` off. A complete recipe is in [Point clouds and Gaussian splats](../nuages-de-points-et-splats/).

## Image Grid (`texture.layout`)

Arranges up to 16 images side by side; a new input appears as you connect them. `columns` sets the number of columns (0: a grid close to a square), `margin` and `gap` the spacing in pixels, `background` the background color, and `fit` fills the cell by cropping, shows the whole image or stretches it.

## Lens Distortion (`texture.lens_distort`)

Straightens the image of a wide-angle lens (`mode` **Correct**) or distorts it the other way, for a video projector for instance (**Distort**). `k1`, `k2`, `k3` set the barrel or pincushion curve, `p1` and `p2` the decentering, `center` and `focal` the center and focal length of the lens, and `zoom` reframes the result. These are the coefficients that common camera calibration tools give you.

## Blob Tracking (`channels.blob_track`)

Finds the bright areas of an image (lit hands, a lamp, silhouettes) and follows them. It is in the **Channels** category: its input is an image, its output is channels.

- `threshold`: the brightness from which a pixel counts; `min_size` and `max_size` discard spots that are too small or too large.
- `max_blobs`: up to 32 tracked areas.
- `max_distance` and `persistence`: how far and for how long an area is still recognized as the same one.
- Channels: `count`, then for each area `blob1_active`, `blob1_id`, `blob1_x`, `blob1_y`, `blob1_size`.

The `debug` output shows what the node sees: watch it while you set the threshold. Values arrive one or two frames late.

## Photoshop Layers (`texture.image_layers`)

Reads a `.psd` file and outputs the merged picture, a layer or a group. In **Layer**, leave empty for the merged picture, or write `Group/Layer` (or a name alone). The list of layers is shown on the node. **Crop to content** keeps only the non transparent pixels of the layer. The file is reloaded as soon as you save it in Photoshop or another app.

Example: two nodes on the same file, one with `Background`, the other with `Character`, joined by a **Composite**: you animate the character without touching the background.

- Supported: RGB and grayscale in 8 or 16 bits, groups, masks, clipping masks and the common blend modes.
- Refused with a message: PSB, CMYK, Lab, indexed colors, 32 bits, more than 8192 x 8192 pixels, or a document that would need more than 3 GB of memory.
- Layer effects, adjustment layers and vector masks are ignored; other blend modes (hue, color, vivid light...) are merged as normal. For the merged picture, save with "Maximize compatibility".
- A chosen layer is shown even if it is hidden in the document.

## Antialias (`texture.antialias`)

Smooths jagged edges in one pass (FXAA). Flat areas and transparency do not change. Put it after a Render 3D or thin shapes.

## Example: a video distorted by its own motion

1. Add a **Video** (`texture.video`) and pick a file.
2. Connect it to an **Optical Flow**; connect its `preview` output to a **Tile** set to 3 columns, 2 rows, `mirror` "Alternate".
3. Connect the Tile to the `top` input of a **Composite** (Add mode, `opacity` 0.4) placed over your scene: the video draws colored patterns that follow the motion.
4. To distort instead of overlaying: connect the video to the `input` input of a **Remap** and the `flow` output of the Optical Flow (`encoding` "Normalized coordinates (uv)") to its `map` input, with `strength` around 0.3.
5. Finish with a **Convolution** set to Sharpen (`strength` 0.6) to bring back the edges.

This setup also works over a 3D scene, such as the one in [3D: shapes, text and materials](../3d-formes-texte-materiaux/).

See also [Video, 3D and datamosh](../video-3d-datamosh/) for the Video node, and the [Node reference](../../reference/) for all the parameters.
