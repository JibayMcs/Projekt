---
title: AI depth
description: "Estimate the relative depth of a camera, a video or a picture with a model downloaded on demand, live or offline."
sidebar:
  order: 34
  hidden: true
---

Projekt estimates the depth of an image with a neural network (Depth Anything V2 Small). It is a **relative depth**, not meters: by default, near is black and far is white. It does not replace a depth sensor, and it is not accurate against a real measurement.

## The model is downloaded on demand

It is **not shipped** with Projekt (about 70 to 85 MB with its libraries, depending on the system). The first time, a window lists the files, their size, origin and licence, and nothing is downloaded before you agree. Each file is checked (SHA-256). The computation then works without a network. **Use local files...** installs from a folder, without a network.

![The download agreement window](../../../../assets/guide/profondeur-accord.png)

## Live: the AI Depth node

The **AI Depth** node (`texture.depth_estimate`) takes a texture (camera, video, NDI) and outputs the depth map. **Install the model...** shows in its settings while it is missing.

| Parameter | What it does |
|---|---|
| **Analysis resolution** | 252 px (fast), 378 px (recommended), 518 px (fine and slow) |
| **Temporal smoothing** | less flicker, but trails on fast motion |
| **Invert (near is white)** | turn it on for 3D Relief and Lidar |
| **Highest live rate** | 15 per second by default, 30 at most |
| **Compute with** | graphics card, or processor (much slower) |

The render never waits for the model: it keeps the last depth ready. **Measured rate** (30 December 2026, laptop with an RTX 4070 GPU, 1920x1080 video analysed at 672x378): **11 to 13 depth maps per second**, 56 to 116 ms behind. 60 per second is not possible. Your hardware will give other values; the node shows its own. An export gets one depth map per frame.

## Offline: compute the depth of a file

Under the file of a **Video** or **Image** node, **Compute depth** writes a ProRes `.mov` video of the same duration, or an `.exr` or `.png` picture, then can add the reader. From the command line: `projekt --depth input --output output`.

## Limits

- Linux and Windows on 64-bit x86 processors only. The computation has not been tried on a real Windows.
- On Windows, the libraries need Microsoft's Visual C++ x64 runtime.
