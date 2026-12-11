---
title: Examples and best practices
description: What to ask Claude, how to check its changes with snapshots and how to undo.
sidebar:
  order: 5
---

## Example requests

**Understand**

> Describe the graph open in Projekt, then take a snapshot of the output.

> Which nodes cost the most GPU?

**Connect the music**

> Make the picture flash on each kick.

> Bind the size of the shape to the bass, with a gentle smoothing.

> Show me the values of the audio analysis channels while the music is playing.

**Create**

> Create an orange plasma shader that reacts to the mids, then show me a snapshot.

> Create a 3D scene with an emissive sphere and a cube, seen at 40 degrees of azimuth.

> Add trails (feedback) to the picture.

**Tidy up and fix**

> Arrange the nodes of this graph from left to right.

> Group these three blur nodes into a "Soft blur" component and expose the radius.

> There is an error in my shader, find it and fix it.

**With Ableton**

> Use the level of the track on slot 2 to drive the brightness.

## Best practices

### Ask for snapshots

A graph can be correct on paper and ugly on screen. Always ask for a **snapshot** after a change: "show me a snapshot". Claude looks at the image rendered by Projekt (the real render, not an approximation) and can fix things by itself. To see a precise moment of the song, ask for a snapshot "at 50 seconds" (`snapshot_at`).

### Be precise

"Make it look better" gives random results. Prefer: "make the color pulse on `bass_attack`, with a short flash". Give node names or numbers when you know them.

### One thing at a time

One request, one result, one snapshot. You stay in control, and Ctrl+Z goes back one clear step.

### Undo

- **Ctrl+Z** in Projekt undoes Claude's last change. A whole batch = one Ctrl+Z.
- Claude can also undo its own changes (`undo`). It does not undo your actions without your agreement.
- To experiment freely, save first (**Ctrl+S**) or work on a copy of the project.

### Check for errors

After a batch, Claude should check for errors (`get_errors`): a shader that does not compile, a missing file. If a picture is black, ask it to look at the errors.

### Test without music

The audio channels are 0 when nothing is playing. To judge a render "at its peak", ask to temporarily replace a modulation with a fixed value, take the snapshot, then put the binding back.

### Don't overwrite

Claude only saves if you ask, and only overwrites another file with your explicit agreement. If you want to keep the original of a music video, ask to save under another name.

### Keep Projekt open

The tools act on the open window. If Projekt is closed, the tools fail. Start Projekt before Claude.

### A few limits

- Without a usable graphics card, snapshots and render error detection return a clear error. Changes and undo remain available.
- MCP does not list the audio outputs of the computer: give Claude the exact name shown in the "Sound to analyze" list (see [External sound card](../../musique/carte-son-externe/)).
- Opening another project is refused while the current project has unsaved changes.
