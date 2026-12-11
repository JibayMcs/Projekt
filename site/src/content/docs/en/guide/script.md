---
title: Script
description: "Compute channels with a few lines of Rhai code in the Script node: gain, mixing, hit counting, envelope, oscillator synced to Ableton."
sidebar:
  order: 29
  hidden: true
---

When no node does exactly what you want, the **Script** node (`channels.script`) computes channels with a few lines of [Rhai](https://rhai.rs/book/), a small language close to Rust and JavaScript. You edit the code in the code window of the node, which underlines errors.

## What the script receives

| Name | Content |
|---|---|
| `a`, `b` | the channels of the two inputs |
| `time`, `dt` | time, and duration since the previous run, in seconds |
| `tempo`, `beats` | Ableton tempo and position in quarter notes |
| `beat`, `bar` | progress from 0 to 1 within the quarter note and within the bar |
| `playing` | `true` if Ableton is playing |
| `state` | a memory kept from one run to the next |

The last value of the script gives the output channels, in the form `#{ name: value }`. They come out in alphabetical order.

On top of the Rhai functions (`sin`, `abs`, `floor`, `min`, `max`, `PI()`...), you get `clamp(x, min, max)` and `lerp(from, to, t)`, with floating point numbers.

## Examples

Double every input channel:

```rust
let out = #{};
for name in a.keys() {
    out[name] = a[name] * 2.0;
}
out
```

Count the hits of a `kick` channel, and cycle over 8 steps:

```rust
let kick = a.kick ?? 0.0;
if kick > 0.5 && (state.previous ?? 0.0) <= 0.5 {
    state.count = (state.count ?? 0) + 1;
}
state.previous = kick;
#{ count: state.count ?? 0, step: (state.count ?? 0) % 8 }
```

An envelope that jumps up and falls back in half a second:

```rust
let level = max(a.level ?? 0.0, (state.level ?? 0.0) - dt * 2.0);
state.level = level;
#{ level: level }
```

An oscillator synced to Ableton:

```rust
#{
    pulse: if playing { 1.0 - beat } else { 0.0 },
    wave: 0.5 + 0.5 * sin(beats * PI() / 2.0),
}
```

## Good to know

- A missing channel is `()`: write `a.kick ?? 0.0`.
- A special name is read with square brackets: `a["left/x"]`.
- A function (`fn`) does not see outside variables: pass them as arguments.
- The script is run again every frame only if it reads the time or the transport; otherwise, when its inputs or its code change.
- The `reset_button` button (**Clear the state**) and going back in time erase `state`.
- If there is an error, the message gives the line, the node keeps its last values and the image goes on.
- An endless loop is stopped automatically.
