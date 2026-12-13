---
title: Presets and cues
description: "Store states of the scene, recall them with a fade and chain them with GO, from the mouse, a MIDI controller or a channel."
sidebar:
  order: 24
  hidden: true
---

Live, you move from one state of the scene to another: the quiet intro, the chorus, the blackout. Projekt remembers these states and fades from one to the next.

- A **preset** is a named snapshot of the settings of a set of nodes.
- A **cue** recalls a preset with a fade duration (0 to 3600 seconds, 0 for a hard cut) and a curve: Linear, Smooth, Ease in or Ease out.
- The **cue list** plays in order with **GO**.

## The Presets and cues window

Open it from the **View** menu, **Presets and cues**.

1. Set your nodes the way you want to find them again.
2. Select them, type a name, then **Capture**. With no selection, the whole open component is captured. Capturing a component takes all its contents.
3. Click **+ Cue** on the preset to add it to the list, with the **Fade** chosen at the top.
4. During the show, **GO ▶** goes to the next cue and **◀ Previous** goes back. Clicking a cue jumps straight to it.

On each preset: double-click to rename it, **Recall** (outside the list), **Recapture** (same nodes, current values), the arrows to move it and the cross to delete it, along with the cues that use it.

Presets and cues are saved in the `.projekt` file.

To drive these cues from a controller and play the set in the performance view (F10), see [Playing live](../jouer-en-live/).

## What the fade does

| Setting | During the fade |
|---|---|
| Numbers, positions, colors | slide gradually, following the curve |
| Integers, lists of choices, checkboxes, texts | switch at once halfway through the fade |

- A setting **bound to a channel** keeps following its channel.
- If you touch a setting during the fade, it leaves the fade and takes your value.
- A new GO during a fade starts from what is displayed at that moment.
- **A single undo** (Ctrl+Z) returns to the state before the recall and stops the fade.
- A node deleted since the capture is simply ignored.

## Trigger with your foot or a controller

The **Cues** node (`channels.cue`) moves forward in the list when a value goes above the `threshold` (0.5): its `next` and `previous` settings, bound to a channel, or the `next_channel` and `previous_channel` channels of its input.

For a MIDI button:

1. Add a **MIDI In** node (`channels.midi_in`) and connect it to the **Cues** node.
2. In `next_channel`, type the name of the controller channel (for example `cc_20`, `learned` after a MIDI learn, or `gate` for a note).
3. Press the button: the next cue starts.

The node also publishes `cue` (number of the current cue, 0 if none), `progress` (progress of the fade, 1 at rest), `fading` (1 during a fade) and `count`. It works even if no output uses it.

An assistant connected through [MCP](../../ia/) can also create presets and play cues.
