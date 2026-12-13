---
title: Playing live
description: Drive a set from a MIDI controller with MIDI Learn, build control panels, play in the performance view (F10), and run through a concert.
sidebar:
  order: 25
  hidden: true
---

A concert is not played in the editor. You build the settings beforehand (presets, cues, panels), connect your controllers, then play in the **performance view**, which shows the output and the controls without the graph.

This page follows the order of a show: first MIDI control, then panels, then the performance view, and finally a typical run-through.

Presets and cues are explained in [Presets and cues](../presets-et-cues/). Sending the image to a projector is in [Output and performance](../sortie-performance/).

## Learning a MIDI control

Rather than editing a configuration file, you tell Projekt which control to use: it remembers the next message it receives.

1. Connect your controller and start Projekt.
2. Right-click the setting to drive (a fader, a knob, a pad...), then **Learn MIDI**.
3. Projekt waits: the setting blinks. Move the fader, turn the knob or press the key on your controller.
4. Done. The setting now follows that control.

To cancel the wait, press **Escape**. **Forget MIDI** (same menu) removes the link.

What happens in the graph: Projekt creates a **MIDI In** node (`channels.midi_in`) named "MIDI: (your device name)", next to the setting. A second control from the same device reuses that node. Another device gets its own. A single undo (Ctrl+Z) reverts the learning.

The setting keeps its range: a fader going from 0 to 1 still goes from 0 to 1 on your control. Only plain numeric settings (number, integer) and the components of a colour can be learned:

- a **colour** is learned component by component: each of its R, G, B and A rows has its own **Learn MIDI** entry;
- a **whole vector** (XY position, 3D vector, or a colour bound as a block in an older project) cannot follow a single control: the **Learn MIDI** entry is disabled, with an explanation on hover. Bind it to a channel with the **Bind to a channel** menu;
- a **boolean** (checkbox) has no **Learn MIDI** entry: it is not bound to a channel. To drive it during a show, put a button or a toggle in a control panel.

In a control panel, a widget tied to a setting that cannot be learned (XY pad, boolean, vector component) also shows the **Learn MIDI** entry disabled, with an explanation on hover.

## Control panels

A panel is a grid of widgets: faders, knobs, preset pads, GO buttons. You build it once, then play it.

Open it from the **View** menu, **Panels**. The window can dock into the editor or detach onto another screen.

### Building a panel

1. Click **+** to create a panel. Choose its number of columns.
2. Switch to **edit mode** (the button in the window).
3. Click **Add a widget** and pick the type:
   - **Fader** (vertical or **Horizontal fader**), **Knob**, **Button (momentary)**, **Toggle**, **XY pad**: they drive a setting of a node, chosen by node then setting in the list;
   - **Preset pad**: recalls a preset you captured in [Presets and cues](../presets-et-cues/). If there is none, the list says so;
   - **GO (next cue)** and **Previous cue**: move forward or back in the cue list;
   - **Text**: a label, with no action.
4. Drag a widget to move it, pull its corner to resize it, and right-click it to delete it.
5. In the properties of a widget, set the label, the colour and the range of the driven setting.

A setting already driven by a channel shows its value read-only: the widget follows the channel.

### Playing a panel

Leave edit mode with the button in the window. The panel then runs in play mode: faders and knobs respond to your mouse or your controller, and pads fire their preset.

### MIDI for pads

A preset pad, GO and Previous cue have no setting: their trigger belongs to the widget itself.

1. In play mode, right-click the pad, then **Learn MIDI**.
2. Press the key on your controller. The widget menu shows the message kept ("Note 36", or "CC 21 / 3" when the channel is not 1).
3. Each message from that control fires the pad. A burst of messages (a turning knob) fires only once every 250 ms or so, so that a knob does not scroll the list.
4. **Forget MIDI** removes the trigger.

The trigger is tied to the device that sent it: two controllers can send the same note without interfering.

## The performance view

The performance view replaces the editor in the main window. It shows:

- a **preview** of the chosen output (the **Output** list, top left);
- the **preset grid**, one pad per preset, numbered 1 to 9 for the first nine;
- the **cue column**: the current cue, the next one, the fade progress bar, and the **GO** and **Back** buttons;
- the **Master** block: the black, with its fade time;
- the **control panel** selected, in play mode.

At the top right: the exit button, window fullscreen, and the indicators (the **MIDI** light flashes on each message received, then the output rate and the GPU cost).

### Entering and leaving

- **F10** switches between the editor and the performance view. It works even while typing in a field.
- The monitor button in the toolbar does the same.

### Keys

| Key | Effect |
|---|---|
| **Space** | GO: next cue |
| **Backspace** | previous cue |
| **1** to **9** | fires the preset pad at that position (in grid order) |
| **B** | fade to black, or back to the image |
| **F10** | back to the editor |

The keys also work when an output window (on the projector, for instance) has the focus: the key acts once, as in the main window. The keys do nothing while you type in a text field. A key combined with Ctrl or Shift is not a shortcut of the view.

A pad recalls its preset with the fade of its cue if it has one, otherwise with a one-second fade. The lit pad is the one fading in.

### Black

The **Master** block has two buttons: **Black (fade)**, which fades over the chosen time (from 0 to 20 seconds, 2 by default), and **Cut**, which goes to black or back to the image immediately. The **B** key fades too. The black also veils the outputs, not only the preview.

### The lock

While the performance view is shown, the **structure** of the graph and the editing tools are **locked**, but played values stay editable (panel widgets, pads, GO, black) as well as the screen choice of the outputs. The following are refused, with a message:

- actions that change the structure of the graph: adding, deleting, cutting, pasting, duplicating, grouping, rearranging, changing the resolution, opening the multi-projector assistant;
- the panels' **edit mode**: moving, resizing or deleting a widget. Panels stay in play mode;
- **MIDI learn**: "Learn MIDI" and "Forget MIDI" do not appear in the widget menu, and a control heard while the view is shown is not learned;
- the **mapping mode** and the **multi-projector assistant**;
- **file drops** (no node is created, no project is opened);
- the **Code**, **3D framing** and **Subtitles** windows: they are neither shown nor processed, and come back when the view is left, with no loss of state (subtitle undo and redo included).

What stays allowed: playing the widgets (faders, buttons, XY, preset pads, cue GO), which change parameter values (they enter the history), the black, the screen choice of the outputs and the cues. The padlock in the header reminds you of this. To change the graph, the mapping or MIDI learn, go back to the editor with F10.

## A typical concert

**Before, in the editor.**

1. Build the scene: the nodes, the outputs (see [Output and performance](../sortie-performance/)).
2. Capture your presets in **Presets and cues**, then build the cue list with **+ Cue**.
3. Build a panel with the widgets you need, and the preset pads.
4. Connect the controller and learn the controls: the pads, GO, the useful faders.
5. Save the project.

**On the day, on site.**

1. Connect the projector, then set the **Screen Output** node to its screen and go fullscreen (**F11**).
2. Check that the rate stays steady in the toolbar, and the GPU cost in the performance view.
3. Open the performance view (**F10**), and choose the output to show in the preview.
4. Try a few pads and GO, then go back to black (**B**) to check the fade.

**During the set.**

- Move forward with **Space** or with the GO of your controller. Go back with **Backspace** if needed.
- Trigger a precise state with the pads (keys **1** to **9**, or your controller).
- Use **B** for cuts and silences, and **Cut** for a hard cut.
- Do not change the graph or MIDI learn during the set: they are locked. Settings are played directly in the panel, in play mode.

**After the set.** Go back to the editor with **F10** and save the project.

## Next

- [Presets and cues](../presets-et-cues/) for fades and the cue list.
- [Output and performance](../sortie-performance/) for sending to the projector and for frame rate.
