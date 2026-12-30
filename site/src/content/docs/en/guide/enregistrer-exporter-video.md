---
title: Record and export video
description: "Record the output live with the Video File Output node, or export a project offline, frame by frame, with the sound of the audio player, to MP4, WebM, ProRes or a PNG sequence."
sidebar:
  order: 20
---

Projekt writes videos in two ways.

| | Live recording | Offline export |
|---|---|---|
| Where | **Video File Output** node (`output.file`) | `projekt --export` or **File > Export video…** |
| Clock | the wall clock, while you play | the project clock, frame by frame |
| Speed | real time (frames may be dropped) | as fast as your computer allows, nothing dropped |
| Sound | the system output (what the computer plays) | the first `audio.player` of the project, rendered offline |
| Result | what happened, surprises included | deterministic: two exports give the same frames |

## Codecs

Each codec tries a list of ffmpeg encoders: the first one that opens wins, hardware encoders first (NVENC on NVIDIA, QSV on Intel, AMF on AMD on Windows, VAAPI on Linux), then free software ones.

| Codec | Container |
|---|---|
| Automatic (`auto`): hardware H.264 if possible | `.mp4` |
| H.264, HEVC, AV1 | `.mp4` |
| VP9 | `.webm` |
| ProRes 422, for editing | `.mov` |
| PNG image sequence | a folder (`frame_000000.png`... and `audio.wav`), without ffmpeg |

The `projekt --codecs` command lists what opens on your computer. Sound is AAC (or Opus for WebM), 48 kHz stereo. The default bitrate is about 12 Mbit/s at 1080p60; the `bitrate` parameter (Mbit/s) sets it.

## Record live

1. Connect your final image to the input of the **Video File Output** node.
2. Set `folder` (relative to the project, `recordings` by default), `name`, `codec`, `fps` and, if needed, `width` and `height` (0: same size as the input). The **Browse…** button next to `folder` picks the folder on your disk.
3. To record the sound played by your computer, set `audio` to "System output".
4. Click **Record** in the panel, or bind `recording` to a channel: a MIDI button, an Ableton note. A second click closes the file.

The file is named `<name>-YYYYMMDD-HHMMSSZ.<extension>` (UTC time). If that name is taken, Projekt adds `-2`, `-3`...: a recording never overwrites a file. The panel shows the duration, the number of frames and how many were **dropped** (late rendering, overloaded encoder).

### Finalizing

When you stop, the panel shows "Finalizing" while the file is being closed; rendering goes on. "Saved" only appears once the file is complete. If it fails, the "Incomplete recording" message gives the file and the reason. Wait for "Saved" before copying or editing the video.

If you quit Projekt while recording, it closes the files and waits for them (10 seconds at most). A file that was not finished in time is reported at the next start.

`.mp4` and `.mov` files are written in fragments: if Projekt stops abruptly, what was already written can still be played. This guarantee does not apply to `.webm`.

## Export offline

From the interface: **File > Export video…** (output file, with **Browse…**, duration, frame rate, size, start or position, codec, bitrate), with a progress bar and a Cancel button. Live rendering goes on during the export, and the exported project is the one that is open, saved or not.

On the command line:

```sh
projekt --export my-clip.projekt clip.mp4 --duration 10 --fps 30 --size 1920x1080
```

Options: `--start <s>` (start in seconds) or `--position <beats>` (start in quarter notes of a simulated Ableton transport), `--bpm`, `--link-slot`, `--warmup` (see [below](#simulate-ableton-and-replay-state)), `--codec`, `--bitrate`.

- **Frame by frame**: frame `k` is computed at time `start + k / fps`, however long the computation takes. So 4K at 60 frames per second works even if the preview can't keep up.
- **Audio players**: all those that have a file run from the first frame, each at the start position of the export.
- **Sound**: the first **Audio Player** of the project that has a file. Its analysis (bass, mids, treble, beats, bars) is computed for the exact time of each frame, and the sound is mixed into the video. Keyframes that follow `position` therefore stay in step with the player, frame by frame.
- **Syncing to beats**: `--position` simulates an Ableton transport that plays from that beat, at the tempo of the scene, so Ableton nodes follow too.
- **Deterministic**: two exports of the same project give the same frames.

### Existing files, cancel and finalization

The export is written to a temporary file or folder next to the destination (`<name>.partial-…`), and put in place only once complete.

- **Video already there**: the window asks before replacing it. The old one stays untouched until the new export is done. On the command line, `--export` replaces it without asking.
- **Folder that already holds a PNG sequence**: from the window, the new sequence goes to a new folder (`<folder>-2`, then `-3`...), announced before you start; the old one is not changed. With `--export`, it goes to the folder you asked for and replaces the images with the same name. If images of an older, longer sequence remain, a warning gives their number.
- **Cancel or failure**: only the temporary output is deleted, existing files do not change. Quitting Projekt also cancels the running export. Closing just the export window does not stop it.
- **Cannot be put in place** (disk, permissions, file open elsewhere): the result is kept and the message gives its path.

## Simulate Ableton and replay state

Without Live, an export or a snapshot (`projekt --snapshot`) can simulate what a session provides. These three options are the same for both, and Claude also has them in the `snapshot_at` tool.

```sh
projekt --snapshot clip.projekt image.png --snapshot-position 244.5 \
        --link-slot 5=stems/LOWs.wav --warmup 8
```

### The tempo: `--bpm`

Without this option, Projekt uses the tempo written in the scene (Audio Player, keyframes, clock, pattern...), and 120 if the scene says nothing or if the nodes disagree.

### Projekt Link slots: `--link-slot`

`--link-slot 5=stems/LOWs.wav` acts as if a **Projekt Link FX** plugin were playing this file on slot 5: audio analysis nodes with the Ableton source and the Ableton level receive the same channels, at the same scales as live. The stem must start at the beginning of the track. Repeat the option for each slot.

You can also give values by hand: a constant, or `[seconds, value]` keys.

```sh
--link-slot '1={"level":0.5,"bass_attack":[[10,0],[10.1,1],[10.4,0]]}'
```

MIDI notes are not simulated.

### Replay state: `--warmup`

Particles, feedback, smoothing and springs depend on previous frames. `--warmup 8` first computes the 8 seconds before, without writing them, so the picture looks the same as in the middle of playback.

- For a snapshot, the warmup is 4 seconds by default when the scene has such nodes (`--warmup 0` to skip it).
- **Changed since 0.9.0**: an existing `--snapshot` command on a scene with state no longer gives the same image, and takes longer, with no option added. To get the old result back, add `--warmup 0`.
- For an export, it is 0 by default.
- It costs one computation of the scene per replayed frame (30 per second for a snapshot): about half a second more for 4 seconds of a 1080p scene with a good graphics card.

## Example: a short export to check

```sh
projekt --export examples/v3/demo.projekt demo.mp4 --duration 2 --fps 30 --size 640x360
ffprobe demo.mp4
```

The file is 2 seconds long, 60 frames at 640 x 360 and 30 frames per second, in H.264. If your project has an Audio Player with a file, the video also has an AAC track, and keyframes that follow the player stay in step with it, frame by frame.

See also [Output and performance](../sortie-performance/) and [Video sharing](../partage-image/).
