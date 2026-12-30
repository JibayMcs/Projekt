---
title: Expressions
description: "Compute a setting with a formula: time, Ableton tempo, channels of another node, cells of a table, with the traps to avoid and examples."
sidebar:
  order: 30
  hidden: true
---

An **expression** computes a setting with a formula instead of keeping the value you typed. It is written in [Rhai](https://rhai.rs/book/), the same small language as the [Script](../script/) node.

```rhai
sin(time) * 0.5 + ch("Analysis", "bass")
```

## Write an expression

- At the end of the setting line, click the link icon, then **Compute with an expression (=)**.
- Or type `=` at the start of a number field, followed by the formula.
- **Enter** validates, **Shift+Enter** adds a line, **Escape** gives up, **Ctrl+Space** suggests names (nodes, channels, functions).

A color or a vector takes one expression for the whole setting, or one per component (`R`, `G`, `B`, `A`, `X`, `Y`, `Z`). A setting holds a channel binding **or** an expression: setting one replaces the other, and Ctrl+Z brings the previous one back.

## What an expression sees

| Name | Content |
|---|---|
| `time`, `dt` | time, and duration since the previous computation, in seconds |
| `tempo`, `beats` | Ableton tempo and position in quarter notes |
| `beat`, `bar` | progress from 0 to 1 in the beat and in the bar |
| `playing` | `true` when Ableton plays |
| `value` | the typed value of the setting |
| `ch("node", "channel")` | the value of a channel of another node |
| `cell("table", row, "column")` | the text of a cell of a [Table](../canaux-avances/#table-channelstable) node |

You also get the Rhai functions (`sin`, `abs`, `floor`, `min`, `max`, `PI()`...), `clamp(x, min, max)` and `lerp(from, to, t)`. Without Ableton, `tempo`, `beats`, `beat` and `bar` are 0 and `playing` is `false`.

## Rhai traps

- **Division between integers is an integer division**: `1 / 2` is 0. Write `1.0 / 2`. Note that `value` is an integer on an integer setting.
- **The node name is written out in full**, between straight quotes: `ch(name, "bass")` is refused. Curly quotes (“ ”) do not work.
- **The quoted node must be at the same level** as the setting (same component) and have a channel output.
- **Duplicate names**: after duplicating, two nodes can share a name. The editor then suggests the possible spellings, for example `ch("LFO#12", "value")`.
- **No machine clock**: `timestamp`, `sleep`, `eval` and `import` are disabled. Use `time`.
- **Budget**: an expression is limited to 5,000 operations and 10,000 characters.

Renaming a node rewrites the expressions that quote it. If the quoted node is deleted, or if the formula fails (syntax, missing channel, wrong type, non finite result), the setting keeps its typed value, the node shows a warning and the picture keeps running. The result is brought back within the range of the setting.

## Examples with Ableton

Add nodes of the Ableton category (see [Ableton Live with Projekt Link](../../musique/ableton-link/)) and give them the name used in the formula. Here, an **Ableton Notes** renamed `Kick`, an **Ableton Level** renamed `Bass` and an **Ableton Macros** renamed `Macros`.

| Effect | Expression |
|---|---|
| the scale swells on every kick | `value + ch("Kick", "value") * 0.5` |
| a flash on every beat, only while Ableton plays | `if playing { 1.0 - beat } else { 0.0 }` |
| one full turn per bar | `bar * 360.0` |
| a two beat oscillation | `0.5 + 0.5 * sin(beats * PI())` |
| the brightness follows the bass track | `clamp(value + ch("Bass", "rms") * 2.0, 0.0, 1.0)` |
| Ableton macro 1 sets a hue | `ch("Macros", "macro1")` |
| a new picture every four bars | `floor(beats / 16.0) % 4.0` |

Without Ableton, an **Audio Analysis** node renamed `Analysis` does the same job: `value * (1.0 + ch("Analysis", "bass_attack"))`.

## Claude and MCP

Claude sets and removes expressions with `set_expression` and `remove_expression`, and reads errors with `get_errors`. See [Claude and MCP](../../ia/).
