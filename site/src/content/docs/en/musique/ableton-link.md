---
title: Ableton Live with Projekt Link
description: Install the Projekt Link VST3 plugins, add them in Live and drive the picture with the tempo, notes, macros and track levels.
sidebar:
  order: 5
---

**Projekt Link** connects Ableton Live to Projekt. VST3 plugins on your tracks send notes, automatable macros, the level of each track and the song position to Projekt in real time. Projekt uses them to animate the picture, with a precision that listening to the sound cannot give: you know **which** track, **which** note, and **when**.

:::note
The plugins are VST3 for 64-bit Windows. Projekt and Ableton run on the same computer: the messages stay local, on port 47810.
:::

## The three plugins

The `Projekt Link.vst3` file contains three plugins:

| Plugin | Type | Role |
| --- | --- | --- |
| **Projekt Link Notes** | instrument | receives the MIDI notes of a track and sends them to Projekt (it makes no sound) |
| **Projekt Link FX** | audio effect | lets the sound through unchanged and sends the level of the track, and its analysis (bass, mids, treble, onsets) |
| **Projekt Link Master** | audio effect | put it **only once, on the Master track**: scene, blackout, capture, export |

They all have a **Slot** parameter (1 to 16), 8 automatable macros (`Macro 1` to `Macro 8`) and send the transport position.

## Install

1. Get the **`Projekt Link.vst3`** folder (it ships with the Projekt Windows package).
2. Copy it to `C:\Program Files\Common Files\VST3`.
3. Start Projekt, then Ableton Live.
4. In Live, open **Preferences**, **Plug-Ins** tab, and turn on the **VST3 plug-in folders** (and the VST3 system folder if needed).
5. Click **Rescan**. The plugins appear in Plug-Ins: "Projekt Link Notes" among the instruments, "Projekt Link FX" and "Projekt Link Master" among the effects.

## What a slot is

Each plugin instance has a **Slot**: it is the identity of the track in Projekt. For example, put slot 1 on the kick and slot 2 on the bass. You can name the slots ("Kick", "Bass"...) in the slots window, which opens when you click the Ableton indicator.

The slots window also contains the list of **scenes** (`.projekt` files) that the Master plugin loads by their number. Each scene has a path field and a **Browse…** button that opens the file browser in the project folder: save the project first, because the paths are relative to that folder.

- One slot per track. Use the same slot for the Notes and the FX plugins of a track.
- Two instances on the same slot get their messages mixed up.

## Add the plugins

### Level of a track (FX)

1. On the audio track, drag **Projekt Link FX** into the effect chain.
2. Set its **Slot**.

The sound is not changed. Projekt receives the level of the track and, as long as the **Audio analysis** parameter is on (the default), its analysis by bands: see below.

### Notes of a track (Notes)

Ableton does not send MIDI to VST audio effects. That is why there is an instrument. Two ways to do it:

- **Instrument Rack**: on the MIDI track to follow, put your synth and **Projekt Link Notes** in two parallel chains of an Instrument Rack.
- **Dedicated track**: create a MIDI track with Projekt Link Notes, and set its **MIDI From** input to the track to follow.

### Master

Put **Projekt Link Master** on the Master track, only once. Its parameters can be automated in the arrangement:

| Parameter | Values | Effect |
| --- | --- | --- |
| `Scene` | 0 to 16 | 0 changes nothing, n loads scene n in Projekt |
| `Black` | 0 to 1 | fades the output to black |
| `Capture` | switch | armed: Projekt records while the transport is playing |

The plugin window shows the connection state (green dot when Projekt answers), the current scene, a **Launch Projekt** button, the **Fullscreen projector** toggle and the clip export.

The **Browse…** button of this window points to the Projekt executable (`.exe` file) that **Launch Projekt** starts.

### Macros

Draw the `Macro 1` to `Macro 8` parameters (0 to 1) as automation, or assign them to a MIDI knob. Projekt receives them on the `ableton.macros` node.

## The Ableton nodes in Projekt

Add these nodes (Ableton category) and connect their channels to the parameters to animate.

| Node | Settings | Channels |
| --- | --- | --- |
| `ableton.transport` | `release` (decay time of `pulse`) | `playing`, `bpm`, `beats`, `beat`, `bar`, `pulse` |
| `ableton.level` | `slot` | `rms`, `peak` |
| `ableton.notes` | `slot`, `note`, `mode`, `attack`, `release` | `value`, `velocity`, `note` |
| `ableton.macros` | `slot` | `macro1` to `macro8` |
| `ableton.presence` | `slot` | `presence` (1 if the plugin on the slot answers) |

### ableton.transport

The tempo and the position of the song. `beat` goes from 0 to 1 on each beat, `bar` on each bar, `pulse` is 1 on each beat and then falls back in `release` seconds.

### ableton.level

The level of the track of the chosen slot (you need a Projekt Link FX on that track). `rms` is the average level, `peak` the peak level.

### ableton.notes

| Setting | Effect |
| --- | --- |
| `slot` | the track to follow |
| `note` | the pitch to follow (0 to 127), or -1 for all notes |
| `mode` | **Envelope**: rises during `attack`, holds while the note is held, falls during `release`. **Hit**: jumps to 1 on each note then decays during `release`, even if the note is held. |
| `attack` | rise time in seconds (Envelope mode) |
| `release` | fall time in seconds |

Channels: `value` (the envelope, multiplied by the velocity), `velocity` and `note` (the pitch being played, -1 if none).

## Ableton with ASIO: analyze the sound inside Ableton

With an **ASIO** driver (common with an external sound card), Ableton sends the sound straight to the card, bypassing Windows: an **Audio Analysis** node set to an output of the computer never hears it (see [External sound card](../carte-son-externe/)). The solution: let the **Projekt Link FX** plugin analyze the sound **inside Ableton** and send the result to Projekt. The card driver then no longer matters, and the values are the same as with the other sources (same computation).

1. **Reinstall the plugin**: the analysis needs the version of Projekt Link that ships with this version of Projekt. Run the Projekt Windows installer again and check the **"Plugin VST3 Projekt Link"** box (the installer is in French), then restart Ableton (or rescan the plug-ins).
2. In Ableton, **put Projekt Link FX** on the **Master** track (the whole song) or on a specific track (drums, bass...). It lets the sound through unchanged and analyzes it at the point where it sits.
3. **Choose its slot** (**Slot** parameter, 1 to 16). Keep its **Audio analysis** parameter on (it is by default).
4. In Projekt, on the **Audio Analysis** node, open the **"Sound to analyze"** list and choose, in the **"Ableton (Projekt Link)"** group, the line of your slot ("Ableton, slot 1", with its name if you named it).
5. Start playback: the channels move. The **Smoothing** and **Gain** of the node apply as usual.

:::note
If the node shows "waiting for the Projekt Link FX plugin on slot N", no plugin sends an analysis on this slot: check the slot of the plugin, that it really is Projekt Link FX (not Notes or Master) and that its "Audio analysis" parameter is on. If the message says that the plugin on the slot "sends no analysis", reinstall the plugin (step 1).
:::

When a silent source is waiting for sound while Ableton is connected, the "no sound picked up" alert of the node suggests this source directly.

## Example: a flash on the kick

1. In Ableton, put **Projekt Link Notes** on the MIDI track of the kick (Instrument Rack, or a dedicated track whose MIDI input is the kick), with **Slot 1**.
2. In Projekt, add an **Ableton Notes** node: `slot` 1, `note` -1 (all), `mode` **Hit**, `release` 0.15.
3. Add an image (for example a color node or a shader) connected to a **Screen Output**.
4. On the brightness parameter, the link icon at the end of the row (**Bind to a channel**): Ableton Notes node, `value` channel, scale 1.
5. Start playback in Ableton: the picture flashes on each kick and fades out in 0.15 s.

Variant without the Notes plugin: set an **Ableton Level** node to the slot of the kick and connect `peak` to the brightness.

## Test without Ableton

The project provides a simulator, `projekt-link-sim`, which sends a tempo of 120 BPM, one note per beat on slot 1, the 8 macros, and a level and a band analysis on slot 2. Useful to build a graph before the show.

## Troubleshooting

| Symptom | Likely cause and solution |
| --- | --- |
| The plugins do not appear in Live | Folder not copied to `C:\Program Files\Common Files\VST3`, or VST3 folders not turned on in the preferences. Rescan. |
| Nothing moves in Projekt | Projekt must be running. Check the green dot in the Master window. The messages stay local (port 47810). |
| No notes received | The Notes plugin must receive the MIDI of the track (Instrument Rack or MIDI From), not sit in the chain as an audio effect. |
| A node stays at 0 | The `slot` of the node does not match the one of the plugin. |
| Audio analysis "waiting for the plugin" | No Projekt Link FX with "Audio analysis" on for this slot, or a plugin from an older version: reinstall it (Projekt Link checkbox of the Windows installer). |
| Another port | Set the `PROJEKT_LINK_PORT` variable for both Projekt and Live (before starting Live). |
