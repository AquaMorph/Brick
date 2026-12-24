---
title: Cameras
description: Connect a Canon camera or webcam and keep exposure and framing consistent.
weight: 10
---

Select a camera in **Cinematography** on Linux, macOS, or Windows. Brick detects connections and disconnections and reconnects to your last camera when available.

[Check your camera model](../camera-compatibility/) for remote capture support and firmware requirements.

## Canon DSLRs

Official installers include Canon’s EDSDK. Brick transfers captures directly to your computer and leaves the memory card unused.

- **Image quality.** Brick requests the largest RAW size and a small JPEG for previews. Choose a smaller RAW or JPEG in [Cinematography](../cinematography-tab/#camera-settings).
- **Consistency.** On connection, Brick changes automatic white balance to 5600 K, Auto picture style to Standard, and continuous shooting or self-timer to single shooting.
- **Focus.** Adjust the lens from [Cinematography](../cinematography-tab/#lens-focus) without touching the camera.
- **Power.** Brick prevents automatic shutdown while connected and preserves the camera’s power settings. The camera screen stays off during live view by default.
- **Stabilization.** Lens stabilization can shift a tripod shot. Brick disables it when supported, restores it afterward, and warns if it was active during capture. Adjust these options in [Settings](../settings/#capture).

## Webcams

Brick uses V4L2 on Linux, Media Foundation on Windows, and AVFoundation on macOS. On Linux, check access to `/dev/video*`, usually through the `video` group.

Brick disables automatic exposure, white balance, and focus where possible. The [camera controls](../cinematography-tab/#camera-settings) reflect your model’s capabilities.

### Reduce noise

For a still set, use **Frames averaged** to combine 2, 4, 8, or 16 images per capture. Averaging helps at high gain. Movement during capture causes blur.

### Logitech webcams

Models such as the MX Brio offer HDR, tint, field of view, Show Mode, and vibrance. Brick turns off Show Mode to prevent automatic reframing and rotation when you tilt the camera down. Changing HDR, field of view, or Show Mode briefly restarts the feed.

Under **Settings → Capture → Webcams**, set **Activity LED** to **Off**, **On**, **Blink**, or **Auto**. Brick remembers your choice for supported Logitech webcams. The default is **Off**, so the camera can stream even when the light is dark. Choose **Auto** to have the light follow camera activity. Brick requests Auto when it releases the webcam.

Disable **RightSight** in Logi Tune or Logi Options+ before filming. Logitech’s software changes zoom to follow faces independently of Brick.

## Upside down or mirrored

In [Orientation](../cinematography-tab/#orientation), choose **Upside down** for an inverted mount or **Mirrored** when filming through a mirror. The setting applies to live view, future captures, and JPEG or PNG exports. Originals stay unchanged. Each shot remembers its orientation, and new shots inherit the current setting.

## When a capture fails

Check the error and camera connection before retrying. A failed exposure adds no partial frame. Disconnecting the camera leaves previous captures intact.

## Capture files {#fast-captures}

After transfer, Brick saves the original and [two previews](../projects/#whats-in-the-folder). Use the low-resolution preview for quick playback and {{< kbd "H" >}} in Animation to check the higher-resolution image.
