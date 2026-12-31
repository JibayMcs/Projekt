---
title: Calibrate with a camera
description: "Measure where each pixel of the projector lands with a phone, a webcam or a video, place surfaces on the photo of the facade, straighten the image and set up several projectors."
sidebar:
  order: 16
  hidden: true
---

Projekt projects a series of patterns, a **still** camera films them, and Projekt works out where each pixel of the projector lands. The measurement is then used to [place surfaces on the photo](#placing-the-surfaces-on-the-photo), to [straighten the image](#straightening-the-image) or to [align a projector in 3D](../calage-3d/). Nothing is sent online.

:::danger[The projection flashes]
It may disturb or endanger a photosensitive person (epilepsy). Warn the people around before starting it. The **Slow** speed flashes less often (at most once a second, against 2.5 at normal speed) but still flashes.
:::

:::caution[Not yet tried on real devices]
Everything was checked by simulation: nothing has been filmed with a real projector and a real phone yet, nor tried on an iPhone or an Android, over a USB cable, through a phone hotspot, with a Wi-Fi created by the computer, or on Windows. On Wayland, the choice of screen and keeping the window on top depend on the desktop. Do a full trial before relying on it on site.
:::

## Setting up the camera

- On a **tripod**, or wedged firmly: it must not move during the whole measurement.
- The whole projected image must be visible, with some room around it.
- No automatic zoom. Locking exposure and focus is still preferable.
- Darken the place, and do not walk in front of the projector.

## The steps

Open the **Projection** menu > **Calibrate with a camera…**. The assistant has four steps.

1. **Choose**: the projector to measure, then what films (phone, plugged camera or video file).
2. **Frame**: **Project the framing image** and adjust the camera until the whole white border shows.
3. **Measure**: **Start the projection**, after a 5 second countdown. Count about twenty seconds in 1920x1080 at normal speed, more at slow speed. **Wider stripes** helps a camera that is far away or not very sharp.
4. **Check**: the measured area in green, the doubtful places in orange, with a verdict and advice. **Project the control card**: each numbered cross on the photo must fall on the same projected number. **Save the measurement**.

**Escape** stops the projection and brings the show back. The projection also stops if the screen is unplugged or changes resolution, or if the computer cannot keep the pace.

Measurements are kept in the `calibration` folder beside the project (save the project first). An unsaved measurement is not silently lost: Projekt keeps it and says so when you close.

![The Check step: the photo of the facade, the measured area in green and the verdict](../../../../assets/guide/calibrage-verification.png)

## With a phone, by QR code

No application to install: scan the QR code with the camera, the page opens in the browser and guides the filming. The video is sent to the computer on its own at the end; keep the page open and the screen on.

The phone and the computer must see each other on a network. A public or guest Wi-Fi often prevents it.

### Without Wi-Fi

| Solution | What to do |
|---|---|
| **USB cable** (tethering) | Plug the phone in, turn on USB tethering, then choose the **USB tethering** network |
| **Phone hotspot** | Turn it on and connect the computer to it. Recent Android phones show as a plain "Wi-Fi" |
| **Network created by the computer** (Linux) | **No shared network?** button, then **Create the Wi-Fi**. Nothing changes before you agree: the current connection is cut, then restored on closing. NetworkManager is required. Scan the Wi-Fi QR code first, then the page one |
| **Windows** | Projekt does not create the network: it opens the "Mobile hotspot" settings page so you can do it by hand |

If the phone reports a network without internet, choose to stay connected, or turn off its mobile data during the transfer. If the page does not open, allow Projekt through the firewall.

![The phone step: the QR code of the page and the network choice](../../../../assets/guide/calibrage-telephone.png)

The page is not encrypted (HTTP): someone listening on the same network can see the video. The link is good for one video and one hour.

## With a webcam or a plugged camera

The measure runs by itself, pattern by pattern. Choose the **Camera**; a hint says whether the image is too dark or too bright. Some Android phones (14 QPR1 or later, if the manufacturer enabled it) plug in as a USB webcam (**Webcam** in the USB options); if that choice does not appear, use the QR code.

## With a video file

Start recording on any device, start the projection, stop, copy the video to the computer and choose it. Keep the screen, the speed and the stripes of the filmed projection.

## Placing the surfaces on the photo

In the **Check** step, **Place the surfaces…** opens the photo of the facade. The shapes you keep are written into a [Surfaces](../projection/#surface-editor) node and land at the right place in the projected image.

- Projekt proposes the four-sided shapes it finds. On a busy facade (bricks, ironwork, shadows, reflections), it makes mistakes and misses some: check each one, then **Keep all** or **Refuse all**.
- **Draw**: drag a rectangle or click the four corners of a window.
- On a wall that is not flat, a **Grid** is advised; the distance in projector pixels is shown.
- A corner outside the measured area is reported. Projekt does not make up its position.
- **Place the surfaces (n)** writes everything as one undo, without touching the surfaces already there.

If the projector moved, measure again, then **Realign the surfaces…**: the surfaces are read on the old photo and carried to the new one using four points shown on both photos. It is right for a flat facade: what stands out or back will be off.

![Surfaces placed on the photo of the facade](../../../../assets/guide/facade-surfaces.png)

## Straightening the image

In the **Check** step, **Straighten the image…**: place a frame on the photo, the project image fills it and looks straight **from where the camera is, and only from there**. The wall can be flat, a corner or curved. **Create the nodes** adds, as a single undo and without touching existing nodes, the crop, the grid, the fade if one is needed and the output, grouped in a component.

![The Straighten the image window: the frame on the photo, the two projectors and their shared area](../../../../assets/guide/image-redressee.png)

## Several projectors

**Measure several projectors…** measures the outputs one after the other, the others black, without moving the camera; the first one is measured a second time to check it did not move. Eight projectors at most. The fade between projectors is set with **Projector gamma** (2.2 by default): if the shared area looks darker than the rest, raise it; brighter, lower it.

Limits: a projector's black is not black, so the shared area stays lighter in dark scenes, and colour or brightness differences between projectors are not compensated.
