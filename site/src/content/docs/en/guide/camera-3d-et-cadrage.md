---
title: "3D camera and framing"
description: "Place the camera of a 3D scene by flying or orbiting, save viewpoints, animate the camera with keyframes and set the roll."
sidebar:
  order: 31
---

The **3D Camera** (node `channels.camera3d`) describes where the camera of a scene is: its azimuth, elevation, distance, field of view, the point it looks at and its roll. These are channels: you can modulate them like any other setting. The **Framing** window lets you place the camera by moving through the scene, instead of typing values.

This page adds to [3D: shapes, text and materials](../3d-formes-texte-materiaux/) and [Shadows, environment and 3D projections](../ombres-environnement-projections-3d/).

## Open the Framing window

Click a **3D Render**, **3D Relief**, **Lidar** or **3D Camera** node: its settings panel shows the **Framing** button (camera icon). The window opens next to the editor. Its **Maximize window** button makes it fill the screen.

What the window writes to depends on the node you opened it from:

- **A 3D Camera connected to the `camera` input of a 3D Render**: the camera receives the values. The **Writes to** line says so.
- **A 3D Render without a 3D Camera**: its own camera settings are written.
- **A parameter bound to a channel**: navigation does not change it. A warning lists these parameters.

A whole gesture, from click to release (or a burst of mouse wheel notches), is undone with a single **Ctrl+Z**, with the mouse outside the view: while the mouse is over the view, Projekt's Ctrl shortcuts are off, because Ctrl slows down flying.

## Gizmo

At the top right of the view, the gizmo works entirely with the mouse, without any shortcut:

| Element | Effect |
|---|---|
| Axis ball, dragged | Turn around the target |
| Click on an axis (X, Y, Z or their opposite) | Look along this axis: front, side or top view |
| Eye, dragged | Look around from the camera without moving it: pan left and right, tilt up and down |
| Hand, dragged | Move the camera and its target in the screen plane |
| Magnifier, dragged up or down | Move closer to the target or away from it |
| Circular arrow, dragged left or right | Tilt the horizon (roll) |

Each drag is undone with a single **Ctrl+Z**. The gizmo hides while you fly.

## Fly mode

Flying works like in Blender or Unreal.

| Action | Effect |
|---|---|
| Left-click in the view | Start flying: the cursor is captured and hidden, the mouse steers the view |
| **Esc** or right-click while flying | Stop flying |
| Hold the left button | Fly only while the button is held |
| **W A S D** (QWERTY) or **Z Q S D** (AZERTY) | Move forward, left, back, right |
| Space | Go up |
| Shift | Go down |
| **Q / E** (QWERTY) or **A / E** (AZERTY) | Roll: tilt the horizon left or right |
| Mouse wheel, while flying | Change the speed |
| Hold Ctrl | Move five times slower |

Keys are read by their position on the keyboard: the physical key counts, not the letter printed on it. The distance to the target is kept while flying. Movement starts at a quarter of the speed, for small adjustments, and reaches full speed after holding a key for a second and a half; going up and down happens at half speed. It follows elapsed time, so it stays the same even if the frame rate drops.

You can also set the **Speed** in the right column, in scene units per second. **Sensitivity** sets how many degrees you turn per point of mouse movement, for looking and orbiting.

## Orbit mode

Orbit turns around the target, like in Blender.

| Action | Effect |
|---|---|
| Middle-button drag, or **Alt** + left-button drag | Turn around the target |
| Shift + middle-button drag, or **Alt + Shift** + left-button drag | Pan: move the target |
| Mouse wheel | Zoom in or out |
| **F** | Recenter: move the target back to the origin (0, 0, 0), without changing the direction or distance |

In the view, a line at the bottom left reminds you of the main shortcuts. The **? Controls** icon, above the view, shows the details on hover.

## Viewpoints

A viewpoint saves the complete position of the camera so you can go back to it in one click. It is stored in the 3D Camera, with its name.

1. Place the camera, then click **Save view**. If you typed no name, the view is called "View 1", "View 2"…; otherwise it takes the name in the **View name** field.
2. Click a view to go there. **Fade** sets how long the move takes, in seconds: 0 jumps straight to the view.
3. The pencil renames a view (Enter to confirm), the trash can deletes it.

The fade follows a soft curve: the camera slows down as it arrives.

## Keyframes: animate the camera

A path records the camera at moments of the project. The 3D Camera plays it while time is running.

1. Move the project time where you want it (Space to play or pause time, the output stays on screen).
2. Place the camera, then click **Keyframe**. It sets a keyframe at the current time, with the current settings. A keyframe already at this time is replaced.
3. Repeat for the next moments. Between two keyframes, the camera moves from one position to the other.
4. **Go to this time** returns to the time of the keyframe, and **Delete this keyframe** removes it.

Before the first keyframe and after the last one, the camera keeps the value of the closest keyframe. Each keyframe also stores the interpolation of the segment that starts from it: linear by default, smooth or constant. The window sets linear keyframes; the other modes are set in the text of the **Path** parameter.

When a path drives the camera, navigation is only a **preview** until you set a keyframe: a message says so, and **Back to the path** gives control back to the animation. Navigation without a keyframe is not saved.

If the node you opened has no 3D Camera, Projekt offers to create one. It is connected to the `camera` input of the node, set to the current view, and the first keyframe is added to it.

## Roll

Roll tilts the horizon, like a camera leaning to one side. There are two ways to set it:

- while flying, with **Q / E** (or **A / E** on AZERTY);
- on the `roll` channel of the 3D Camera, to modulate or animate it with modulation or a path.

Viewpoints and keyframes keep the roll along with the rest of the position.

## The channels of the 3D Camera

| Channel | Role |
|---|---|
| `azimuth` | Angle around the target, in degrees |
| `elevation` | Height above the target, in degrees |
| `distance` | Distance from the target |
| `fov` | Field of view |
| `target_x`, `target_y`, `target_z` | The point looked at |
| `roll` | The tilt of the horizon |

The Framing window does not write a parameter that is bound to a channel, and a warning tells you. If the `camera` input of a 3D Render is connected to a node that is not a 3D Camera, its channels replace the settings written here, and the window tells you that too.

## Example: a camera move around a shape

1. Add a **3D Render** with a shape (a torus, for example) and a **3D Camera** connected to its `camera` input.
2. Open **Framing** from the 3D Camera. Fly to an overview, then click **Keyframe** at `0 s`.
3. Move the time to `4 s`, turn around the shape with the middle button, then click **Keyframe**.
4. Play the project: the camera turns from the first view to the second.

## Next

[Nodes and links](../noeuds-liens/) explains how to make a setting move with modulation, and [Video, 3D scene, feedback and datamosh](../video-3d-datamosh/) shows the 3D scene in a complete example.
