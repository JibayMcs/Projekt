---
title: Camera and HDMI capture card
description: "Show a webcam or an HDMI capture card live with the Camera node: choose the device and mode, fix the colors, handle a disconnection."
sidebar:
  order: 18
---

The **Camera** node (`texture.camera`, Texture category) shows the live picture of a webcam or an HDMI capture card: an Elgato Cam Link, an HDMI to USB box, the output of a game console, a camcorder or another computer. Linux uses V4L2, Windows uses Media Foundation; any UVC device works.

## Settings

| Parameter | Role |
|---|---|
| `device` | The device, picked from a list ("First available camera" by default). A missing name is kept and marked "(unavailable)": the node waits for it to come back. |
| `format` | The requested mode, each part optional: `1920x1080@60 MJPEG`, `1280x720`, `@30`, `NV12`. Empty: the best mode. |
| `active` | Capture is running. When off, the device is released and the last frame stays on screen. |
| `mirror` | Horizontal mirror, for a stage monitor or a webcam facing the artist. |
| `fit` | Fill, Show all or Stretch to the output size. |
| `color_matrix`, `color_range` | Color matrix (BT.601 or BT.709) and range (limited or full). On Automatic, Projekt follows the driver, otherwise BT.601 below 720 lines and BT.709 above. |

If you ask for no size, Projekt takes the largest one among the modes with at least 25 frames per second. A forced format that the device does not offer is an error that lists the available formats.

The `channels` output gives `fps` (frames received per second) and `connected` (1 while capturing, 0 otherwise). Bind `connected` to the opacity of a **Composite** to show a backup screen when the signal drops.

## When the signal disappears

If the camera is unplugged, the node shows "Camera disconnected", keeps the last frame and rendering goes on. It looks for the device every second and resumes by itself when it comes back. With no device at all, the info text of the node lists the ones that are present.

## Example: a camera that drives the picture

1. Add a **Camera** and set `format` to `1280x720@30` to go easy on your computer.
2. Connect it to an **Optical Flow**: movement in front of the lens becomes a displacement map and channels.
3. Connect the `flow` output of the Optical Flow (`encoding` "Normalized coordinates (uv)") to the map of a **Remap** whose input is a title: the text ripples when you move.
4. Send it all to [an NDI, Spout or virtual webcam output](../partage-image/), or [record it](../enregistrer-exporter-video/).

See also [Advanced image](../image-avancee/).
