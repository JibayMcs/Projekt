---
title: Logic and tempo
description: "The Envelope, Counter, Logic, Tempo and Texture to Channels nodes, to build control signals."
sidebar:
  order: 16
---

These nodes turn channels into other channels: you put them between the source (music, MIDI, image) and the parameter you want to animate.

## Envelope

**Envelope** (`channels.envelope`) is an ADSR triggered when the `channel` channel goes above `threshold`. It rises in `attack` seconds, falls in `decay` to the `sustain` level (held as long as the channel stays above the threshold), then fades out in `release`. Channels: `envelope`, `slope` and `integral` (its running total, limited by `bound`).

## Counter

**Counter** (`channels.counter`) counts the rising edges of `channel` (each time it crosses `threshold`). `modulo` makes the count go back to 0 (0: no limit). The optional `reset` input or the `reset_button` button resets it. Channels: `count` and `count_mod`.

## Logic

**Logic** (`channels.logic`) combines two channels (`a` and `b`): And, Or, Exclusive or, Not, Greater than, Less than, Equal to, Between. With `hold`, the result is held. Channels: `result` and `held`.

## Tempo

**Tempo** (`channels.beat`) gives you a tempo without Ableton, from taps: the `tap` button (Button source), or the onsets of a channel (Channel source, with `channel` and `threshold`). Without taps, it follows `bpm`. Channels: `bpm`, `beat`, `bar`, `pulse` (1 on the beat, decaying over `release`) and `phase` (position within the beat, from 0 to 1). `numerator` and `denominator` set the time signature.

## Texture to Channels

**Texture to Channels** (`texture.to_channels`) does the opposite: it reads an area of the image (`x`, `y`, `width`, `height`) and outputs channels: average color, luminance and position of the brightest point. `smoothing` softens the values. The image then drives other parameters.

## Example: change the image every three beats

1. Add a **Tempo** (`bpm` 120). To set the rhythm yourself, tap on `tap`, or switch to the Channel source.
2. Connect its output to a **Counter**: `channel` = `pulse`, `modulo` = 3. The `count_mod` channel loops 0, 1, 2.
3. Bind the `index` parameter of a **Texture Switch** to the `count_mod` channel of the Counter.
4. Connect three images to the `input_0`, `input_1` and `input_2` inputs of the Texture Switch.

The image changes on every beat, in a cycle of three.
