---
title: 3D particles
description: "Up to a million particles on the graphics card: emission, forces, collisions, rendering as points, sprites, trails or meshes."
sidebar:
  order: 32
  hidden: true
---

The **3D Particles** node (`geometry.particles`) simulates particles on the graphics card, up to a million. Its output is a geometry: link it to a **Render 3D**, alone or with other objects.

## First jet

1. Add **3D Particles**, link its output to `object1` of a **Render 3D**, then to the screen output.
2. Set **Rate** (births per second), **Lifetime**, **Initial speed**, **Cone half angle** and **Gravity**.
3. **Burst** adds **Particles per burst** on each rising edge: bind it to a kick.

Particles are born from a shape (point, sphere, box, disc) or from a geometry linked to `emitter`: its surface, vertices or points, with its color (**Color inherited**) and normals (**Speed along the normal**) if you want. Move a linked emitter with **3D Transform**. When rate and lifetime ask for more than the **Maximum number of particles**, the oldest ones are replaced and the node warns you.

## Forces and collisions

Chain **Particle Force** and **Particle Collider** nodes through their `forces` input, in any order, up to the `forces` input of 3D Particles. Another geometry node inserted in the chain puts the next node in error.

| Force | Effect |
|---|---|
| Point or line attractor | pulls to a point or an axis (negative strength: pushes away) |
| Vortex | turns around the axis; add a line attractor and drag to hold them |
| Wind | brings the velocity towards a direction |
| Turbulence | swirling motion |
| Spring | brings back to the birth position |
| Velocity field | follows the image linked to `field`, for example the `velocity` output of a [Fluid](../simulations/) (same format on both sides) |
| WGSL code | your own force, `fn force(p: Particle) -> vec3<f32>` |

A force can be limited to a sphere, a cylinder or a box, with a falloff to the edge. **Strength** is the setting to bind to a kick or a macro.

**Collisions** are a plane, a sphere or a box, with **Bounce**, **Friction**, **Distance to the surface**, **Hold the particles inside** and **Kill on contact**. There is no collision with an arbitrary mesh nor between particles.

Limits per system: 16 forces, 16 colliders, 4 velocity fields, 4 different codes. Loops in your code are [guarded](../shader/#endless-loops) (2,048 iterations per particle and per step).

## Rendering

- **Hard points** or **Soft sprites**, **Additive** or **Alpha** blending.
- **Tint at birth** and **at the end of life**, size at birth and at the end, fade in and out. The `gradient` input colors by age (left to right).
- The `sprite` input replaces the disc with your (square) picture.
- **Stretch along the velocity** draws trails.
- **Sort back to front** for alpha sprites (a million at most per object).
- A geometry linked to `instance` is drawn instead of each particle: a million lit cubes, oriented along their velocity. These meshes cast and receive shadows; sprites and points do not.

On a laptop RTX 4070 at 1920 x 1080, a million particles cost about 0.5 ms to simulate (1.5 ms with forces and collisions) and 3 to 8 ms to draw as sprites; 18 ms with one cube per particle. Large overlapping particles cost much more.

## What accepts particles

**3D Transform**, **Material**, **Instances** and **Render 3D**. Other geometry nodes (Merge, deformers, point nodes...) refuse particles with a message.
