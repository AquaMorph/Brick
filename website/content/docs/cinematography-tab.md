---
title: Cinematography tab
description: Set exposure and focus, read the scopes, and compare test shots against live view.
weight: 6
---

The Cinematography tab is for setting up the camera: exposure, white balance, focus, and test shots to try the lighting and settings with. It's the only tab where the camera's settings can be changed, so they're never bumped while animating.

{{< screenshot name="cinematography" alt="The Cinematography tab with a test shot, the histogram, the exposure rulers, and the camera's other settings" >}}

## Live view

Live view fills as much of the tab as it can, always showing the camera's newest frame, framed in brick red so it's never mistaken for a captured frame. Magnify it to **2×**, **5×**, or **10×** to check focus.

**Depth of field** shows live view at the aperture the picture will be taken at, rather than wide open as cameras normally show it, so you can see how much will be in focus. It works with DSLRs that can preview it.

### Focus and exposure aids

Use the arrow beside **Monitor** to choose focus and exposure aids. Click **Monitor** to hide them, then click again to bring back the same selection. If neither aid is selected, clicking **Monitor** opens the menu. Brick remembers the switches, color, sensitivity, threshold, and whether the overlays were hidden across takes, scenes, projects, and restarts.

Both aids are display overlays. They leave the saved pictures and scopes unchanged.

- **Focus peaking** highlights sharp edges. Choose a swatch that stands out against the set, or click the multicolor tile to adjust red, green, and blue. Raise sensitivity to see weaker edges. Magnify the subject to confirm focus.
- **Zebras** draw diagonal stripes where any red, green, or blue channel reaches the threshold. Try 95% for an early warning or 100% for clipping in the preview. The RAW file may have different highlight detail.

Double-click the sensitivity or threshold slider to reset it to its default.

### Composition guides

The **Guides** toggle and its menu draw a rule of thirds grid, a center mark, the broadcast safe areas, and an aspect ratio guide for 4:3, 16:9, 1.85:1, or 2.39:1, with a slider for how dark the bars outside it are. With opaque bars, the picture is cropped to the ratio. The guides are saved with the project and shared with the Animation tab.

## Camera settings

The settings depend on the camera:

| Camera | Settings |
|---|---|
| Canon DSLR | Resolution, shutter speed, aperture, ISO, white balance, picture style, and drive mode |
| Webcam | Resolution, exposure time, gain, white balance, focus, zoom, brightness, contrast, saturation, sharpness, and frames averaged |
| Logitech webcam | All of a webcam's, and HDR, tint, field of view, Show Mode, and vibrance |

On a webcam, use **Capture** for resolution and frames averaged, **Image** for gain, HDR, white balance, tint, brightness, contrast, saturation, vibrance, and sharpness, and **Lens** for focus, zoom, field of view, and Show Mode. Only settings your camera supports appear.

Click a section heading to collapse or expand its controls. You can still switch **HDR** in the **Image** heading and **Show Mode** in the **Lens** heading while the sections are collapsed. To change **Frames averaged** or **Field of view**, click the button for the value you want.

Drag a slider to preview the value above the right end of the rail and release to apply it. At the default, the number is dim. As you move away from it, the number stands out and a tick marks the default. Hover to see the default or double-click to restore it.

On plain sliders, a brick red band runs from the default to the handle. If the webcam provides no default, the band starts at the minimum. White balance keeps its blue-to-amber gradient, and tint runs from green through white to magenta. Saturation runs from gray to vivid colors. Vibrance uses a softer version of the same gradient.

Gain, focus, tint, brightness, contrast, saturation, vibrance, and sharpness are shown as a percentage of what the webcam allows, and zoom as a magnification, such as 2.5×. Field of view is the angle the webcam takes in: 90°, 78°, or 65°. Sharpness starts at 0%, with no sharpening by the webcam, since sharpening is better done when you finish the film, where it can still be changed. Show Mode starts off, so tilting the webcam down doesn't reframe the picture or turn it over by itself. Focus has no default, since where it belongs depends on your set.

Camera settings are saved **per shot**. When a take becomes active, its shot's settings are applied to the camera, so every take of a shot has the same exposure.

### The exposure rulers

Shutter speed, aperture, and ISO share the same scale of stops. Drag a ruler under the center mark or click a value on the scale. You can also click the current value to the left of each ruler to see all available choices.

The EV reading beside **Camera settings** shows how far the exposure is from the shot's starting exposure. If your camera has only one ruler, the current value and EV reading appear together above it. Click the EV reading to set the current exposure to 0 EV.

To change two settings while keeping the same exposure, **drag the link between their rulers**. Both values update as you drag. Release to apply them, or use the arrows beside the link to move one available step at a time.

When all three settings are available, **click the chain icon** to keep the pair together. For example, linking shutter speed and aperture locks ISO. Drag either highlighted ruler and the other compensates. Click the icon again to adjust them independently. You can also lock any one setting with its padlock to pair the other two.

### White balance

White balance is picked from the camera's presets, or **Color temperature** with a slider in kelvin. The slider's rail shows what each value does to the picture, from blue through white to amber.

Double-click a DSLR's color temperature slider to return to 5600 K.

### Lens focus

With a DSLR, focus is driven from here, so you never touch the camera: buttons move focus nearer or farther in three step sizes, and **AF** focuses once on the middle of the magnified area. Captures never autofocus, so the lens can be left on AF.

### Orientation

For a camera mounted upside down, turn on **Upside down**, and for one filming through a mirror, **Mirrored**. Live view and the frames captured from then on are turned to match, for this shot. The camera's own files are kept as it made them.

## Scopes

The scopes measure live view, or the test shot shown full size:

- **Histogram**: how many pixels have each brightness, with the red, green, and blue channels drawn over it.
- **Waveform**: how bright each part of the picture is from its left edge to its right.
- **Parade**: the waveforms of the red, green, and blue channels side by side, so a color cast from mixed lights stands out.

Below them, the share of the picture with crushed shadows and blown highlights is highlighted when it reaches 0.1%. The scopes can be collapsed when you don't need them, and the panel they're in can be made wider by dragging its edge.

## Test shots

**Capture Test Shot**, at the bottom of the camera controls, or {{< kbd "Enter" >}}, takes a test shot. Test shots are kept in the shot's `tests/` folder and are never part of a take.

Each test shot records the camera settings it was taken with. Select one to see it full size, with its settings beside it and the ones that differ from the shot's highlighted. **Use These Settings** makes them the shot's settings and sets the camera to them.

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
