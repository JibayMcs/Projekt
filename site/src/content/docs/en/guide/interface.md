---
title: The interface
description: Panels, shortcuts, undo and save.
sidebar:
  order: 4
---

Projekt is made to be played live: almost everything is a mouse move away, without opening a menu.

## The areas of the screen

- **The menu bar** at the top: File, Edit, View, Help, Component, Projection, Output. Keyboard shortcuts are aligned on the right of each entry.
- **The toolbar**, just below:
  - play and pause project time (Space);
  - the node preview mode (All in real time, Output only, On hover, Frozen);
  - the output (fullscreen, windows);
  - what drives musical time (Ableton or the audio player), with the state of the Ableton link (waiting, connected with its tempo in BPM, port in use, unavailable);
  - the frame rate: the number of frames per second, with a green, amber or red dot.
- **The node editor**, in the center: the large space where you place and connect your nodes.
- **The left panel**: the **Library** (all nodes, by category, with a search) and the **Project tree**.
- **The right panel**: the settings of the selected node. The pin in its header keeps this node shown even if you click elsewhere. At the end of each setting row, icons: the link to a channel (see [Nodes and links](../noeuds-liens/)) and, inside a component, **Expose on component**. For a code node, it opens the code window of the node.
- **The status bar**, at the bottom: frames per second, render time, number of nodes and links, graphics card in use. When nodes are in error, an "N nodes in error" indicator appears: a click takes the editor to the faulty node.

## Reopen a recent project

The **File > Open recent project** menu lists the last 10 projects you opened or saved, the most recent one first. Hover a line to see its folder, click to open the project. The start screen, shown when the project has no node, offers the same list.

- **Remove a line**: on hover, a red cross appears at the end of the line. It removes the project from the list without deleting the file.
- **Remove everything**: **Clear list**, at the bottom of the submenu.
- **File not found** (moved, deleted, drive unplugged): the line is grayed out.

A file whose path contains a line break, or characters that are not valid UTF-8, is not added to the list.

## Three ways to add a node

1. **Tab** or **Shift+A**: search under the mouse. Type a few letters, use the arrows to choose, then Enter. The search also matches the keywords of a node: type "export", "record" or "mp4" to find the video file output, "projector" for the fullscreen output.
2. **Library** (Ctrl+B): drag the node into the editor, or double-click it to place it in the center.
3. **Drop a file**: drag a file from your file manager into the editor, and the right node is created. Dropped on a node that accepts this kind of file, it fills the file parameter of that node instead. Drop a font on a Text node.

| Dropped file | Node created |
|---|---|
| mp4, mov, mkv, webm, avi, m4v | Video |
| png, jpg, jpeg, webp | Image |
| mp3, wav, flac, ogg, m4a, aac | Audio Player |
| gltf, glb | glTF Import |
| projekt | the project opens |

## Shortcuts to know

Press **F1** or **?** to see the full list in Projekt.

| Shortcut | Action |
|---|---|
| Ctrl+N, Ctrl+O, Ctrl+S | New, open, save |
| Ctrl+Shift+S | Save as |
| Ctrl+Z, Ctrl+Shift+Z | Undo, redo |
| Tab, Shift+A | Search and add a node under the mouse |
| Ctrl+B, Ctrl+E | Library, project tree |
| Ctrl+C, Ctrl+X, Ctrl+V | Copy, cut, paste (at the mouse position) |
| Ctrl+D | Duplicate the selection |
| Delete | Delete the selection |
| Ctrl+G, Ctrl+Shift+G | Group into component, ungroup |
| Ctrl+R | Arrange nodes from left to right |
| Shift+click | Add to the selection |
| Shift+drag | Box selection |
| Right-click drag | Box selection: select the nodes the rectangle touches (Shift: add, Ctrl: remove) |
| Ctrl+A | Select all |
| F, Home | Frame the selection, frame all |
| Mouse wheel, Ctrl+mouse wheel | Scroll, zoom |
| Space | Play or pause time (the output stays on screen) |
| F11 | Fullscreen outputs |
| F1 or ? | Help and shortcuts |

## Right-click and box selection

- **On a node**: copy, duplicate, group, pin the preview, disconnect all inputs, delete.
- **On a wire**: disconnect it, or go to the source node or the destination node.
- **Dragged on the background**: a box selection. Draw a rectangle while holding the right button: when you release it, the nodes it touches (even partly) are selected. **Shift** adds these nodes to the selection, **Ctrl** removes them. A drag that starts on a node draws no rectangle.

To add a node, a note or a frame, to paste or to arrange everything, press **Tab** or **Shift+A**: the node search opens under the mouse. Its last lines offer these actions, like the **Edit** menu.

## Undo, redo

Every action (move, connect, adjust, delete, paste) is undone with **Ctrl+Z** and redone with **Ctrl+Shift+Z**. A group of nodes moved in one go is undone in one go. The **Edit** menu does the same.

Example: you delete three nodes by mistake. Ctrl+Z, and they come back with their links.

## Save

- **Ctrl+S**: save to the current file. If the project has no name yet, Projekt asks where to put it.
- **Ctrl+Shift+S**: save under another name.

### Closing Projekt

If you close the main window (or press Ctrl+Q) with unsaved changes, Projekt asks: **Save**, **Don't save**, or **Cancel**. The same question comes before **New** and **Open**.

- It names what is not saved: the project, the scene, or both. **Save** writes each one to its own file; a project that has no file yet opens "Save as" first.
- What you are still typing (code, note, frame, node name) counts as a change and is saved with the rest.
- If the save fails, Projekt stays open and the question shows the error. Canceling the file explorer keeps it open too.
- **Don't save** really drops these changes: they do not come back at the next start.

Video recordings in progress are closed before Projekt quits (see [Record and export video](../enregistrer-exporter-video/)).

### After an abrupt stop: the recovered session

Projekt keeps an automatic copy of your work, without touching your files. If it stops before you saved (crash, power cut), the next start reloads that work and shows a "recovered session" message with the file name: **Ctrl+S** to keep it, or **File > Open** and **Don't save** to go back to the file.

A **Recovered session** window appears when that work belongs to another project than the one opening, for example after a double click on another `.projekt` file, or when it comes from a second Projekt window open at the same time: **Take back** opens that work, **Discard** deletes it, **Later** asks again at the next start. If the document on screen is modified, save it before taking the session back.

### Scenes

While a scene is loaded (see [Playing live](../jouer-en-live/)), **Ctrl+S** saves the scene to its file, and the main project to its own if it was changed. A scene is never saved over the main project file. A scene change is refused while there are unsaved changes.

The changes of a scene are also copied aside. After an abrupt stop, a **Recovered scene** window offers to **Take back** these changes, to **Discard** them, or to decide **Later**. It comes back when the project or the scene concerned opens. The scene file only changes when you save.

The video, image and audio files of the project are found through a path **relative to the project** when they are in the same folder. So keep your media next to the `.projekt` file: you will be able to move the whole folder to another computer.

## Browse for files

Every file or folder path has a **Browse…** button: it opens the file browser of your system, and the chosen path fills the field. This is the case for fonts, the recording folder, the subtitle file, the audio file of a player, Ableton scenes and the Projekt executable in the Projekt Link plugin. **File > Open** and **Save as** use the same browser.

- The file browser runs separately: the interface stays usable while it is open. Only one browser is open at a time.
- If the file is in the project folder, the path is kept **relative**: the project stays portable.
- The field stays editable: you can also type or paste a path.

On **Windows** and **macOS**, the file browser is always available. On **Linux**, you need the **xdg-desktop-portal** service (its FileChooser interface) or the **zenity** program. Without either one, Projekt shows "File browser unavailable" and you type the path by hand.

## Notes, frames and components

- **Note and frame** (at the bottom of the Tab or Shift+A search, or in the Edit menu): a text and a colored frame to help you find your way. Moving a frame takes the nodes it covers with it.
- **Component**: a box that contains other nodes. Select some nodes and press **Ctrl+G**. Double-click the title to go inside, Esc or Backspace to go out. It keeps a large project readable.

## Notifications

Messages (done, warning, error) appear at the bottom right and disappear on their own. Click them to close them.

## Next

[Nodes and links](../noeuds-liens/).
