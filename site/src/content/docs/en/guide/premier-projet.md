---
title: Your first project in 10 minutes
description: Open an example, understand nodes, links and the output, then go fullscreen.
sidebar:
  order: 3
---

On this page, you open a small project, change it, and send it fullscreen. You don't need any music or Ableton.

## 1. Start Projekt

Run `projekt` (or `projekt.exe`). An empty project shows a welcome screen: a few starting gestures, and buttons to open an example.

![Welcome screen of an empty project](../../../../assets/guide/etat-vide.png)

## 2. Open the "demo" example

1. On the welcome screen, click the `demo` example. Or: **File** menu, **Open…**, then the `examples/v3` folder and the `demo.projekt` file.
2. Four nodes appear, connected from left to right. Each one shows a small picture: its result.

![The demo project: four connected nodes](../../../../assets/guide/demo.png)

## 3. Understand what you see

- A **node** is a box with a title, inputs on the left and outputs on the right. In `demo`, they are named **Bruit** (a Noise node), **Ondes** (a shader, "waves"), **Mélange** (a Mix node) and **Sortie** (the output). The example was saved with French node names.
- A **link** is a wire between an output and an input. The image travels along the wires, from left to right.
- The **output** is the red node, a **Screen Output** (its identifier is `output.screen`). Whatever is connected to its `input` is what the audience sees. A project without this node shows nothing in fullscreen.

How to read `demo`: Bruit feeds Ondes, Mélange combines the two, and the result goes to Sortie.

## 4. Change something

1. Click the **Mélange** node. The right panel shows its settings.
2. Drag the **Factor** slider (parameter `factor`, from 0 to 1). The image moves gradually from Bruit to Ondes. The Sortie node follows live.
3. Click the **Ondes** node and change **Parameter 1** (`p1`): the rings shift.

If you don't like the result, press **Ctrl+Z** to undo. No setting is permanent.

## 5. Add a node

1. Press **Tab**: a search box opens under the mouse.
2. Type `blur`, choose **Blur**, and confirm with Enter.
3. Drag it onto an existing link: the node is inserted there. Or connect it by hand: pull a wire from the `output` of **Mélange** to the `input` of **Blur**, then from the `output` of **Blur** to Sortie.
4. Adjust the **Radius** (`radius`) of the blur.

## 6. Fullscreen

1. **Output** menu: tick the window of your Screen Output node. A window opens.
2. Press **F11**: the output goes fullscreen.
3. With a projector or a second screen, choose the screen in the same **Output** menu. The "Detect screens" button reads the list again if you plugged in the screen after launch.

Press F11 again to go back.

## 7. Save

**Ctrl+S**. Choose a name, for example `my-first-project.projekt`. The next time you start Projekt, it reopens your last session.

## What's next?

- Discover [the interface](../interface/) to save time.
- Learn how to [make a setting move](../noeuds-liens/) with a modulation.
