---
title: Replicator
description: "Make up to 64 copies of a component, each with its own number, without duplicating it by hand."
sidebar:
  order: 30
  hidden: true
---

The **Replicator** (`component.replicator`) makes N copies of a component: eight rings in different colors, sixteen thumbnails, a row of objects. You only edit the template, and all the copies follow.

## Step by step

1. Group the nodes you want to repeat into a component: this is the **template**.
2. In the template, add a **Copy Index** node (`component.replicator_index`) and bind its channels to the settings that should vary:
   - `index`: 0 to N-1;
   - `count`: N;
   - `fraction`: from 0 for the first copy to 1 for the last one, handy for a gradient.
3. Next to the template, add a **Replicator**, choose the template and the number of `copies` (1 to 64).

## The outputs

The Replicator has the same inputs as the template (each one feeds all the copies). For each output of the template, it gives:

- one output per copy (`output0`, `output1`... for an output named `output`);
- one output that combines them: images in a grid, geometries together. For channels, it only takes the first copy.

The project file only contains the template and the Replicator. Changing the number of copies can be undone, and existing copies keep their state (video, feedback, particles).

## Limits

- The template must be at the same level as the Replicator. If it disappears, the Replicator waits for it to come back.
- The number of copies cannot be bound to a channel, and presets do not save it.
- If you rename an output of the template, redo the links from the Replicator.
- A **Feedback** placed in the template that targets another node of the template keeps targeting the template, not the copy.
