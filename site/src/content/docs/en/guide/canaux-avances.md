---
title: Advanced channels
description: "Patterns, keyframe curves, channels to texture, spring, delay, limits, switch, merge, fan, keyboard and mouse: create and transform modulation channels."
sidebar:
  order: 16
---

A **channel** is a value that changes over time (the bass of the music, the position of a player, a MIDI fader). A parameter is bound to a channel through modulation. The nodes of the **Channels** category create and transform these values without going through Ableton.

## Create channels

- **Pattern** (`channels.pattern`): an oscillator. `shape`: Sine, Triangle, Square, Ramp, Smooth random or Steps (a list of values in `steps`, for example `0 1 0.5 1`). It runs on project time, project beats (`tempo`), Ableton beats or a channel received as input. `frequency`, `phase_offset`, `min`, `max` set the cycle. Outputs: `value`, `step`, `phase`.
- **Keyframes** (`channels.keyframes`): a curve drawn by keyframes in `keys`, in JSON format `[{"t":0,"v":0,"i":"linear"}, {"t":4,"v":1,"i":"linear"}]` (`t` the time, `v` the value, `i` the interpolation). `source` chooses what moves along the curve: project time, the Ableton transport, or an input channel (for example `position` of an audio player). `unit` counts keyframes in seconds or in beats, `loop` repeats, `offset` shifts. Outputs: `value`, `time`, `progress`.
- **Keyboard** (`channels.keyboard`): one channel per key listed in `keys` (`a s d w space`). Toggle mode (one press changes the state) or Hold mode (1 while the key is down).
- **Mouse** (`channels.mouse`): the position of the pointer on the output window, from 0 to 1 (`x`, `y`), and the state of the buttons (`left`, `right`, `middle`). `invert_y` flips the vertical axis. Keyboard and mouse only respond when the output window or the editor has the focus.

## Transform channels

- **Math** (`channels.math`): applies an operation to each channel of `a` with an operand. Without a `b` input, the operand is the `operand` parameter; with `b`, it comes from the channels of `b`. The `association` parameter chooses which one: **By name** (default, the channel with the same name, else the first channel of `b`), **By position** (the first channel of `a` with the first of `b`, the second with the second, and so on) or **One channel of b for all** (the channel named in `b_channel` multiplies, divides or adds to every channel of `a`; an empty `b_channel`, or one that is not in `b`, gives the first channel of `b`). Output channels keep the names of `a`.
- **Spring** (`channels.spring`): the value follows its target with a damped bounce (`stiffness`, `damping`, `mass`). Great to soften the jolt of a kick.
- **Delay** (`channels.delay`): returns the channels with a delay in seconds or in beats.
- **Limit** (`channels.limit`): Clamp (keeps between `min` and `max`), Loop or Mirror; `step` rounds to steps.
- **Switch** (`channels.switch`): four inputs (`input_0` to `input_3`), `index` chooses which one goes out, with a `fade` in seconds.
- **Merge Channels** (`channels.merge`): gathers the channels of four inputs into a single set; `prefix` avoids duplicate names.
- **Fan** (`channels.fan`): in Split mode, a whole number index becomes `count` channels of 0 or 1 with only one active; Gather mode does the opposite. The channels have the `prefix` prefix.
- **Channels to Texture** (`channels.to_texture`): draws the channels as bars, as a curve or as a scrolling history (`layout`, `display`, `history`, `window`). Handy to see what is going on, or to send values to a shader.

## Table (`channels.table`)

A CSV or TSV table, typed in **Content** or read from a `.csv`, `.tsv` or `.txt` file (read again when it changes), drives channels and supplies texts: lyrics, titles, credits, lists of values.

- **Row** (from 0) chooses the row, through a binding, an expression or the channel input. **Loop** goes back to the start after the last one; **Interpolate between two rows** blends the values.
- A column whose cells are all numbers gives a channel with its name. `row` (the row read) and `rows` (the number of rows) are added.
- Texts are read with `cell` in an [expression](../expressions/): on the **Text** setting of a Text node, `cell("Lyrics", ch("Lyrics", "row"), "text")`, with a Table named `Lyrics`.

Sample content, one text and one strength per row:

```text
text;strength
Good evening;0.2
Here we go;1
```

The separator is detected on the first line. Limits: 10,000 rows, 128 columns, 4 MiB.

## Count, accumulate and hold over time

These nodes measure elapsed time, never the number of frames: they give the same result at 30, 60 or 144 frames per second and in video export. Going back in time resets them.

- **Timer** (`channels.timer`): counts a `duration`, or a series of segments written in `segments` (`2 4 1`, in seconds). `start` starts it, `stop` pauses it, `reset` stops it and goes back to zero, with the buttons or with the `start_channel`, `stop_channel`, `reset_channel` channels of the input. `autostart` starts it right away, `loop` makes it start over. Outputs: `progress` (0 to 1), `time`, `done`, `loops`, `segment`, `segment_progress`.
- **Speed** (`channels.speed`): adds up each channel over time (1 gives a rise of one unit per second). `limit` leaves it free, clamps, loops or mirrors between `min` and `max`; the `reset` button or input goes back to `initial`. Handy for a rotation whose speed is set by a fader.
- **Lag** (`channels.lag`): exponential lag with a `rise` time and a `fall` time, plus a maximum speed in each direction (`max_rise`, `max_fall`, in units per second, 0 for none). Without a speed limit, **Smoothing** (`channels.smoothing`) does the same thing.
- **Hold** (`channels.hold`): copies the channels on each rising edge of the `channel` channel (taken from the `trigger` input, else from the main input) and keeps them until the next one.
- **Wave** (`channels.wave`): Sine, Triangle, Square, Sawtooth or Pulse oscillator, with `frequency`, `phase`, `amplitude`, `offset`, in hertz, at the project tempo or synced to Ableton. What it adds to the LFO and to **Pattern**: changing the frequency or tempo, even through modulation, does not make the phase jump.

## Filter, rename and keep history

- **Select Channels** (`channels.select`): keeps only the channels whose name matches `pattern`, a comma-separated list. `*` stands for any text (`kick_*`), `ch[1-8]` means a range and `^ch3` excludes a channel.
- **Rename Channels** (`channels.rename`): `from` picks the channels to rename. `mode`: **Pattern to new name** (`from` `ch*`, `to` `led*`), **Prefix and suffix**, or **Numbering** starting at `start`, with at least `digits` digits.
- **Channel Trail** (`channels.trail`): keeps the last `window` seconds of each channel, as `samples` instants. The `output` output is an image (one row per channel, the most recent on the right) to read in a shader to draw curves; the `stats` output gives the minimum, maximum and mean of each channel (`name_min`, `name_max`, `name_mean`).

## Example: multiply keyframes by a level

To modulate an animation curve with a sound level, without using a shader:

1. A **Keyframes** node provides the `value` channel (the curve, between 0 and 1).
2. Another node provides the `level` channel (for example the level of an **Audio Analysis**).
3. A **Math** node receives the curve on `a` and the level on `b`. Operation **Multiply**, `association` set to **One channel of b for all**, `b_channel` = `level`.
4. The output has the `value` channel, equal to the curve multiplied by the level at every moment.

## Example: a rotation that follows the position of the audio player

1. An **Audio Player** (`audio.player`) plays `audio/ton.wav` in a loop.
2. Connect it to a **Keyframes** node: `source` "Input channel", `channel` `position`, keyframes `0 -> 0`, `4 s -> 1`, `loop` on. The curve starts again at zero along with the file.
3. On a **3D Transform** node, bind `rotation_y` to the `value` channel of Keyframes, with a scale of 360: the object makes a full turn during the first four seconds, on every loop of the sound.
4. Put a **Spring** between the two for a bouncy motion, or a **Limit** in Loop mode to keep the angle between 0 and 360.

To light up one object at a time, set a **Fan** to `count` 4: bind its `index` to a counter, and only one of the four output channels is 1 at a time, in turn. Attach each one to the opacity or scale of an object.

See also [Logic and tempo](../logique-et-tempo/) and the [Node reference](../../reference/).
