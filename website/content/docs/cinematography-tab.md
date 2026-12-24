---
title: Cinematography tab
description: Set exposure and focus, compare test shots, and check for flicker.
weight: 6
---

Set up the camera here before switching to Animation. Brick saves camera settings with the shot and reapplies them when you activate one of its takes.

{{< screenshot name="cinematography" alt="The Cinematography tab with a test shot, the histogram, the exposure rulers, and the camera's other settings" >}}

## Live view

A brick-red border identifies the live camera feed. Magnify it to **2×**, **5×**, or **10×** to check focus.

On supported DSLRs, enable **Depth of field** to preview the scene at the selected aperture. Check that both the nearest and farthest details you need are sharp.

### Focus and exposure aids

Open the arrow beside **Monitor** to select either or both aids. Click **Monitor** to hide or restore them. With neither selected, the button opens the menu. Brick remembers visibility, color, sensitivity, and threshold across projects and restarts.

Both aids are display overlays. They leave the saved pictures and scopes unchanged.

- **Focus peaking** highlights sharp edges. Choose a swatch that stands out against the set, or click the multicolor tile to adjust red, green, and blue. Raise sensitivity to see weaker edges. Magnify the subject to confirm focus.
- **Zebras** draw diagonal stripes where any red, green, or blue channel reaches the threshold. Try 95% for an early warning or 100% for clipping in the preview. The RAW file may have different highlight detail.

Double-click the sensitivity or threshold slider to reset it to its default.

### Composition guides

Open **Guides** for a thirds grid, center mark, broadcast safe areas, or an aspect ratio mask (4:3, 16:9, 1.85:1, or 2.39:1). Adjust the bar opacity to darken or hide everything outside the frame. The project shares these guides with [Animation](../animation-tab/#composition-guides).

## Camera settings

Only controls supported by your camera appear.

| Camera | Settings |
|---|---|
| Canon DSLR | Resolution, shutter speed, aperture, ISO, white balance, picture style, and drive mode |
| Webcam | Resolution, exposure time, gain, white balance, focus, zoom, brightness, contrast, saturation, sharpness, and frames averaged |
| Logitech webcam | All of a webcam's, and HDR, tint, field of view, Show Mode, and vibrance |

On webcams, expand **Capture** for resolution and averaging, **Image** for gain and color, or **Lens** for focus, zoom, field of view, and Show Mode.

Click a heading to collapse it. **HDR** and **Show Mode** remain available in the collapsed headings. Choose **Frames averaged** and **Field of view** with the value buttons.

Drag a slider to preview a value and release to apply it. A dim value indicates the default. A tick marks it as you drag. Hover to check the default or double-click to restore it.

The red band starts at the default, or the minimum if no default exists. Color gradients show the effect of white balance (blue to amber), tint (green to magenta), saturation (gray to vivid), and vibrance (a softer saturation gradient).

Gain, focus, tint, brightness, contrast, saturation, vibrance, and sharpness use percentages of the available range. Zoom uses magnification (such as 2.5×). Field of view uses angles of 90°, 78°, or 65°.

Sharpness starts at 0% so you can sharpen in post. Focus has no default. Show Mode starts off to prevent automatic reframing when you tilt the webcam.

### The exposure rulers

Shutter speed, aperture, and ISO share the same scale of stops. Drag a ruler under the center mark or click a value on the scale. You can also click the current value to the left of each ruler to see all available choices.

The EV reading beside **Camera settings** shows how far the exposure is from the shot's starting exposure. If your camera has only one ruler, the current value and EV reading appear together above it. Click the EV reading to set the current exposure to 0 EV.

To change two settings while keeping the same exposure, **drag the link between their rulers**. Both values update as you drag. Release to apply them, or use the arrows beside the link to move one available step at a time.

When all three settings are available, **click the chain icon** to keep the pair together. For example, linking shutter speed and aperture locks ISO. Drag either highlighted ruler and the other compensates. Click the icon again to adjust them independently. You can also lock any one setting with its padlock to pair the other two.

### White balance

Select a camera preset or choose **Color temperature** and adjust the kelvin slider.

Double-click a DSLR's color temperature slider to return to 5600 K.

### Lens focus

On a DSLR, move focus nearer or farther in three step sizes. **AF** focuses once at the center of the magnified area. You can leave the lens on AF because capture never triggers autofocus.

### Orientation

Select **Upside down** for an inverted camera or **Mirrored** for a mirror rig. The setting affects live view and future captures in this shot. [Original files](../export-tab/#formats) stay unchanged.

## Scopes

Scopes measure live view or the full-size test shot.

- **Histogram** counts pixels at each brightness and overlays the red, green, and blue channels.
- **Waveform** shows brightness across the image from left to right.
- **Parade** separates the three channel waveforms to reveal color casts from mixed lighting.

The indicators below the scopes highlight crushed shadows or blown highlights at 0.1% of the picture. Drag the panel edge to widen it or collapse the scopes.

## Test shots

Click **Capture Test Shot** below the camera controls or press {{< kbd "Enter" >}}. Brick stores tests in the shot’s `tests/` folder, separate from the take.

Select a test to inspect it at full size. Brick highlights settings that differ from the current shot. **Use These Settings** applies the test’s settings to the shot and camera.

### Compare two pictures

Select a test shot and click **Compare**. The selected test starts as **A**, with live view as **B**. Use the arrow beside either picture to choose a test shot by thumbnail. B also offers live view. Selecting B’s test for A swaps the pictures. Zoom applies to both.

- **Side by side** shows both pictures at once.
- **Wipe** lets you drag a divider across the picture. A is on the left.
- **Difference** shows matching pixels in black. Brighter pixels indicate larger changes. For the clearest comparison, use two test shots with the same framing and resolution. This mode hides peaking and zebras.
- **Flip** shows one picture at full viewer size. Click the name of A or B to switch. The highlighted name tells you which picture is showing.

The scopes follow B unless A is displayed alone. Press **Escape** to return to live view.

## Check for flicker

Keep the set still. Click the arrow on the right of **Capture Test Shot** to open **Flicker test**. Choose 2–50 pictures (10 by default) and click **Run Test**. Brick takes real stills one at a time. Cancel or leave the tab to stop after the current exposure. The pictures are temporary and stay out of the project.

The results appear above **Scopes**. **Range** shows how far the average luma and each color channel varied across the pictures, in levels out of 255. Hover over the **Mean luma** graph to read the average brightness of an individual picture.

**Variation** highlights changes over a grayscale view of the last picture. The scale below the image shows how much the most variable color channel changed in each area. Hover over an area to read its value. Gray areas stayed steady. Red, orange and yellow show increasing variation. Movement and sensor noise can also show up here.

Click **Play** to watch the sequence at the project frame rate. The marker on the graph follows playback. **Stop Playback** returns to the map. Click **×** to clear the results.
