---
title: MIDI and OSC controllers
description: Drive the picture with a MIDI controller or an OSC app, and send values to other software.
sidebar:
  order: 6
---

Without going through Ableton, Projekt receives the moves of a MIDI controller (knobs, pads, keyboard) or the messages of an OSC app (TouchOSC, Max, a phone). They become **channels**, which you can use like any modulation.

## MIDI In

The **MIDI In** node (`channels.midi_in`) reads a MIDI device.

| Parameter | What it does |
|---|---|
| `device` | the device to read (empty: the first one found) |
| `channel` | the MIDI channel, 1 to 16 (0: all) |
| `learn` | learning: the next controller you move is remembered |
| `learned_cc` | the number of the remembered controller (-1: none) |

Published channels: `cc_<n>` for each controller received (0 to 1, for example `cc_74`), `note`, `velocity` and `gate` (1 while a key is held), `pitch_bend`, `mod_wheel`, and `learned` (the value of the remembered controller).

**Example: a knob on the bloom.** Add a **MIDI In** node, check `learn`, turn the knob: `learned_cc` takes its number. Uncheck `learn`, then bind the `intensity` parameter of a **Bloom** to the `learned` channel (scale 4 to go up to 4).

## OSC In

The **OSC In** node (`channels.osc_in`) listens on a UDP port (`port`, 9000 by default). Each address received becomes a channel: `/fader/1` becomes `fader_1`. The `filter` parameter only keeps the addresses that start with this text.

In the OSC app, send to the IP address of the computer running Projekt, on the chosen port.

By default, the port only listens on this computer (`127.0.0.1`): only an app running on the same computer can drive the visuals. For a tablet or a phone on the local network, turn on **Listen on the local network** (`network`). The port then listens on all interfaces, and any device on the local network can send messages: only turn this option on in a network you trust. If the port is already in use, Projekt tries again every two seconds instead of on every frame.

## OSC Out

The **OSC Out** node (`channels.osc_out`) sends the channels of its input to `host` and `port`, with `prefix` in front of each address (for example `/projekt/bass`). It only sends when a value changes, and at most `max_rate` times per second. Handy to drive other software with the channels of an **Audio Analysis** node.

:::note
OSC ports are separate from ports 47810 and 47811, which are reserved for Projekt Link and the MCP server.
:::
