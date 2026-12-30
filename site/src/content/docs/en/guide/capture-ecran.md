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
| `portal`, `portal: 2` | Linux: what you choose in the sharing window of the system |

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
- **Linux with Wayland**: only the system can give access to the screen. An empty source, `portal` or a screen opens the sharing window of the desktop; `window:` only reaches apps that go through XWayland.
- **Windows**: screens and windows. Protected videos appear black. The Windows version has not been tried on a real machine yet.

### The sharing window (Wayland)

It opens **once** when the node is activated. The choice is remembered on your computer (never in the project) and given back at the next start when the desktop allows it. A refusal, or sharing stopped from the desktop, is final: turn `active` off and on again, or change the source, to be asked again. You need `xdg-desktop-portal` with the module of your desktop, and PipeWire; without them the node shows an error and the rest of Projekt works. On a still screen the `fps` channel drops to 0: that is normal.

:::caution[What has not been tried]
Capture through the sharing window was checked with a fake portal on an X11 session, **never on a real Wayland session**. Not tried: the real sharing window (GNOME, KDE Plasma, Sway, Hyprland), getting the choice back after a restart, refusing and stopping the sharing, the cursor, a resized window, a rotated screen, the frame rate in 4K, a machine without PipeWire, and Flatpak or Snap packages. Try it before a show; an X11 session remains the proven way. Not supported: DMA-BUF, HDR, screen rotation.
:::
