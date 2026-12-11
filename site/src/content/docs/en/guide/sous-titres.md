---
title: "Subtitles and synced lyrics"
description: "Show .srt or .lrc lyrics in time with the music, retime them by ear in the line editor and trigger effects on every line."
sidebar:
  order: 23
---

The **Subtitles** node (`texture.subtitles`, Texture category) reads an `.srt` or `.lrc` file,
shows the current line with the same rendering as the **Text** node (font, size, color,
outline, shadow, position, alignment), and publishes **event channels** that let you
drive other nodes on every line.

A single node has both outputs: `output` (Texture) and `events` (Channels). The engine accepts
a node with both, like the hand sources: file parsing, clock and text rendering are shared,
with nothing to connect between two nodes.

## File formats

The `file` parameter is a path relative to the project folder (like the font of the Text node
or the file of the Video node). The **Browse…** button next to `file` opens the file browser to choose it. The node reads the file again when its modification date or its
size changes: you can fix the lyrics in an editor while the project is running.
A file that is missing, unreadable or without any recognized line puts the node in error
(readable message on the node, `get_errors` over MCP); an empty `file` gives zero lines, without an error.
The format is chosen from the extension, otherwise from the content (the presence of `-->` means
SRT). The UTF-8 BOM, CRLF line endings, accents and typographic apostrophes are
accepted.

### `.srt` (SubRip)

```
1
00:00:01,000 --> 00:00:03,500
Summer is already here,
it's a "masterpiece"!

2
00:00:04,000 --> 00:00:05,250
Second line
```

- the index is optional, the timing line is `hh:mm:ss,mmm --> hh:mm:ss,mmm` (a dot is
  accepted instead of the comma, with 1 to 3 decimals or more);
- the text can span several lines (one subtitle line = one block separated by a blank line);
- the `<i>`, `<b>`, `<font ...>` and `{\an8}` tags are removed;
- blocks can be out of order. If two lines overlap, the one that started last
  is shown.

### `.lrc` (lyrics)

```
[ti:Title]
[ar:Artist]
[00:12.00]First line
[00:15.50]Second line
[00:19.00]
[00:21.25][00:40.00]Repeated chorus
```

- a line is `[mm:ss.xx]text` (2 or 3 decimals, or none); several timestamps in front of
  the same text repeat it; the `[ti:...]` and `[ar:...]` tags and the per-word timestamps
  `<mm:ss.xx>` are ignored;
- a line ends when the next one starts, or after `max_duration` seconds (5 by default)
  if the next one is further away;
- a line without text (`[00:19.00]`) ends the previous one without showing anything.

## Time source

| `source` | Position read in the file |
|---|---|
| 0, Project time | the project time, in seconds |
| 1, Ableton transport | the transport position (in beats) converted to seconds with the tempo received from Ableton; if Ableton sends no tempo, the `tempo` parameter; without Ableton, 0 |
| 2, Input channel | the `channel` channel (`position` by default) of the node connected to the `input`, for example an **Audio Player**; `unit` says whether this channel is in seconds or in beats (converted with `tempo`) |

The `offset` parameter (seconds, positive or negative) is added to the position read: a positive
value makes lines come **earlier** (with `offset = 2`, the line written at 12 s appears at 10 s of
the project), a negative value makes them come **later**. The result only depends on the position, never on the
frame rate.

## Rendering

The `output` is the current line, drawn like the Text node (same parameters:
`font`, `size`, `line_spacing`, `align`, `position`, `color`, `outline_width`, `outline_color`,
`shadow_offset`, `shadow_color`, `antialiasing`); the defaults place the text at the bottom of the image,
with a thin black outline. In addition:

- `transform_case`: Unchanged or UPPERCASE;
- `fade`: duration in seconds of the fade in and out (0: no fade). A line shorter
  than twice `fade` never reaches full opacity.

Outside any line, the texture is transparent.

## Edit lines

The **Edit lines** button in the node inspector (under the `file` parameter) opens the subtitle
editor in a floating window, one per node. It is there to fix an automatic timing by ear:
the start of each line is often right, its duration less so. Nothing is written until
you click **Save**.

- **List**: one row per line, with the text, the start and the end (seconds, to the millisecond).
  The line being played is highlighted and the list follows it. With the "Ableton
  transport" source, hovering over the times gives the position as `bar.beat.hundredths` (for example
  `17.2.50`, meaning bar 17, second beat, halfway through) based on the tempo received from Ableton.
- **Timeline**: each line is a block, on two alternating tracks so that
  overlaps stay readable. Dragging the block **retimes** the line (its duration is kept),
  dragging its left or right edge makes it **longer** or **shorter** (a line never lasts
  less than 10 ms). The red playhead shows the position read by the node (with `offset`).
  The mouse wheel zooms around the pointer, dragging the background scrolls, **Show all** adjusts the zoom
  and **Follow playback** keeps the playhead on screen. When the tempo is known
  (Ableton transport, or a channel in beats with the `tempo` parameter), the timeline shows the grid
  of bars and beats, and **Snap** aligns blocks to the beat, the half beat or the
  quarter beat.
- **Start here** and **End here** set the edge of the selected line to the current
  playback position. A start set after the end takes the end with it (same duration). The
  **-100 ms, -10 ms, +10 ms, +100 ms** buttons move the end of the selected line, **Shift all**
  adds an offset (in seconds, negative to move earlier) to all lines without ever
  going below 0.
- **Undo / redo**: Ctrl+Z and Ctrl+Shift+Z (or Ctrl+Y) when the pointer is over the editor,
  and the two toolbar buttons. Changes apply to the file and not to
  the graph: they have their own history, separate from the project history (Ctrl+Z in the graph
  does not touch it, and the other way round).

### Tap mode

**Tap mode** retimes the lines in one pass while the music plays. Turn it on, optionally
choose the first line to mark (**From selection**, **From the beginning**), start
playback (Space, or the audio player), then:

1. **T** marks the **start** of the next line, at the playback position;
2. you mark the **end** either by holding T and releasing it (a press of 0.2 s or more), or with
   a second key, **Y**. A short press on T leaves the line open: it ends at
   the Y key or at the start of the next line.

Each mark can be undone (Ctrl+Z, one mark after another). If the node reacts with a fixed
delay (sound card, screen), the **Latency** field (ms) removes it from every mark. Tap mode only
touches the lines you mark. When you only set the start of a line: if this start falls after the
current end, the end follows the start and the line keeps its original duration; otherwise the current end
is kept as it is.

### Save

**Save** rewrites the source `.srt` or `.lrc` file, in the same format, in UTF-8, with
the original line endings and BOM, and the lines sorted by start time. Before the **first**
rewrite, the original file is copied to `<file>.bak` (`lyrics.srt.bak`); an
existing backup is never overwritten. The node reads the file again on its own (its modification
date has changed) and the display follows. **Reload** reads the file again and replaces
unsaved changes (can be undone).

Saving is refused, and the file left untouched, in two cases. A file that is not in
UTF-8 (for example Windows-1252): rewriting it would replace its accents; convert it to
UTF-8 and reload it. A file modified outside Projekt since it was opened: the editor says so
and offers **Reload** (take the version on disk) or **Overwrite file**; in the second
case, the version on disk is kept in a `<file>.externe-<seconds>.bak` copy.

What rewriting does not keep: the `<i>` and `{\an8}` tags of SRT (the node already removes them
when reading), the per-word timestamps of LRC, and the line breaks inside an LRC line (an
LRC line only has one line of text). In an LRC file, the end of each line that does not overlap the
start of the next one is written as an empty timestamped line (`[00:05.000]`), which keeps the duration
you set whatever the value of `max_duration`. A line that overlaps the next one cannot
keep its end in LRC: it ends at the start of the next one. The `[ti:...]` and
`[ar:...]` metadata are kept. In an SRT file, the blocks that reading discards (without a `-->`
timing line, with an end that is not after the start, or without text) are not rewritten. Everything that
would be lost is shown as a warning in the editor before saving, repeated afterwards, and
returned by the MCP tool in `warnings`.

If the `file` parameter of the node changes while there are unsaved changes,
the editor keeps the current file and says so: **Save** writes it, then the new file
is opened; **Reload** opens the new file (can be undone). Undo and redo also put
tap mode back where it was: an undone mark is tapped again on the same line.

### The `subtitles` MCP tool

An agent can read and retime the lines of a `texture.subtitles` node with the `subtitles` tool:

```json
{"node": 5}
{"node": 5, "edits": [{"index": 2, "start": 12.4, "end": 14.1, "text": "New text"}], "shift": 0.08}
```

Without `edits` or `shift`, the tool lists the lines (`index`, `start`, `end`, `text`, in seconds of the
file, before `offset`). With either one, the file is rewritten as with **Save**
(same format, `.bak` before the first rewrite), then the node reads it again. The indexes are those of the
list before the change; the `shift` offset applies after the `edits`. The request is refused
as a whole (file untouched) for an unknown index, a negative time, an end that is not after the
start, an empty text, a file that is not UTF-8 or was modified outside Projekt since it was read. The response
gives `shift_applied`, the offset actually applied (smaller than requested if a line
would start before 0), and `warnings`, what rewriting does not keep exactly (LRC lines that
overlap the next one). As with the editor, these changes are in the file, not in
the project history: to go back, restore the `.bak`.

## Channels of the `events` output

| Channel | Value |
|---|---|
| `line` | index (starting at 0) of the current line, -1 if there is none |
| `trigger` | 1 for `pulse` seconds (0.1 by default) at the start of each line, otherwise 0 |
| `progress` | 0 to 1 within the current line, 0 outside a line |
| `age` | seconds elapsed since the start of the current line, 0 outside a line |
| `active` | 1 if a line is shown, otherwise 0 |
| `count` | number of lines in the file |
| `time` | position read in the file, `offset` included (seconds) |
| `duration` | duration of the current line in seconds, 0 outside a line |

In `describe_node` (MCP), `details` gives `count` (loaded lines), `line`, `current` (text
of the current line) and `time`.

## Example: a burst of particles on every line

1. Add an **Audio Player** (music), a **Subtitles** node with `file = lyrics.lrc`,
   `source = 2` (input channel), `channel = position`, and connect the output of the player to
   the `input` of the Subtitles node.
2. Add a **Particles** node (`texture.particles`) fed by an image (for example the
   rendering of the Subtitles node itself, or a shape).
3. Modulate the `explosion` parameter of the particles: source = the Subtitles node, channel
   `trigger`, scale 1. The `explosion` parameter fires a burst when it goes from below
   0.5 to 0.5 or more: `trigger` rises to 1 at the start of each line, so a burst
   of `explosion_count` particles goes off on every new line. Keep `pulse` longer
   than the duration of one frame (the default of 0.1 s works down to 10 frames per second).
4. Same idea with `progress` (0 to 1) to animate the scale or opacity of another node over the
   length of the line, or with `active` to turn an effect on only while there is singing.

The same thing over MCP:

```json
{"op": "add_node", "kind": "texture.subtitles", "ref": "lyrics"},
{"op": "set_param", "node": "lyrics", "param": "file", "value": "lyrics.lrc"},
{"op": "bind_modulation", "node": "particles", "param": "explosion", "source": "lyrics", "channel": "trigger", "scale": 1.0, "offset": 0.0}
```
