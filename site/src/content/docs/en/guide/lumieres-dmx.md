---
title: DMX lights
description: "Control stage lights and LEDs over Art-Net or sACN with DMX Out, and copy the colors of the image onto LED bars or matrices with Pixel Map."
sidebar:
  order: 25
  hidden: true
---

Projekt controls lights over the network, with **Art-Net 4** or **sACN (E1.31)**. Two nodes are enough.

| Node | What it does |
|---|---|
| **DMX Out** (`output.dmx`) | sends channels to the fixtures; a value from 0 to 1 becomes 0 to 255 |
| **Pixel Map** (`channels.pixel_map`) | reads the color of the image at several points |

## Example: an RGB LED bar that follows the image

1. Connect your image to a **Pixel Map**, **Line** layout, with `count` equal to the number of pixels on the bar (60 for instance).
2. Connect it to a **DMX Out**.
3. Choose the protocol, the first `universe` and the start `address` of the fixture.
4. For RGB pixels, set `last_slot` to 510: 170 pixels per universe, none split in two.

## DMX Out

| Setting | Effect |
|---|---|
| `active` | sends or not |
| `protocol` | Art-Net 4 or sACN |
| `host` | address of the device; empty: broadcast to the whole network (sACN: multicast) |
| `universe` | first universe (Art-Net from 0, sACN from 1) |
| `mapping` | **In input order**, or **By name** (`ch1`, `ch2`... give the slot of each value) |
| `address`, `last_slot` | first and last DMX channels used in the universe; beyond that, it moves to the next one |
| `sixteen_bit` | two DMX channels per value, for smoother movements |
| `rate` | maximum number of sends per second (1 to 44) |
| `priority` | sACN priority (0 to 200) |

A single node can fill up to 64 universes in a row. Avoid two nodes on the same universe: combine the channels with **Merge Channels** (`channels.merge`) instead.

Nothing is sent during a video export.

:::caution
Before you stop, set the values to 0 if you want a true blackout: with Art-Net, fixtures usually keep the last value they received.
:::

## Pixel Map

- **Line**: `count` points spread between `start` and `end`.
- **Grid**: `columns` x `rows` inside the rectangle `x`, `y`, `width`, `height`; `serpentine` reverses every other row, as many matrices are wired.
- **List of positions**: `positions`, written `x,y; x,y` from 0 to 1, origin at the top left, with a point as the decimal separator.

It outputs `r1, g1, b1, r2, g2, b2...`, up to 2048 points, one or two frames late. Each point reads a single pixel: put a **Blur** before it to average an area, and **Levels** to correct the response curve of the LEDs.

## Network

If your computer has several network cards, the broadcast goes out through the default one. Set `host` to the address of the device instead, or to the broadcast address of the lighting network (for instance `2.255.255.255` or `192.168.1.255`).
