---
title: Make the picture react to sound
description: The Audio Analysis node, its channels (bass, mids, treble, level, onsets) and smoothing.
sidebar:
  order: 1
---

The **Audio Analysis** node (`audio.analysis`, Channels category) listens to a sound and turns it into numbers that you can connect to any parameter: the size of a shape, a color, the strength of a blur...

## The seven channels

| Channel | What it measures | What to use it for |
| --- | --- | --- |
| `bass` | the energy of the low frequencies | swell, zoom, pulse |
| `mids` | the energy of the mid frequencies | waves, distortions |
| `treble` | the energy of the high frequencies | grain, sparkle |
| `level` | the overall volume | general brightness |
| `bass_attack` | a pulse on each hit in the bass (kick) | flash, zoom jolt |
| `mids_attack` | a pulse on each hit in the mids (snare) | shift, slices |
| `treble_attack` | a pulse on each hit in the treble (hi-hat) | sparkle, aberration |

The band channels (`bass`, `mids`, `treble`) and `level` are continuous: they rise and fall with the music. The `*_attack` channels are **pulses**: they stay close to zero, jump on each hit, then fall back by themselves. They are perfect for jolts.

## Node settings

| Setting | Role |
| --- | --- |
| `gain` | amplifies the result (0 to 8). Useful when the music plays quietly. |
| `smoothing` | softens the movements (0 to 0.99). |
| `device` | what is listened to, see [Choose what Projekt listens to](../choisir-le-son/). |
| `source` | Device (default) or File. |

Gain and smoothing apply to the bands and the level. The onsets keep their pulse shape.

### Setting the smoothing

- **0**: the channel follows the music frame by frame. Very twitchy.
- **Around 0.35**: responsive without jitter. A good starting point for the bass.
- **Around 0.985**: very slow. Ideal to follow the "energy" of a track over its whole length (a slow build-up).

Tip: put **two** Audio Analysis nodes on the same source, a twitchy one for the jolts and a very smooth one for the build-up.

## First try, step by step

1. Add an **Audio Analysis** node to the graph.
2. In its panel, the **Sound to analyze** list is set to `system output`: Projekt listens to what your computer plays.
3. Play some music. The **level meter** in the panel should move.
4. Add a node that produces an image (a color, a shape, a shader) and connect it to a **Screen Output**.
5. On the parameter to animate (the brightness, for example), click the link icon at the end of its row (**Bind to a channel**), then choose the analysis node and the `bass_attack` channel.
6. Set the **Scale** (how big the movement is) and the **Offset** (the resting value). The parameter shows "Modulated" while it is bound; **Unbind** frees it.

The value of the parameter becomes: channel x scale + offset.

## A few ideas

- A flash on each kick: `bass_attack` on the brightness, scale 1.
- A shape that breathes: smoothed `bass` on the size.
- A grain that sparkles: `treble` on the amount of noise.
- A picture that opens up as the track goes on: a second node with `smoothing` at 0.985, `level` channel.

If you want to watch the values live, an assistant connected to the [MCP server](../../ia/) can read them with `get_channels`.

## No sound, no movement

Without music, all the channels are 0. To judge a render "at its peak", temporarily replace the modulation with a fixed value, look at the result, then put the binding back.

If the level meter does not move while music is playing, see [troubleshooting](../choisir-le-son/#the-level-meter-does-not-move).
