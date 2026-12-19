---
title: "Hands and gestures, control Ableton"
description: "Play with your hands using a Leap Motion or a camera, use the channels and gestures, then control Ableton Live over MIDI or with the Projekt Link Control plugin."
sidebar:
  order: 22
---

Projekt tracks your hands and turns them into **channels**: position, orientation, fingers, pinch, fist, swipes. These channels animate any setting in Projekt, and can be sent back to **Ableton Live** to turn a filter, launch a scene or play a note.

| Node | Identifier | Role |
|---|---|---|
| **Leap Motion** | `channels.leap_motion` | the hands seen by an Ultraleap sensor |
| **Hand Tracking** | `channels.hand_tracking` | the hands found in an image (webcam, video, NDI) by a local AI model |
| **MIDI Out** | `channels.midi_out` | sends channels as MIDI to a port |
| **Ableton Control** | `ableton.control` | sends channels to the Projekt Link Control plugin, without a MIDI port |

The two hand sources have the **same outputs, the same channels and the same common settings**: a project built with one works with the other.

## Try it without hardware

Add a **Leap Motion** or **Hand Tracking** node and tick **Demo hands (no sensor)** (`demo`). Two synthetic hands move in an 8 second loop: the left one drifts, pinches and swipes to the right, the right one makes a fist, spreads its fingers then disappears for a moment. Perfect to prepare a project at home.

Each source has two outputs:

- `output`: the channels, to bind to settings or send as MIDI;
- `skeleton`: a texture with a drawing of the hands (left hand blue, right hand orange, transparent background by default), to send into a **Blur**, a **Composite** or a **Feedback**.

To blur the skeleton into a sharp glow, give the **Skeleton background** an alpha of 1 (opaque black), then put the skeleton over its blur with a **Composite** in Add mode.

## Leap Motion

The **Leap Motion** node needs the **Ultraleap Hand Tracking** service, installed separately. Projekt loads it when the node starts; without it, the node says so and the rest of Projekt works normally.

### Install on Linux

The official Ultraleap APT repository (`repo.ultraleap.com`) has been gone since 2025. You install the **Gemini 5.17** `.deb` packages by hand, as kept by the Internet Archive. This procedure is for a 64-bit (x86_64) Debian or Ubuntu machine. Ultraleap no longer maintains it.

1. If you had added the old repository, remove it, otherwise `apt update` reports an error:

   ```sh
   sudo rm -f /etc/apt/sources.list.d/ultraleap.list
   ```

2. Download the service (about 700 MB) and the control panel into an empty folder:

   ```sh
   mkdir ~/ultraleap && cd ~/ultraleap
   base=https://web.archive.org/web/20260124060130if_/https://repo.ultraleap.com/apt/pool/main/u
   wget "$base/ultraleap-hand-tracking-service/ultraleap-hand-tracking-service_5.17.1.0-a9f25232-1.0_amd64.deb"
   wget "$base/ultraleap-hand-tracking-control-panel/ultraleap-hand-tracking-control-panel_1125862.deb"
   ```

3. Check the checksums before installing. They are those of the original files, as the archive kept them:

   ```sh
   md5sum *.deb
   ```

   | Package | Expected MD5 |
   |---|---|
   | `ultraleap-hand-tracking-service` | `9161434c093d6a4a3cbaf759929bec3c` |
   | `ultraleap-hand-tracking-control-panel` | `9c524513e915038cf7374ce99b7622ee` |

4. Install with `apt`, which adds the dependencies:

   ```sh
   sudo apt install ./ultraleap-hand-tracking-service_*.deb ./ultraleap-hand-tracking-control-panel_*.deb
   ```

5. Accept the license if the installation did not ask you to:

   ```sh
   leapctl eula
   ```

### udev rule for the sensor (f182:0003)

The original Leap Motion Controller shows up on USB with the identifier `f182:0003` (check with `lsusb`). The rule shipped with the package may not grant access rights: add your own.

```sh
echo 'SUBSYSTEM=="usb", ATTR{idVendor}=="f182", ATTR{idProduct}=="0003", MODE="0660", GROUP="plugdev", TAG+="uaccess"' \
  | sudo tee /etc/udev/rules.d/99-leapmotion.rules
sudo udevadm control --reload-rules
sudo udevadm trigger --subsystem-match=usb --action=add
sudo systemctl restart ultraleap-hand-tracking-service
```

Unplug the sensor, then plug it back in.

The kernel webcam driver (`uvcvideo`) may also claim the sensor at the same time as the service: `dmesg` then shows "interface 0 claimed by uvcvideo while 'leapd' sets config", and the service ends up unable to open it ("Failed to open LMC"). This rule detaches the driver without touching your webcams:

```sh
echo 'ACTION=="bind", SUBSYSTEM=="usb", DRIVER=="uvcvideo", ATTRS{idVendor}=="f182", ATTRS{idProduct}=="0003", RUN+="/bin/sh -c '"'"'echo -n %k > /sys/bus/usb/drivers/uvcvideo/unbind'"'"'"' \
  | sudo tee -a /etc/udev/rules.d/99-leapmotion.rules
sudo udevadm control --reload-rules
```

### Check with the Ultraleap control panel

Start the control panel (from the applications menu, or with `ultraleap-hand-tracking-control-panel`). It must see the sensor and show your hands. As long as it doesn't, Projekt won't see them either. If the service does not respond:

```sh
systemctl status ultraleap-hand-tracking-service
```

### Install on Windows

1. Open the [Leap Motion Controller](https://www.ultraleap.com/downloads/leap-controller/) download page and download the **Ultraleap Hand Tracking** installer for Windows. Projekt is written for the LeapC interface of Gemini 5.x; the page also offers Hyperion, which is newer.
2. Run the installer, then plug in the sensor.
3. Open the Ultraleap control panel: it must show your hands.
4. Start Projekt and add the **Leap Motion** node.

Projekt looks for `LeapC.dll` in `Program Files\Ultraleap`, then in the `PATH`. On Linux, it looks for `libLeapC.so` in the folders of the service. For an installation elsewhere, give the library file in the `PROJEKT_LEAPC_LIBRARY` environment variable.

### What the node says

| Message | What to do |
|---|---|
| "Ultraleap service not found (... missing)" | install the service, or set `PROJEKT_LEAPC_LIBRARY` |
| "Cannot reach the Ultraleap Hand Tracking service" | start the service |
| "Ultraleap service found, no sensor plugged in" | plug in the sensor, check the udev rule |
| "Sensor plugged in, waiting for frames" | the service is paused or starting |
| "Sensor active: ... frames/s" | all is well |

Projekt retries on its own every 2 seconds.

### Place the sensor

| Setting | Effect |
|---|---|
| **Sensor orientation** (`orientation`) | Desktop, facing up (default); Hanging, facing down; Facing the user |
| **Sensor area: minimum corner** and **maximum corner** (`leap_volume_min`, `leap_volume_max`) | the box, in millimeters, that maps to the 0 to 1 range of the channels. By default 40 cm wide, from 8 to 45 cm above the sensor, 30 cm deep |

## Hand tracking with a camera

The **Hand Tracking** node finds up to two hands in any image, with the MediaPipe Hands model running on your computer's processor: nothing to install, no connection, no image sent anywhere.

1. Add a **Camera** node (see [Camera and HDMI capture card](../camera-et-carte-hdmi/)).
2. Connect its `output` to the `input` of **Hand Tracking**.
3. For a webcam facing you, keep **Mirror view (selfie, for a webcam facing you)** ticked (the default) and leave the mirror of the Camera node off: your right hand is on the right and recognized as such.

| Setting | Effect | Default |
|---|---|---|
| **Mirror view** (`mirror`) | flips the image before analysis | on |
| **Maximum tracked hands** (`max_hands`) | 1 or 2 | 2 |
| **Hand detection threshold** (`detection_threshold`) | higher: fewer false hands | 0.5 |
| **Presence threshold to keep a hand** (`presence_threshold`) | lower: the hand is lost less quickly | 0.5 |

The node shows the analysis frame rate, the inference time and the number of hands. The image takes the full width of the hand space: with a 16:9 image, the height only goes from 0.22 to 0.78. To get the full range back, set **Interaction volume: minimum corner** to `(0, 0.22, 0)` and **maximum corner** to `(1, 0.78, 1)`. Depth is estimated from a single image: it is less reliable than with a Leap Motion.

## The channels

Each channel name starts with a prefix:

- `l_`: the left hand;
- `r_`: the right hand;
- `a_`: the first visible hand, kept as long as it stays. Perfect for playing with one hand.

The channels always exist, even with no hand in sight. Unless stated otherwise, they go from 0 to 1. In the tables, add the prefix: `a_pinch`, `r_palm_y`.

### Position and movement

| Channel | Meaning |
|---|---|
| `presence` | 1 if the hand is visible, otherwise 0 |
| `confidence` | tracking confidence |
| `palm_x` | palm position: 0 on the left, 1 on the right |
| `palm_y` | palm height: 0 at the bottom, 1 at the top |
| `palm_z` | depth: 0 near the screen, 1 toward your body |
| `roll` | tilt in the plane of the screen: increases when the fingers lean to the right. 0.5: fingers up |
| `pitch` | increases when the fingertips come back toward you. 0.5: hand straight, palm facing the screen |
| `yaw` | increases when the palm turns to the right. 0.5: palm facing the screen |
| `vel_x`, `vel_y`, `vel_z` | palm velocity, signed, in volumes per second |
| `speed` | total palm speed |
| `thumb_x` ... `pinky_z` | position of each fingertip: `thumb`, `index`, `middle`, `ring`, `pinky`, on `x`, `y`, `z` |

### Hand shape

| Channel | Meaning |
|---|---|
| `pinch` | pinch: 1 when thumb and index finger touch |
| `fist` | fist: 1 when the four fingers are folded |
| `openness` | hand open flat: 1; closed: near 0 |
| `curl_thumb` ... `curl_pinky` | bend of each finger: 0 straight, 1 folded |
| `spread` | finger spread: 0 together, 1 wide apart |

### Gestures

A **pulse** is 1 for a brief moment (a single computation), then goes back to 0. A **gate** is 1 as long as the gesture is held.

| Channel | Type | Gesture |
|---|---|---|
| `tap` | pulse | sharp tap of the index finger toward the screen or downward |
| `swipe_left`, `swipe_right` | pulse | quick horizontal swipe of the palm |
| `swipe_up`, `swipe_down` | pulse | quick vertical swipe of the palm |
| `pinch_press` | pulse | thumb and index finger pinch |
| `pinch_release` | pulse | they separate |
| `pinch_gate` | gate | pinch held |
| `fist_press` | pulse | the fist closes |
| `fist_release` | pulse | it opens again |
| `fist_gate` | gate | fist held |
| `enter` | pulse | the hand appears |
| `leave` | pulse | the hand disappears (open gates are released) |

### Two hands

These channels have no prefix.

| Channel | Meaning |
|---|---|
| `hands_count` | number of visible hands (0, 1 or 2) |
| `hands_distance` | distance between the two palms |
| `hands_angle` | angle of the line from the left palm to the right one: 0.5 when horizontal, increases counterclockwise |
| `hands_x`, `hands_y`, `hands_z` | point halfway between the two palms |

## Common settings

| Setting | Effect | Default |
|---|---|---|
| **Demo hands (no sensor)** (`demo`) | synthetic hands | off |
| **Channel smoothing** (`hand_smoothing`) | softens continuous values; gestures stay immediate | 0.05 s |
| **Interaction volume: minimum corner** and **maximum corner** (`hand_volume_min`, `hand_volume_max`) | the part of space stretched over 0 to 1: shrink it to move less | `(0, 0, 0)` and `(1, 1, 1)` |
| **Horizontal mirror** (`hand_mirror_x`) | swaps left and right in the positions | off |
| **Delay before losing a hand** (`hand_hold`) | avoids dropouts when tracking hesitates | 0.15 s |
| **Lost hand** (`hand_on_loss`) | Keep the last values, or Return to rest | keep |
| **Pinch: press threshold** and **release threshold** (`hand_pinch_on`, `hand_pinch_off`) | when the pinch gate opens and closes | 0.8 and 0.6 |
| **Fist: press threshold** and **release threshold** (`hand_fist_on`, `hand_fist_off`) | same for the fist | 0.75 and 0.55 |
| **Swipe: palm speed** (`hand_swipe_speed`) | speed to reach for a swipe | 1.5 volumes per second |
| **Tap: index finger speed** (`hand_tap_speed`) | speed to reach for a tap | 0.5 volumes per second |
| **Delay between two gestures** (`hand_cooldown`) | avoids double triggers | 0.3 s |
| **Left hand color** and **Right hand color**, **Skeleton background**, **Bone width**, **Joint radius** | the drawing of the `skeleton` output | blue, orange, transparent, 3 px, 5 px |

## Control Ableton

Two paths lead to Ableton. Both nodes share the same **16 mappings**.

| | **MIDI Out** (MIDI port) | **Ableton Control** (plugin) |
|---|---|---|
| Virtual MIDI port | yes (Linux) or loopMIDI (Windows) | none, goes through Projekt Link |
| Ableton **MIDI Map** (volumes, sends, Ableton devices, scenes) | yes | no |
| Notes, CC, pitch bend to a track (instruments, plugins) | yes | yes |

### The mappings

Connect the `output` of the hand source to the `input` of the node, then fill in one mapping per setting you want to control. The number `{n}` goes from 1 to 16.

| Setting | Effect |
|---|---|
| **{n} - Enabled** | turns the mapping on or off |
| **{n} - Source channel** | the channel name, for example `a_pinch` |
| **{n} - Message** | 7-bit CC, 14-bit CC (MSB/LSB), Triggered note, Held note (gate), Pitch bend, Channel aftertouch, Program change |
| **{n} - CC or note number** | 0 to 127 (14-bit CC: 0 to 31). By default 20 to 35 |
| **{n} - MIDI channel** | 1 to 16 |
| **{n} - Minimum input** and **{n} - Maximum input** | the channel range stretched over the whole MIDI range; minimum larger than maximum: reversed direction |
| **{n} - Curve** | Linear, Exponential, Logarithmic |
| **{n} - Fixed velocity** and **{n} - Velocity channel** | for notes; a channel (0 to 1) replaces the fixed velocity |

A **Triggered note** fires every time the value goes above half of the range: the right choice for a pulse. A **Held note (gate)** lasts as long as the value stays above: the right choice for a gate.

Node settings: **Maximum rate per mapping** (60 Hz), **Dead zone** (ignores tiny changes), **Length of triggered notes** (100 ms). The node status reports a misspelled source channel. Held notes are released when the node is disconnected or deleted. Nothing is sent during a video export.

### Path 1: MIDI Out

#### On Linux: a virtual port

1. Add a **MIDI Out** node. Keep **Port type** on "Virtual port (Linux; on Windows, existing port)".
2. Keep the name `Projekt` or choose your own in **Port name**. The node creates an ALSA port that other software sees as a MIDI input.

#### Ableton under Wine

Ableton running under Wine sees this ALSA port like any MIDI input. Wine lists the ports at startup: **start Projekt with MIDI Out before Ableton**. If the port is missing, quit Ableton and start it again. If you rename the port, restart Ableton too.

#### On Windows: loopMIDI

Windows does not let Projekt create a port. Install [loopMIDI](https://www.tobias-erichsen.de/software/loopmidi.html) (or use Windows MIDI Services), create a port named `Projekt`, then type this name (or part of it) in **Port name** and choose **Existing port**. Leave loopMIDI open during the show.

#### Set up Ableton

In **Preferences**, **Link, Tempo & MIDI**, find the input whose name contains `Projekt`:

- turn on **Remote** for MIDI Map;
- turn on **Track** to receive notes on a track.

#### Map with MIDI Map and solo

Hands move all the time and several channels change at once: Ableton's MIDI Map would grab any of them. The **Solo for MIDI Map** setting solves this.

1. In Ableton, open MIDI Map (**Ctrl+M**, **Cmd+M** on Mac).
2. Click the Ableton setting you want to control.
3. In Projekt, set **Solo for MIDI Map** to the number of the mapping (for example 1). Only this mapping sends, and right away does a small back and forth that Ableton picks up.
4. For the next one, click another setting in Ableton, then set the solo to 2, and so on.
5. Leave MIDI Map and **set the solo back to 0** (everything sends).

A Program change does no back and forth, so that no preset gets loaded by surprise. In the MIDI Map window, you can narrow the Ableton range (Min and Max) of the mapped setting.

#### Record automation

1. In **Arrangement** view, turn on the **Automation Arm** button.
2. Start recording the arrangement and play with your hands: the movements of the mapped settings are written as automation curves.
3. Stop. Before playing back, turn off the mappings involved (or untick **Remote**): otherwise your hands take over from the automation. Click **Re-Enable Automation** in Ableton if a setting stays off its curve.

To record **notes** rather than automation, set the **MIDI From** input of a MIDI track to the `Projekt` port, arm the track and record a clip.

### Path 2: the Projekt Link Control plugin

**Projekt Link Control** is a fourth plugin in the [Projekt Link](../../musique/ableton-link/) bundle (Windows VST3, also usable in Ableton under Wine). It receives the values of the **Ableton Control** node and plays them as MIDI on its track, without a virtual port or loopMIDI.

1. In Ableton, create a MIDI track (for example "Projekt Control") and put **Projekt Link Control** on it (instruments). Choose its **Slot** (1 to 16).
2. On the track you want to control, set **MIDI From** to the "Projekt Control" track, then, in the second menu, to **Projekt Link Control** (the plugin output, not just "Pre FX" or "Post FX").
3. Set **Monitor** to **In** on this track (or arm it).
4. In Projekt, add **Ableton Control**, choose the same slot and fill in the mappings.
5. The node shows "Projekt Link Control plugin of slot N connected" as soon as the plugin answers.

Notes play the instrument on the track; CC, pitch bend and aftertouch go to the instruments and plugins that listen to them (use their **MIDI Learn**, with the node's solo to send a single mapping). Ableton's **MIDI Map does not listen to MIDI routed between tracks**: for Ableton device settings, sends or scenes, use MIDI Out, or a Max for Live device that maps the received CC to settings.

If Projekt stays silent for 5 seconds, or if the node is deleted, the plugin releases all notes.

## Recipes

Each recipe starts from a **Leap Motion** or **Hand Tracking** node connected to a **MIDI Out**. A single MIDI Out node holds all four.

| Mapping | Source channel | Message | Number | MIDI channel |
|---|---|---|---|---|
| 1 | `a_pinch` | 7-bit CC | 20 | 1 |
| 2 | `a_swipe_right` | Triggered note | 60 | 2 |
| 3 | `a_fist_gate` | Held note (gate) | 36 | 1 |
| 4 | `a_palm_y` | 7-bit CC | 23 | 1 |

### Pinching opens a filter and blurs the image

1. In Ableton, map the frequency of an **Auto Filter** to mapping 1 (MIDI Map, then solo 1).
2. In Projekt, connect `skeleton` (or any other image) to a **Blur**. Click the link icon at the end of the **Radius** row (**Bind to a channel**), choose the hand source and the `a_pinch` channel, with a scale of 40 and an offset of 0.

You pinch: the filter moves and the image blurs, with the same gesture. The Exponential or Logarithmic **Curve** of the mapping adjusts how the filter responds.

### A swipe launches a scene

Map the launch button of an Ableton scene to mapping 2 (MIDI Map, then solo 2). A swipe to the right launches the scene. If it fires too easily, raise **Swipe: palm speed**. Duplicate it with `a_swipe_left` and note 61 for another scene.

### A fist plays a note

Set the **MIDI From** of an instrument track to the `Projekt` port, channel 1 (so it does not get the swipe note), and **Monitor** to **In**: as long as your fist is closed, note 36 sounds. To play louder with a higher hand, put `a_palm_y` in **3 - Velocity channel**. This recipe also works as is with **Ableton Control**.

### Hand height sets the amount of reverb

Map the send knob to the **Reverb** return track to mapping 4 (MIDI Map, then solo 4). Low hand: dry sound; high hand: drenched. Set **4 - Minimum input** to 0.2 and **4 - Maximum input** to 0.8 to cover the whole range without straining, and keep **Lost hand** on "Keep the last values" so the sound does not jump when your hand leaves.

## What's next

[Nodes and links](../noeuds-liens/) explains modulations in detail, and [MIDI and OSC controllers](../../musique/controleurs-midi-et-osc/) covers the other direction: receiving controllers in Projekt.
