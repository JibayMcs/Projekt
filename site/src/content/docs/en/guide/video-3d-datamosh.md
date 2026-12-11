---
title: Video, 3D scene, feedback and datamosh
description: Use the Video, 3D Render, Feedback and Datamosh nodes.
sidebar:
  order: 7
---

This page explains how to use four big effects. You don't need to understand how they are built.

## Video

The **Video** node (`texture.video`) plays a video file and gives it as an image.

1. Drop a video file (mp4, mov, mkv, webm...) into the editor: a **Video** node is created. Or add one with Tab and fill in `file`.
2. Connect its `output` to a **Screen Output**.

Useful settings:

| Parameter | What it does |
|---|---|
| `file` | the path of the video, relative to the project |
| `playing` | plays or pauses |
| `loop` | starts again at the end |
| `speed` | from -8 to 8 times normal speed; a negative value plays in reverse |
| `offset` | shifts the start, in seconds (or in bars with the Ableton transport) |
| `time_mode` | "Free", "Synced to the project clock" (the video follows the project time: handy to render an identical image every time) or "Ableton transport" |
| `offset_unit` | with "Ableton transport": `offset` counted in "Seconds" or in "Bars" |
| `fit` | "Fill", "Show all" or "Stretch" |
| `acceleration` | "Auto", "NVDEC (CUDA)", "D3D11VA", "VAAPI" or "Software" |
| `cache_mb` | RAM kept for frames already decoded (256 MB by default, 0 to do without) |

Leave `acceleration` on "Auto": Projekt tries the graphics card, then falls back to the processor if needed. If a video causes trouble, try "Software". If there is an error, the node shows the message and the output stays transparent. See [troubleshooting](../depannage/).

**Example.** A video of clouds in the background, an effect shader on top: Video, into input `a` of a **Shader** node, into the output.

### Play in reverse and rewind

Set `speed` to -1 to play the video in reverse. With `loop` ticked, it jumps back to the end when it reaches the start. Without `loop`, put in `offset` the second to start from: otherwise the video stays on its first frame.

You can also keep `speed` positive and move `offset` backward with [keyframes](../canaux-avances/) for a rewind effect.

Frames already seen stay in memory: a short back and forth costs almost nothing. Raise `cache_mb` for longer rewinds. As a guide: one second of 1920x1080 video at 30 frames per second takes about 93 MB. Each Video node has its own cache, and reverse playback takes a bit more memory (at least 128 MB). This is RAM, not graphics card memory.

A video with widely spaced keyframes is still heavier to play in reverse. If it stutters, re-encode it with one keyframe per second, for example `ffmpeg -i source.mp4 -g 30 output.mp4` for a video at 30 frames per second.

### Follow the Ableton transport

With `time_mode` set to "Ableton transport", the video follows Live's playhead: its position is the song time multiplied by `speed`, plus `offset`. You need [Projekt Link](../../musique/ableton-link/) in the Set.

- When Live stops, the image freezes. It does not move, even if you move the playhead, until playback resumes.
- The song time is computed with the current tempo: if the tempo changes along the way, the video position changes with it.
- With `offset_unit` on "Bars", `offset` is counted in bars of the song: with `loop` unticked, -8 makes the video start at the ninth bar.
- Without Ableton, the video stays on the frame given by `offset`.

## 3D scene

A 3D scene is set up like a theater stage: objects, lights, a camera, and a node that takes the picture.

| Role | Node |
|---|---|
| An object | **Sphere** (`geometry.sphere`), **3D Transform** (`geometry.transform`), **Instances** (`geometry.instances`), **Merge** (`geometry.merge`), or **glTF Import** for a model |
| Its surface | **Material** (`geometry.material`) |
| A light | **Light** (`geometry.light`) |
| The camera | **3D Camera** (`channels.camera3d`) |
| The picture | **3D Render** (`texture.render3d`): outputs an image (Texture) |

**Example: a glowing planet.**

1. Add a **Sphere**, then a **Material** connected to its output.
2. On the Material, set `emission_color` (orange) and `emission_intensity` (for example 2). An emissive surface glows even without light.
3. Connect the `output` of the Material to the `object1` input of a **3D Render**.
4. Connect the `output` of 3D Render to Screen Output.
5. To orbit around it: add a **3D Camera** and connect it to the `camera` input of 3D Render. Move its `azimuth` with a modulation (an LFO or time). To place the camera with the mouse or animate it with keyframes, see [3D camera and framing](../camera-3d-et-cadrage/).

Other useful settings:

- **Material**: `color`, `roughness` (0 glossy, 1 matte). A video connected to the `emission` or `color` input wraps the object.
- **Light**: `type` (Ambient, Directional, Point), `color`, `intensity`, `direction`, `position`.
- **3D Render**: `halo` (glow around bright objects), `fog`, `msaa` (softer edges), `background`. Up to 4 lights; the number of objects is not limited: a new input `object17`, `object18`... appears when the previous ones are taken.

Instances let you show hundreds of copies of an object for almost the price of one. Each copy can have its own position, time offset and value: see [Instances](../3d-formes-texte-materiaux/#instances-every-copy-a-bit-different).

## Feedback

The **Feedback** node (`texture.feedback`) gives the **previous** frame. By mixing it with the current frame, you create trails, echoes, tunnels.

The settings: `persistence` (in seconds, the length of the trails, from 0 to 10), `reset` (clears the history) and `target`.

**Recipe for a trail.**

1. Add a **Composite** node (`texture.composite`): it stacks two images (`bottom` and `top`) with a `mode` (Normal, Add, Screen, Lighten...) and an `opacity`.
2. Put your image into `top`, and send the `output` of Composite to Screen Output.
3. Add a **Feedback**. In its `target` parameter, enter the number of the Composite node: Feedback then gives the image that Composite showed on the previous frame.
4. Connect the `output` of Feedback to the `bottom` input of Composite (going, if you like, through a small shader that darkens the image by 6% on every pass).
5. Set `persistence` to 0.5: movements leave a half-second tail.

For a spinning trail, slip a shader between Feedback and Composite that dims the image and rotates it a little on every pass: a spinning disc then leaves a spiral trace.

## Datamosh

**Datamosh** imitates a glitch of compressed video: the image stops refreshing and shapes "melt" along the motion, like paint. The **Datamosh** node (`texture.datamosh`) produces it.

1. Connect an image (ideally a video with movement) to the `input`.
2. Set `freeze` to 1: the image starts to melt. At 0, it is normal.
3. Adjust `amplification` (for example 4): the higher it is, the faster it melts.

The other settings: `intensity`, `block_size` (8 x 8 or 16 x 16), `blend` (keeps part of the real image), `injection` (small sharp blocks that come back at random), `smoothing`, `motion_quality`.

**To make it react to music**: restart the image on every kick drum hit. Bind `reset` to the `bass_attack` of an **Audio Analysis**: on every kick, the image re-forms, then starts melting again.

Tip: on a video, tick `motion_vectors` in the **Video** node and connect its `motion` output to the `motion` input of Datamosh. The real motion of the video then drives the effect. This only works with software decoding. Without this connection, Projekt guesses the motion itself.

## What's next

[Output and performance](../sortie-performance/).
