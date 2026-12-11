---
title: External sound card
description: 'Analyze the music that plays through a USB audio interface, with "output: <card>".'
sidebar:
  order: 3
---

Do you send your music to an **external sound card** (USB audio interface, dedicated output card) while the default Windows output stays on something else (speakers, headphones, HDMI screen)? In that case, the default `system output` setting does not see your music. The solution is `output: <card name>`.

## How it works

Projekt captures, in "loopback", **what is played on a specific output**. It sends no sound to the card: it only listens. The music player (or Windows) is the one that must send the sound to the card.

## Step by step

1. **Check that Windows sees the card**: Settings, System, Sound. The card must appear in the outputs.
2. **Open the project in Projekt** and select the **Audio Analysis** node (Device source).
3. **Open the "Sound to analyze" list** and, in the "Sound played by this computer" group, choose **`output: <name of your card>`**.
4. **Send the music to the card**: in VLC, your browser, Ableton or anything else, set the audio output to the card. Windows does not reroute anything by itself.
5. **Play the music** and watch the **level meter** in the panel: it should move. The channels (`bass`, `bass_attack`...) come alive, and the picture reacts.

The name in the list is the one Windows gives to the output (for example "Speakers (card name)"). If two cards have the same name, the second one appears with `(2)`.

## Remember

- `system output` follows the **default** Windows output. It does not see the card if it is not the default output. That is exactly why `output: <name>` exists.
- If the card is the default Windows output, `system output` works too.
- If you change cards, choose the new one in the list.
- When the node shows the alert "no sound picked up for 4 s on output: ...", check that the music really goes to this card.

## Troubleshooting

| Symptom | Likely cause and solution |
| --- | --- |
| The level meter stays at zero | The music does not play through this card. Set the output of the player to the card. |
| The card is not in the list | Windows does not see it: check the cable and the drivers. The list refreshes every 5 seconds. |
| The name shows "(unavailable)" | The card was unplugged or renamed. Plug it back in, then choose it again in the list. |
| It used to work, nothing since a hardware change | The name of the output has changed: pick the right entry in the list again. |
| The picture reacts weakly | Raise the `gain` of the node, or lower the `smoothing`. |
| I do not want to depend on the card | Use the File source, or the [Audio Player](../lecteur-audio/). |

:::tip
To test without external music: switch the node to the File source with `muted`. If the picture reacts, the analysis works, and the problem comes from the choice of output.
:::

## Ableton with ASIO

If Ableton Live (or other music software) sends sound to the card through an **ASIO driver**, this sound **bypasses the Windows mixer**: the "system output" or "output: <card>" capture (loopback) does not see it, and the level meter stays at zero although you can hear the music. Three solutions:

1. **Card input, cable loop**: connect an output of the card to one of its inputs with a cable (OUT to IN), send the Ableton music to that output, then choose the **card input** (for example "IN 1-2 (...)") in the "Sound to analyze" list.
2. **Windows driver instead of ASIO**: in Ableton, choose the WASAPI or MME driver (at the cost of higher latency): the loopback then sees the sound.
3. **Ableton source (Projekt Link)**: the Projekt Link FX plugin analyzes the sound directly inside Ableton, without going through the card. This is the simplest solution, detailed below.

## Ableton with ASIO: analyze the sound inside Ableton

With an ASIO driver, Projekt cannot hear Ableton through the sound card. The solution: let the **Projekt Link FX** plugin analyze the sound **inside Ableton** and send the result to Projekt. The card driver then no longer matters, and the values are the same as with the other sources (same computation).

1. **Reinstall the plugin**: the analysis needs the version of Projekt Link that ships with this version of Projekt. Run the Projekt Windows installer again and check the **"Plugin VST3 Projekt Link"** box (the installer is in French), then restart Ableton (or rescan the plug-ins).
2. In Ableton, **put Projekt Link FX** on the **Master** track (the whole song) or on a specific track (drums, bass...). It lets the sound through unchanged and analyzes it at the point where it sits.
3. **Choose its slot** (**Slot** parameter, 1 to 16). Keep its **Audio analysis** parameter on (it is by default).
4. In Projekt, on the **Audio Analysis** node, open the **"Sound to analyze"** list and choose, in the **"Ableton (Projekt Link)"** group, the line of your slot ("Ableton, slot 1", with its name if you named it).
5. Start playback: the channels move. The **Smoothing** and **Gain** of the node apply as usual.

:::note
If the node shows "waiting for the Projekt Link FX plugin on slot N", no plugin sends an analysis on this slot: check the slot of the plugin, that it really is Projekt Link FX (not Notes or Master) and that its "Audio analysis" parameter is on. If the message says that the plugin on the slot "sends no analysis", reinstall the plugin (step 1).
:::

When a silent source is waiting for sound while Ableton is connected, the "no sound picked up" alert of the node suggests this source directly.

## Send a log

Projekt writes a log in its configuration folder: `~/.config/projekt/logs/projekt.log` on Linux, `%APPDATA%\projekt\logs\projekt.log` on Windows. It rotates by itself (5 files of 2 MB: `projekt.log`, `projekt.log.1`... `.4`), each line has a timestamp (UTC), and each session starts with the version, the system, the graphics card and its backend, and the open project.

- **Help menu, "Open log"**: opens the folder with the system file manager. Attach `projekt.log` to your message.
- **Help menu, "Copy audio diagnostics"**: copies the audio part to the clipboard (audio hosts, devices and their formats, chosen source, xruns, received level): paste it into your message.
- **Level of detail**: the `PROJEKT_LOG` environment variable (`error`, `warn`, `info` by default, `debug`, `trace`, `off`).

The log contains nothing sensitive: no project content, no keys, no environment variables. The user name in paths is replaced with `~` (Linux) or `%USERPROFILE%` (Windows).

What the log says about audio: at each startup and each source change, the list of hosts (WASAPI, ASIO if present, ALSA, PulseAudio, PipeWire), of input and output devices (exact name, default format, default device), the default system output, the device actually opened with its format, opening errors, the number of **xruns** (buffer overruns, temporary: they do not close the stream), and every 10 s the received level. If an output captured in loopback receives only digital silence for more than 10 s, a warning explains the ASIO case above.

## A project received from another computer

In a project that comes from somewhere else, the analysis nodes often listen to the `system output`. If your music plays through an external card, set their `device` to `output: <card name>`.
