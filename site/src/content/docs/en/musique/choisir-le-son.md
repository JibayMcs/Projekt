---
title: Choose what Projekt listens to
description: "System output, specific output, microphone or file: set the source of the Audio Analysis node, with troubleshooting."
sidebar:
  order: 2
---

The **Audio Analysis** node plays nothing by itself (except with the File source): it **listens**. Everything is set in the **Sound to analyze** list of its panel.

## The choices in the list

### Sound played by this computer

- **`system output`**: everything your computer plays on its default output (speakers, headphones...). This is the default setting. On Windows, it is the loopback of the default output.
- **`output: <name>`**: a specific output, for example a USB audio interface. Projekt captures what is played **on that output**. See [External sound card](../carte-son-externe/).

### Inputs (microphone, sound card)

- The default system input.
- Each available input: microphone, sound card input.

### Audio file

The **Audio file…** choice switches the node to the File source: it analyzes an mp3, wav, flac or ogg file.

## Listen to an output or a microphone

1. Select the **Audio Analysis** node.
2. In **Sound to analyze**, choose the output or input you want.
3. Play some music (or speak into the microphone).
4. Watch the **level meter** below the list: it moves with the captured sound.

The list updates by itself every 5 seconds: plugging in a sound card makes it appear.

If the chosen device is unplugged or renamed, the panel shows "(unavailable)" and the node reports an error. Projekt tries to open it again every 2 seconds: plug it back in and it works again, or choose it again in the list.

If you have two devices with the same name (two identical cards), the second one appears as `output: <name> (2)`, the third as `(3)`, in a stable order.

## Analyze a file

1. In **Sound to analyze**, choose **Audio file…**.
2. Click **Browse…** and choose your mp3, wav, flac or ogg file. If it is in the project folder, the path stays relative: you can move the project around.
3. Set the transport:

| Setting | Effect |
| --- | --- |
| `playing` | plays the file, or pauses it |
| `loop` | starts again at the beginning when the file ends |
| `muted` | analysis only, **no sound**: an internal clock moves the file forward |

Without `muted`, the file plays on the **default audio output** of the computer and the analysis follows that sound. Decoding runs in the background: the picture is never blocked. A missing or unreadable file shows an error on the node.

When no sound card is available, the node works as in muted mode and says so.

:::note
With the File source, only the seven analysis channels are published. To also get the tempo, the beats and the position, use the [Audio Player](../lecteur-audio/).
:::

## The level meter does not move

The level meter appears with the Device source. If Projekt opens the device but picks up no sound for 4 seconds, it shows "no sound picked up for 4 s". It is an invitation to check, not necessarily a failure: an output where nothing is playing stays silent.

Go through this list in order:

1. **Is the music really playing?** Check the volume, and that the player is not paused.
2. **Is it the right output?** If the music goes through an external sound card and you chose `system output`, Projekt hears nothing: choose `output: <card name>`. See [External sound card](../carte-son-externe/).
3. **Does the player send its sound to that output?** Projekt listens, it does not reroute anything. Set the output in VLC, your browser or Ableton.
4. **Microphone: is it the right input?** An empty or "default" input follows the Windows setting.
5. **Does the name show "(unavailable)"?** The device was unplugged or renamed. Plug it back in, then select it again.
6. **Is the level too low?** Raise the `gain` of the node (up to 8). The "no sound" alert measures the sound **before** the gain: if it stays, nothing reaches Projekt.
7. **Try the File source with `muted`.** If the picture reacts, the analysis works and the problem comes from the choice of output.

## Choosing the right source in short

| Situation | Recommended source |
| --- | --- |
| I play music on my computer | `system output` |
| My music plays through an external audio interface | `output: <card>` |
| I want to react to a microphone or a line input | the matching input |
| I want to test without playing anything | File + `muted` |
| I want the tempo and the position in the track | [Audio Player](../lecteur-audio/) |
