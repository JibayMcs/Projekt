---
title: Write a shader
description: Create your own effect with the Shader (WGSL) or GLSL node, with short examples.
sidebar:
  order: 6
---

A **shader** is a small program that computes the color of every pixel of the image. Projekt has two nodes for it: **Shader** (WGSL language) and **GLSL** (GLSL language). Both work the same way. Choose the one you know, or WGSL if you are starting from scratch.

You don't have to write code to use Projekt. But a few lines open up a lot of possibilities.

## The basic rule

Your code defines **an `image` function**. Projekt calls it for every pixel and expects a color back.

```wgsl
fn image(uv: vec2<f32>, t: f32) -> vec4<f32> {
    return vec4<f32>(uv, 0.0, 1.0);
}
```

- `uv`: the position of the pixel. `(0, 0)` is the top left corner, `(1, 1)` the bottom right corner.
- `t`: the time, in seconds.
- The result is a `vec4` color: red, green, blue, opacity, each from 0 to 1.

This is the code of a new node: it draws a red and green gradient.

## What you have at hand

| Name | What it is |
|---|---|
| `p1` to `p16` | sixteen number settings, the ones in the right panel (**Parameter 1** to **Parameter 16**) |
| `c1`, `c2` | two colors, adjustable in the panel (**Color 1**, **Color 2**) |
| `a`, `b`, `c`, `d` | the four incoming images (optional inputs) |
| `sample_texture(a, uv)` | reads the color of image `a` at position `uv` (`b`, `c` or `d` work the same way) |

Since `p1` to `p16` are normal parameters, you can **modulate** them (see [Nodes and links](../noeuds-liens/)): this is how a shader reacts to music.

Parameters `p9` to `p16` and inputs `c` and `d` add to the others without changing anything: a shader written with `p1` to `p8` and `a`, `b` still works the same way.

### Bind a color to a channel

Each color (`c1`, `c2`) can be bound to a channel like a number setting, but **component by component**: the link icon at the end of the color row opens a menu with one submenu per component, **R**, **G**, **B** and **A**. A bound component takes the value of the channel (scaled and offset, see [Nodes and links](../noeuds-liens/)), and the others keep the chosen color. To animate only the green of **Color 1** with an LFO, bind **G** to that channel; the chosen color stays the starting point for R, B and A.

A color already bound as a single block (old projects) keeps its whole binding, which you remove with **Unbind** on its line.

## Example 1: animated rings

```wgsl
fn image(uv: vec2<f32>, t: f32) -> vec4<f32> {
    // Distance from the pixel to the center of the image.
    let d = distance(uv, vec2<f32>(0.5, 0.5));
    // A wave that moves forward over time; p1 shifts it.
    let v = 0.5 + 0.5 * sin(d * 24.0 - t * 2.0 + p1 * 6.28);
    // Mix of two adjustable colors, following the wave.
    return mix(c1, c2, v);
}
```

1. Add a **Shader** node (Tab, type `shader`).
2. Open the code editor with the code icon in the node header, or with the **Open code editor** button in the right panel. Paste the code into the window that opens.
3. Connect the `output` of the Shader to a **Screen Output**.
4. Change **Color 1** and **Color 2**: the rings change color. Turn **Parameter 1**: they shift.

## Example 2: change an existing image

Here the shader receives an image on input `a` and tints it.

```wgsl
fn image(uv: vec2<f32>, t: f32) -> vec4<f32> {
    // Read the incoming image.
    let src = sample_texture(a, uv);
    // p1 sets the strength of the tint (0 = none, 1 = full).
    let teinte = mix(src.rgb, src.rgb * c1.rgb, p1);
    return vec4<f32>(teinte, 1.0);
}
```

Connect a **Video** or a **Noise** to input `a`. Turn `p1` from 0 to 1.

## Example 3: a trail with feedback

The shader can read the previous frame if you connect the output of a **Feedback** node to its input `b` (see [Video, 3D scene, feedback and datamosh](../video-3d-datamosh/)). We keep 94% of the old image and add the new one:

```wgsl
fn image(uv: vec2<f32>, t: f32) -> vec4<f32> {
    let nouveau = sample_texture(a, uv);
    let ancien = sample_texture(b, uv);
    return vec4<f32>(max(nouveau.rgb, ancien.rgb * 0.94), 1.0);
}
```

## The code editor

You write code in a dedicated window, for WGSL as well as GLSL. It opens with the code icon in the node header (tooltip "Edit code") or with the **Open code editor** button in the right panel, which also shows the compilation status.

- **Docked window**: it opens in the editing area, at about 60% of its size. You can resize it, and move it within this area by dragging its title bar (the line with the name and the icons), and Projekt keeps its size and position during the session. Several nodes can have their window open at once.
- **Detached window**: the icon in the title bar pops it out into a separate window that you can place on another screen. The reattach icon puts it back into the editing area. The close button of the separate window reattaches it without closing the code; the cross in the title bar closes the window.
- **Keyboard**: keys typed in the window go to the code. Tab, Delete, Shift+A or F do not trigger graph shortcuts.

In the editor:

- **Highlighting**: keywords, types, functions and numbers each have their color, and line numbers are shown on the left.
- **Live errors**: shortly after your last keystroke, the code is compiled. An error is underlined with a wavy line and marked in the left margin; hover over it to read the message, or open the error list and click a line to jump there.
- **Completion**: **Ctrl+Space** suggests the keywords, types, functions and variables of the node (`p1`, `c1`, `a`...). Arrows to choose, **Enter** or **Tab** to accept, **Esc** to close.
- **Comments**: **Ctrl+/** comments or uncomments the selected line or lines.
- **Search**: **Ctrl+F** opens the search in the code, with the results and the Previous and Next buttons.
- **Comfort**: **Tab** indents, **Shift+Tab** unindents, the next line keeps the indentation, and parentheses, square brackets and curly braces close automatically.

## If the code has an error

Rendering does not stop. The node shows the error message, with the line number in **your** code, and keeps its last valid image. Fix the line: the image starts again.

A common mistake: forgetting the `;` at the end of a line, or writing `0` instead of `0.0` (WGSL wants a decimal point for floating point numbers).

## The same effect in GLSL

The **GLSL** node also expects an `image` function, with GLSL syntax:

```glsl
vec4 image(vec2 uv, float t) {
    float d = distance(uv, vec2(0.5));
    float v = 0.5 + 0.5 * sin(d * 24.0 - t * 2.0 + p1 * 6.28);
    return mix(c1, c2, v);
}
```

The names are the same: `p1` to `p16`, `c1`, `c2`. To read an incoming image, write `texture(iChannel0, uv)` for input `a`, `texture(iChannel1, uv)` for `b`, `texture(iChannel2, uv)` for `c` and `texture(iChannel3, uv)` for `d`. Other names from Shadertoy exist too: `iTime` (the time), `iResolution` (the size of the image), `iDt` (the time since the previous frame).

If you have Shadertoy code, the function `void mainImage(out vec4 fragColor, in vec2 fragCoord)` is accepted too: paste it as is.

## Going further

The `examples/v3/demo.projekt` project contains a complete shader, "Ondes" (waves), that you can read and edit. See [Included examples](../exemples/).
