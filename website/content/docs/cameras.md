---
title: Cameras
description: Canon DSLRs and webcams, and what Brick does to keep every frame consistent.
weight: 10
---

Brick captures from Canon DSLRs and from webcams on Linux, macOS, and Windows. Only one camera is active at a time: pick it from the list of cameras Brick finds. Brick reconnects to the camera you last used whenever it's there, and notices cameras being plugged in and unplugged without losing a frame.

[Check your camera model](../camera-compatibility/) for remote capture support and firmware requirements.

## Canon DSLRs

Canon DSLRs are controlled through Canon's EDSDK, which every download of Brick includes. Pictures go straight to the computer, not to the camera's memory card.

- **RAW by default.** The final image is the camera's largest RAW file, with a small JPEG saved beside it for previews. You can pick a smaller RAW or a JPEG size on the [Cinematography tab](../cinematography-tab/).
- **No flicker.** When a DSLR is opened, settings that change from picture to picture are fixed: auto white balance becomes 5600 K, the Auto picture style becomes Standard, and continuous shooting or the self-timer becomes single shooting.
- **Focus from the computer.** Lens focus is driven from the Cinematography tab, so you never touch the camera.
- **Stays on.** Brick keeps the camera from turning itself off while it's open, and leaves its own power setting as you set it.
- **Screen off.** The camera's own screen stays off during live view, so it doesn't light the set or run the battery down, unless Settings says otherwise.
- **Stabilizer off.** A camera on a tripod doesn't need image stabilization, which can shift the picture a little between frames, so Brick turns it off where Canon allows it, and puts it back when it's done. A picture taken with the stabilizer on is warned about.

## Webcams

Webcams work through each system's own camera support: V4L2 on Linux, Media Foundation on Windows, and AVFoundation on macOS.

- Auto exposure, white balance, and focus are turned off where the webcam allows it, so the picture doesn't flicker from frame to frame.
- Exposure time, gain, white balance, focus, zoom, brightness, contrast, saturation, and sharpness can be set from the Cinematography tab when the webcam offers them.
- Logitech webcams such as the MX Brio also offer the settings Logitech's own apps have: HDR, tint, field of view, Show Mode, and vibrance. Show Mode is turned off when Brick opens the webcam, since tilting the webcam down would otherwise reframe the picture and turn it over by itself. Changing HDR, field of view, or Show Mode takes a moment, while the webcam restarts its picture.
- Logitech's RightSight isn't available. It isn't part of the webcam: Logitech's own program moves the webcam's zoom to follow your face, which would move the picture between frames. Turn it off in Logi Tune or Logi Options+ before animating, or it will move the picture between frames.
- **Frames averaged** takes 2, 4, 8, or 16 frames for each capture and averages them, to lower the noise webcams show, most of all at high gain. Anything that moves meanwhile blurs, so it's for a still set.
- On Linux, your user needs access to `/dev/video*`, usually by being in the `video` group.

## Upside down or mirrored

If your rig holds the camera upside down, or films the set through a mirror, turn on **Upside down** or **Mirrored** under Orientation on the [Cinematography tab](../cinematography-tab/). Live view and every frame you capture are then seen the right way round. Each shot keeps its own orientation, and a new shot starts with the camera as it was. The camera's own files are kept exactly as it made them, and frames exported as JPEG or PNG are turned to match.

## When a capture fails

A failed capture shows an error and leaves the take as it was. It never adds a blank or partial frame. Unplugging a camera never affects frames already captured.

## Fast captures

Once the camera hands Brick a picture, the capture is ready in under a tenth of a second: its final image and both previews, even for a 50 megapixel RAW file.
