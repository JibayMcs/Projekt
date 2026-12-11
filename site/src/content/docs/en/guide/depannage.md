---
title: FAQ and troubleshooting
description: Black screen, video that won't play, no sound analysis, SmartScreen and other common problems.
sidebar:
  order: 10
---

For each problem: what you see, the likely cause, and what to do. Always start by looking at the **notifications** at the bottom right and at the **status bar**: they often tell you what is wrong.

## The picture is black

Check in this order:

1. **Is there a Screen Output node?** Without it, nothing is shown in fullscreen. Add one (Tab, `output`).
2. **Is it connected?** A wire must go from your image to its `input` input.
3. **Is time running?** When paused (Space), the picture stays frozen. Press Space.
4. **Does a node have an error?** A faulty node shows a message. A shader with a mistake keeps its last valid frame, or stays black if it never had one: read the error and fix the line.
5. **Are some values at zero?** A **Mix** `factor` at 0 or an `opacity` at 0 hides the picture. Click the nodes one by one, going back from the output: each node's preview shows where the picture disappears.
6. **Is the graphics engine the problem?** Run `projekt --info` (`./projekt.sh --info` on Linux). If it fails, update your graphics driver, then try another engine with `PROJEKT_BACKEND` (see [Output and performance](../sortie-performance/)).

## The video won't play

- **Is the path right?** `file` is relative to the project folder. If you moved the project without the video, the node reports that the file was not found. Put the video next to the `.projekt` file, or drop it into the editor again.
- **The format**: H.264 (mp4) almost always works. Rare formats may fail.
- **Try software decoding.** In the **Video** node, set `acceleration` to "Software": the processor decodes instead of the graphics card. It is heavier but safer.
- **Choppy 4K video**: 4K video is demanding. Keep `acceleration` on "Auto" to use the graphics card, or use a 1080p version.
- **On Windows**, the Projekt folder must contain the video DLLs (`avcodec`, `avformat`...), next to `projekt.exe`. If you only copied `projekt.exe`, copy the whole archive again.
- **On Linux**, video goes through ffmpeg, which must be installed.

## No sound analysis (audio values stay at zero)

The **Audio Analysis** node listens to the **sound played by your computer** (the "system output"). It does not read or play anything itself.

1. **Is any sound playing?** Start a track in a media player. The values should move.
2. **Is the node listening to the right place?** In the node's panel, the "Sound to analyze" list (`device` parameter) must be set to "system output" or to the output that plays the sound.
3. **Is the gain at zero?** The `gain` parameter must be above 0 (1 by default).
4. **External sound card (USB interface, dedicated output).** If the music goes out through an external card and Windows keeps something else as the default output, "system output" does not hear it. In the "Sound to analyze" list, choose **"output: <card name>"**. The full steps are in the [Sound and Ableton](../../musique/) section.
5. **No separate player?** An **Audio Analysis** node can also analyze a file: set `source` to "File" and pick the file. Turn on `muted` if you don't want to hear it.

6. **Ableton on an ASIO driver?** Sound sent to the card through an ASIO driver bypasses the Windows mixer: loopback does not see it. Listen to an input of the card connected to an output with a cable, or use the Ableton source (Projekt Link), available since version 0.5.0. Details in [External sound card](../../musique/carte-son-externe/).

If the card was unplugged, its name shows "(unavailable)": plug it back in and select it again in the list.

## Send a log

When you ask for help with a sound problem (or any other), attach the Projekt log: **Help** menu, **Open log** (`projekt.log` file), or **Copy audio diagnostics** to paste the audio part into a message. It contains no project content and no keys, and the user name in paths is hidden. Details in [External sound card](../../musique/carte-son-externe/).

## Windows: "Windows protected your PC" (SmartScreen)

Windows does not know the program yet. Click **More info**, then **Run anyway**. Details on the [Install Projekt](../installer/) page.

## The project is slow

See [Output and performance](../sortie-performance/): the Performance panel shows the most expensive node. The usual suspects are a large blur, 3D with many objects, a 4K video, or a project resolution that is too high.

## Fullscreen is on the wrong screen

In the **Output** menu, choose the screen of each Screen Output node (`screen` parameter). If the screen is not in the list, click **Detect screens**.

## I made a mistake

**Ctrl+Z**, as many times as needed. The **Edit** menu also has Undo and Redo.

## A project won't open or a node is "unknown"

The project may come from a newer version of Projekt. Update Projekt (see [Install Projekt](../installer/)).

## Where to ask for help?

Press **F1** in Projekt for the list of shortcuts. For everything else, the [Contribute](../../developpeurs/) section explains how to report a problem.
