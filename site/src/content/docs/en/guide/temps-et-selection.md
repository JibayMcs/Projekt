---
title: Time and selection
description: "The Texture Switch to alternate between several images, and the Time Cache to delay or repeat the image."
sidebar:
  order: 14
---

## Texture Switch

The **Texture Switch** node (`texture.switch`) shows only one of its eight inputs (`input_0` to `input_7`), chosen by `index` (0 to 7). `fade` sets the duration of a crossfade, in seconds (0: hard cut).

Since `index` is a parameter like any other, it can be modulated: a channel can change the image to the beat of the music. See [Logic and tempo](../logique-et-tempo/).

## Time Cache

The **Time Cache** node (`texture.time_cache`) keeps the latest frames in graphics memory and gives back a past one.

| Parameter | What it does |
|---|---|
| `frames` | how many frames to keep (2 to 128) |
| `cache_scale` | the size of the kept frames (0.5: half, lighter) |
| `delay` | the delay, in frames |
| `interpolate` | smooths the step between two kept frames |
| `freeze` | freezes the cache: no new frame is kept |

The optional `delay_map` input accepts an image: the brighter a point, the longer its delay. This is **slit-scan**: part of the image lags behind the rest.

The larger `frames` and `cache_scale`, the more graphics memory the cache uses. In 4K, keep them modest.

## Example: an echo on demand

1. Take a source (a **Video**, or a **Noise**).
2. Connect it to a **Time Cache** (`frames` 48, `delay` 10): you get the same image, 10 frames late.
3. Connect the source to `input_0` of a **Texture Switch** and the cache to `input_1`.
4. Change `index` by hand, or modulate it with a channel: the image alternates between live and echo. With `fade` at 0.3, the switch is a crossfade.
