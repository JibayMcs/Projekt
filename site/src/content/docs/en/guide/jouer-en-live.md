---
title: Playing live
description: Drive a set from a MIDI controller with MIDI Learn, build control panels, play in the performance view (F10), and run through a concert.
sidebar:
  order: 25
  hidden: true
---

A concert is not played in the editor. You build the settings beforehand (presets, cues, panels), connect your controllers, then play in the **performance view**, which puts the control panels first, with a bar on top and the output preview beside them, without the graph.

This page follows the order of a show: first MIDI control, then panels, then the performance view, and finally a typical run-through.

Presets and cues are explained in [Presets and cues](../presets-et-cues/). Sending the image to a projector is in [Output and performance](../sortie-performance/).

## Learning a MIDI control

Rather than editing a configuration file, you tell Projekt which control to use: it remembers the next message it receives.

1. Connect your controller and start Projekt.
2. In the right panel, right-click the link icon at the end of the row of the setting to drive (a fader, a knob, a pad...), then **Learn MIDI**. The entry is also at the bottom of the menu that a left click on that icon opens.
3. Projekt waits: the setting blinks. Move the fader, turn the knob or press the key on your controller.
4. Done. The setting now follows that control.

To cancel the wait, press **Escape**. **Forget MIDI** (same menu) removes the link. A learned setting shows a green line marked "MIDI" under its name.

What happens in the graph: Projekt creates a **MIDI In** node (`channels.midi_in`) named "MIDI: (your device name)", next to the setting. A second control from the same device reuses that node. Another device gets its own. A single undo (Ctrl+Z) reverts the learning.

The setting keeps its range: a fader going from 0 to 1 still goes from 0 to 1 on your control. Only plain numeric settings (number, integer) and the components of a colour can be learned:

- a **colour** is learned component by component: the menu of its link icon has an **R**, **G**, **B** and **A** submenu, each with its own **Learn MIDI** entry;
- a **whole vector** (XY position, 3D vector, or a colour bound as a block in an older project) cannot follow a single control: the **Learn MIDI** entry is disabled, with an explanation on hover. Bind it to a channel through the menu of its link icon;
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
2. Press the key on your controller. The widget menu shows the message kept ("Note 36", or "CC 21 (ch. 3)" when the channel is not 1).
3. Each message from that control fires the pad. A burst of messages (a turning knob) fires only once every 250 ms or so, so that a knob does not scroll the list.
4. **Forget MIDI** removes the trigger.

The trigger is tied to the device that sent it: two controllers can send the same note without interfering.

## The performance view

The performance view replaces the editor in the main window. It is for playing, not building: the control panels come first, with a bar on top and the output preview on the left.

### Panels first

The panels fill the whole area below the bar, to the right of the preview. The panel fits whole in that area, without scrolling: the size of the cells follows the available width and height, and a row that only holds text (Text widget) takes the height of one line of text, not of a cell. They stay in play mode: faders, knobs, pads and buttons respond at once, and you cannot move or redraw them during the set. When the project has several panels, one button per panel lets you choose which one is shown.

### When the project has no panel

The view does not stay empty. It says in one sentence what a panel is, and offers **Create a game panel**. This panel, named "Play", contains:

- one large pad per preset, four per row, in project order;
- on the row under the pads, **Back** and **GO**, when the project has at least one cue.

A project with no preset and no cue gets a text explaining how to add widgets from the editor (F10). The game panel is created in a single undo step, after a confirmation (see The lock).

### The top bar

One thin bar, from left to right:

- the **padlock**, which reminds you of the lock (see below);
- the **current cue** and the **next** one ("none" before the first GO or at the end of the list), with a progress bar that only appears during a fade;
- the **Back** (previous cue) and **GO** (next cue) buttons;
- the **Master** block: **Black (fade)**, **Cut**, and the **fade time** (from 0 to 20 seconds, 2 by default);
- the **Output** list, only when the project has several screen outputs;
- on the right: the exit button (cross), window fullscreen, the button that collapses the preview, then the indicators: the **MIDI** light (it lights up on each message received), the state of the **Ableton** link (Projekt Link), the GPU cost of a frame, and the output frame rate in fps.

### The preview

The left column shows the chosen output: the **Output** list in the bar, or the only output of the project. The preview keeps the format of the output and takes 30% of the width by default. The handle between the preview and the panels makes it wider or narrower, between 15% and 60% of the width. The button in the bar collapses it completely, and the panels then take the full width. The black veils the preview as it veils the outputs. Without a **Screen output** node, the preview says "No Screen output node to show".

### The cue list

Below the preview, the left column lists all the cues of the project, in order: their number, their name and the duration of their fade ("cut" when there is none). The current cue is highlighted, the next one (the one GO plays) is framed and marked with an arrow. The list is there to find your way: clicking a cue does not play it, GO, Back and the keys play the cues. Without cues, the column says so in one sentence and reminds you that cues are created in the editor (**Presets and cues** panel).

### Entering and leaving

- **F10** switches between the editor and the performance view. It works even while typing in a field.
- The monitor button in the editor's toolbar does the same.
- In the view, **F10** or the cross in the bar goes back to the editor.

While the view is shown, the menus, the toolbar, the status bar and the editor's side panels are hidden.

### Keys

| Key | Effect |
|---|---|
| **Space** | GO: next cue |
| **Backspace** | previous cue |
| **1** to **9** | recalls preset 1 to 9, in project order |
| **B** | fade to black, or back to the image |
| **F10** | back to the editor |

The keys also work when an output window (on the projector, for instance) has the focus: the key acts once, as in the main window. They do nothing while you type in a text field. A key combined with Ctrl, Shift or Alt is not a shortcut of the view.

A pad recalls its preset with the fade of its cue if the preset is in the cue list, otherwise with a one-second fade. The lit pad is the one of the preset fading in, whatever started the fade (a click, keys 1 to 9, MIDI, GO or Back); it goes dark when the fade ends.

### Black

The **Master** block has two buttons: **Black (fade)**, which fades over the chosen time, and **Cut**, which goes to black or back to the image immediately. The **B** key does the same fade as **Black (fade)**. The black also veils the outputs, not only the preview.

### The lock

While the performance view is shown, the **structure** of the graph is **locked**, but played values stay editable (panel widgets, pads, GO, black) as well as the screen choice of the outputs. The following are refused, with a message:

- actions that change the structure of the graph: new project, open, undo and redo, group, ungroup, arrange, import, cut, paste, duplicate, wrap, add a comment, add a node, change the resolution, open the multi-projector assistant;
- **file drops** on the window (no node is created, no project is opened);
- the **mapping mode**: it stops if a mapping was in progress;
- the panels' **edit mode**: panels stay in play mode;
- **MIDI learn**: "Learn MIDI" and "Forget MIDI" do not appear in the widget menu, and a control heard while the view is shown is not learned.

The **Code**, **3D framing** and **Subtitles** windows are neither shown nor processed while the view is shown. They come back when the view is left, with no loss of state (subtitle undo and redo included).

What stays allowed: playing the widgets (faders, buttons, XY, preset pads, the GO and Back of the cues), which change parameter values (they enter the history), the black, the cues, the screen choice of the outputs, the preview and full screen, and the **Create a game panel** button when the project has no panel. This is the only documented exception to the lock: it adds a panel, never a node or a link. Since Undo is refused in the view, the creation first asks for a confirmation; to remove the panel afterwards, go back to the editor (F10). The padlock in the bar reminds you of this. To change the graph, the mapping or MIDI learn, go back to the editor with F10.

## A typical concert

**Before, in the editor.**

1. Build the scene: the nodes, the outputs (see [Output and performance](../sortie-performance/)).
2. Capture your presets in **Presets and cues**, then build the cue list with **+ Cue**.
3. Build your panels with the widgets you need, and the preset pads. If the project has no panel, the view offers the game panel.
4. Connect the controller and learn the controls: the pads, GO, the useful faders.
5. Save the project.

**On the day, on site.**

1. Connect the projector, then set the **Screen Output** node to its screen and go fullscreen (**F11**).
2. Open the performance view (**F10**). Check in the bar that the frame rate (fps) stays steady, and watch the GPU cost.
3. If the project has several outputs, choose the one to show in the **Output** list.
4. Try a few pads and GO, then go back to black (**B**) to check the fade.

**During the set.**

- Move forward with **Space** or with the GO of your controller. Go back with **Backspace** if needed.
- Trigger a precise state with the pads (keys **1** to **9**, or your controller).
- Use **B** for cuts and silences, and **Cut** for a hard cut.
- Do not change the graph or MIDI learn during the set: they are locked. Settings are played directly in the panels, in play mode.

**After the set.** Go back to the editor with **F10** and save the project.

## Next

- [Presets and cues](../presets-et-cues/) for fades and the cue list.
- [Output and performance](../sortie-performance/) for sending to the projector and for frame rate.
