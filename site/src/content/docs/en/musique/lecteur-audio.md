---
title: Audio Player
description: Play an mp3, wav, flac or ogg file with position, BPM and beats, and analyze it.
sidebar:
  order: 4
---

The **Audio Player** node (`audio.player`) plays an mp3, wav, flac or ogg file (one file per node), sends it to an audio output and analyzes it. Unlike Audio Analysis, it knows the **tempo**, the **beats** and the **position**: you can sync to precise moments of the track.

## When to use it

| Need | Node |
| --- | --- |
| Play a file with transport (play, pause, position, BPM, beats) | `audio.player` |
| Analyze what the computer, an external card or a microphone plays | `audio.analysis`, Device source |
| Analyze a file without transport | `audio.analysis`, File source |

## Getting started

1. Add an **Audio Player** node.
2. Set `file` with **Browse…**.
3. Enter the real `tempo` of the track (in BPM): it is used to compute the beats.
4. If the first beat is not at 0 s, set the `offset`.
5. Connect its channels to the parameters to animate, as with [Audio Analysis](../reagir-au-son/).

## Settings

| Setting | Role |
| --- | --- |
| `file` | path relative to the project (or absolute) |
| `playing`, `loop`, `speed` | transport (the pitch follows the speed) |
| `tempo` | BPM of the file (20 to 400) |
| `offset` | time of the first beat, in seconds |
| `signature` | beats per bar (for `bar`) |
| `start` | start position: changing the value seeks to it |
| `volume`, `muted` | output level |
| `device` | audio output (empty: default output) |
| `release` | decay time of `pulse` |

## The channels

**Transport** (same names as `ableton.transport`, so the player can replace it in a graph):

| Channel | Value |
| --- | --- |
| `playing` | 1 while playing |
| `bpm` | tempo multiplied by the speed |
| `beats` | position in beats (quarter notes) |
| `beat` | phase within the beat (0 to 1) |
| `bar` | phase within the bar |
| `pulse` | 1 on each beat, then decays |
| `position` | position in seconds |
| `duration` | length of the file in seconds |

**Analysis**: `bass`, `mids`, `treble`, `level`, `bass_attack`, `mids_attack`, `treble_attack`. When paused, the values fall back.

## Without a sound card

If the output cannot be opened, the node does not crash: an internal clock moves the position forward, the channels stay valid and the node info says "no sound, internal clock". Projekt tries the output again every 5 seconds.

While decoding, or without a file, the channels are 0. An unreadable file puts the node in error.

## Example: a flash on each beat

1. An Audio Player set to your track, `tempo` at 120.
2. Connect the `pulse` channel to the brightness of a node.
3. Set `release` to 0.25 s: the flash fades out in a quarter of a second.

An assistant connected to the [MCP server](../../ia/) can also read the `position` with `get_channels` and move playback with the `transport` tool (`play`, `pause`, `seek`).
