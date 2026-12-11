---
title: Screen capture
description: "Use the picture of a screen or a window live, for example a browser or another app, with the Screen Capture node."
sidebar:
  order: 28
  hidden: true
---

The **Screen Capture** node (`texture.screen_capture`) gives you the live picture of a screen or a window: a browser, a drawing app, another visual program.

## Choose the source

Write in `source`:

| Value | What is captured |
|---|---|
| empty | the main screen |
| `screen: 2` | the second screen |
| `screen: DP-1` | the screen with this name |
| `window: firefox` | the window whose title contains "firefox" |

The info of the node lists the available sources.

## Settings

| Setting | Effect |
|---|---|
| `active` | when off, stops the capture and keeps the last frame |
| `cursor` | shows the mouse cursor |
| `max_fps` | maximum frame rate (30 by default) |
| `region_x`, `region_y`, `region_width`, `region_height` | keeps only a part, in pixels; 0 to extend to the edge |
| `fit` | fill, show all or stretch to the resolution of the node |

The `channels` output gives `fps` and `connected`.

If the window is closed or minimized, the node says so, keeps the last frame and resumes by itself when it comes back.

## Depending on your system

- **Linux with an X11 session**: screens and windows. A window hidden behind another one is still captured with common desktops.
- **Linux with Wayland**: only apps that go through XWayland can be captured; the others stay black or do not show up. To capture everything, open an X11 session ("GNOME on Xorg", "Plasma (X11)").
- **Windows**: screens and windows. Protected videos appear black. The Windows version has not been tried on a real machine yet.
