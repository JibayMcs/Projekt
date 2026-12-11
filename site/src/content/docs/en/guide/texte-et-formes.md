---
title: Text and shapes
description: "Show a title with the Text node and draw geometric shapes with the Shape node."
sidebar:
  order: 13
---

Two nodes without inputs that produce an image: a title and a shape. They are raw material, to dress up afterwards with a **Bloom**, a **Mirror** or a **Composite**.

## Text

The **Text** node (`texture.text`) shows a text, on several lines if needed.

| Parameter | What it does |
|---|---|
| `text` | the text to show |
| `font` | the name of an installed font (empty: the default font) |
| `size` | the height, as a fraction of the image |
| `line_spacing`, `align` | line spacing and alignment (Left, Center, Right) |
| `position` | where the text sits, from 0 to 1 |
| `color` | the color |
| `outline_width`, `outline_color` | the outline |
| `shadow_offset`, `shadow_color` | the drop shadow (invisible while its color is transparent) |

To choose a font on your disk, click **Browse…** next to `font`: the path stays relative when the font is inside the project folder. The **Built-in font** button goes back to the default font. You can also drag a font file onto a Text node.

The background is transparent: put the text over another image with a **Composite**.

## Shape

The **Shape** node (`texture.shape`) draws a Circle, a Rectangle, a Regular polygon, a Star or a Ring (`shape`).

- `size` and `position` place the shape, `rotation` turns it.
- Depending on the shape: `corner_radius` (rounded rectangle), `sides` (number of sides), `sharpness` (points of the star), `ring_width` (thickness of the ring).
- `fill` and `fill_color` for the fill, `outline_width` and `outline_color` for the outline, `softness` to soften the edges.

## Example: a title over a pulsing shape

1. Add a dark **Gradient**, then a **Text** "MY SET" (`size` 0.18, `color` yellow, `outline_width` 0.01).
2. Connect the Gradient to the `bottom` input of a **Composite** and the Text to `top`.
3. Add a **Shape** set to Ring and connect it to a second **Composite**, on top of the first one.
4. Bind the `size` of the Shape to the `bass` channel of an **Audio Analysis**: the ring swells on every bass hit.
5. Connect the result to **Screen Output**.
