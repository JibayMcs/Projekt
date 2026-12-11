---
title: "Video sharing: NDI, Spout, v4l2loopback"
description: "Send the Projekt image to Resolume, OBS, TouchDesigner or a video call, and receive images: NDI nodes, Spout (Windows) and v4l2loopback virtual webcam (Linux)."
sidebar:
  order: 19
---

Projekt exchanges live images with other software in three ways.

| Node | Role | System |
|---|---|---|
| **NDI Out** (`output.ndi`) | sends a texture as an NDI source on the network | Linux, Windows |
| **NDI In** (`texture.ndi`) | receives an NDI source | Linux, Windows |
| **Spout Out** (`output.spout`) | publishes a texture as a Spout sender | Windows |
| **Spout In** (`texture.spout`) | receives a Spout sender from the same computer | Windows |
| **Virtual Webcam Output** (`output.v4l2loopback`) | writes the image to `/dev/videoN` | Linux |

Rendering never waits for sending: the outputs read their texture with a delay and hand the pixels to a dedicated thread. They send every frame, whether displayed or not. Common output settings: `active`, `width` and `height` (0: the size of the input), `fps` (1 to 240). Inputs have `source` (empty: the first one found), `active`, `fit`, and the `fps` and `connected` channels.

## NDI

Projekt does not ship NDI: it loads the NDI runtime if it is installed (NDI 5 or newer). Without it, everything else works and the NDI nodes show "NDI runtime not found". Install [NDI Tools](https://ndi.video/tools/) on Windows, or the SDK or the `libndi` package of your distribution on Linux, then restart Projekt. The `PROJEKT_NDI_LIBRARY` variable can point directly to the library.

- The output publishes the source under the name `name` ("Projekt"). Other computers see it as `MACHINE (Projekt)`. Transparency is sent too.
- The input lists the sources found on the network. A missing source stays selected, marked "(unavailable)", and receiving resumes when it comes back.
- The computers must be on the same network, with mDNS discovery allowed by the firewall (UDP 5353, TCP 5960 and up).

In other software: in **Resolume**, the source appears under Sources > NDI; in **OBS**, the DistroAV plugin adds an "NDI Source"; in **TouchDesigner**, an `NDI In TOP` receives it.

## Spout (Windows)

Spout shares textures between applications on the same computer. Projekt goes through CPU memory: a few milliseconds round trip in 1080p, more in 4K, so it pays to limit `width` and `height`. If the name is already taken, Projekt adds a suffix (`Projekt_2`). On input, only 8-bit formats are read. Resolume, OBS (Spout2 plugin) and TouchDesigner recognize it. On Linux, the nodes exist but tell you so: use NDI.

## Virtual webcam (Linux)

`output.v4l2loopback` turns Projekt into a webcam for OBS, a browser or a video call. First load the kernel module:

```sh
sudo apt install v4l2loopback-dkms
sudo modprobe v4l2loopback devices=1 video_nr=10 card_label=Projekt exclusive_caps=1
```

`video_nr=10` creates `/dev/video10`, `card_label` is the name applications see, and `exclusive_caps=1` is required for Chrome, Firefox and most video call apps. Your account must belong to the `video` group. To load the module at every boot, declare it in `/etc/modules-load.d/` and `/etc/modprobe.d/`. Then set `device` to `/dev/video10` (empty: the first v4l2loopback device). The default size is 1280 x 720 at 30 frames per second.

## Example: Projekt in Resolume and in a video call

1. Connect the output of your scene to an **NDI Out** named "Projekt"; in Resolume, add the NDI source: it is a layer like any other.
2. On the same scene, connect a **Virtual Webcam Output** (Linux): choose "Projekt" as the camera in the video call.
3. The other way round, an **NDI In** brings the output of another program into Projekt, ready for any effect.

See also [Camera and HDMI capture card](../camera-et-carte-hdmi/) and [Output and performance](../sortie-performance/).
