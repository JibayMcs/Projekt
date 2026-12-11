---
title: Gamepads and network
description: "Play with a gamepad, receive and send values over WebSocket, and control Projekt from a phone or a script over HTTP."
sidebar:
  order: 26
  hidden: true
---

These four nodes bring **channels** in and out: you bind them to settings like any other modulation.

| Node | Role |
|---|---|
| **Gamepad** (`channels.gamepad`) | sticks, triggers and buttons |
| **WebSocket In** (`channels.websocket_in`) | receives values from a server |
| **WebSocket Out** (`output.websocket`) | sends channels to a server |
| **HTTP In** (`channels.http_in`) | a small server for a phone or a script |

## Gamepad

Plug in the gamepad, add the node, and that's it. `device` filters by part of the name (empty: all gamepads), `number` picks the second or third one, `deadzone` ignores the play around the center of the sticks.

Channels, at 0 without a gamepad:

- `connected`;
- `left_x`, `left_y`, `right_x`, `right_y`: from -1 to 1, right and up are positive;
- `left_trigger`, `right_trigger`: from 0 to 1;
- `button_a`, `button_b`, `button_x`, `button_y`, `button_lb`, `button_rb`, `button_back`, `button_start`, `button_guide`, `button_left_stick`, `button_right_stick`, `dpad_up`, `dpad_down`, `dpad_left`, `dpad_right`: 0 or 1.

The names follow the Xbox layout: on a PlayStation controller, `button_a` is the cross button. On Windows, only Xbox and compatible gamepads are recognized (4 at most); others need an emulator such as Steam Input or DS4Windows.

## Message format

WebSocket In and HTTP In read the same messages:

- JSON: `{"fader": 0.8, "go": true}` (`true` equals 1);
- or text: `fader=0.8; go=1`.

Names keep unaccented letters, digits and `_` (`fader/1` becomes `fader_1`). A message that only mentions some channels does not remove the others.

## WebSocket

Projekt **connects** to a server: `url` is written `ws://host:port` (encrypted `wss://` connections are not supported). Reconnection is automatic, and the last values are kept while the connection is down.

**WebSocket Out** sends a JSON object with all the channels of its input when they change, at most `rate` times per second. It receives nothing: add a WebSocket In for that.

## Control from a phone (HTTP)

HTTP In listens on `port` 9100 by default.

```sh
curl http://127.0.0.1:9100/channels -d '{"level": 0.8, "go": true}'
curl http://127.0.0.1:9100/channels
```

The first command changes the channels, the second one reads them.

By default, only the computer itself can write. For a phone, tick `network`, then send to `http://<computer address>:9100/channels` with a shortcuts app or an HTTP remote app. On Windows, the firewall asks for permission the first time.

:::caution
There is no password and no encryption: only tick `network` on a network you trust.
:::
