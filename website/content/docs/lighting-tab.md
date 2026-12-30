---
title: Lighting tab
description: Control DMX and Home Assistant lights with keyframes.
weight: 5
---

To dim a light over one second at 12 fps, set its intensity to 70% on frame 1 and 45% on frame 13. Brick calculates the brightness of each frame in between and sends it to the light as you animate.

{{< screenshot name="lighting" alt="The key light dims from 70% to 45% between frames 16 and 34. The timeline shows both handles and a larger intensity curve below the three lights." >}}

Lights are available throughout the project. Each shot has its own lighting keys, shared by all its takes.

## Adding lights

Connect a [DMX device](#dmx-devices) or configure [Home Assistant](../settings/#lighting). Choose **Add Light…**, name the light, and select its connection.

For shots without keys, choose a default intensity and color or leave the light under external control. **Edit Light** changes these settings. **Remove Light** removes it from the project. You can undo key edits only.

### DMX devices {#dmx-devices}

Open **DMX Devices…** in the toolbar. Name each interface and choose its type. You can mix interfaces in the same project.

- **Art-Net** or **sACN**, to an address you type, or to the whole network when you leave it blank. To add more than one of either, give each its own address.
- **USB Pro**, an ENTTEC DMX USB Pro or compatible interface on a serial port. Brick recognizes an interface by its serial number, if it has one, so you can plug several in, in any order. Each sends one universe.

If you remove a device, its lights stay in the project. Use **Edit Light** to put them on another one.

### DMX fixtures

Select the device, universe (numbered from 1), and start address (1–512). Match the fixture’s channel order using intensity, fine intensity for 16-bit dimming, red, green, blue, white, color temperature, or fixed values.

Presets include Dimmer, Dimmer 16 bit, RGB, RGBW, Dimmer and RGB, Dimmer and RGBW, and Dimmer and color temperature.

A universe is sent as soon as it changes, at most about 40 times a second.

### Home Assistant lights

Search the server’s list or enter an entity ID such as `light.key_light`. Brick reads the light’s dimming and color capabilities and mixes unsupported white temperatures from RGB when possible.

### Lane order

Drag a light’s name up or down to move its lane. The order applies to every shot in the project.

## Solo, mute, and lock

Each light has three buttons below its name. Click a button again to turn it off.

- **Mute** (eye) turns the light off in the preview, even if it's soloed. A crossed-out eye means the light is muted.
- **Solo** (film light) shows just that light on the set. Solo several lights to see them together.
- **Lock** (padlock) protects the light and its keys from edits. You can still scrub through the shot to inspect the light. Bulk selections and paste skip locked lanes. If Undo or Redo would change a locked lane, unlock it first.

Solo and Mute work while **Lights follow** is on. They leave the keys intact, and Animation uses the shot's full lighting for capture. A light set to be left alone needs a key or a default look before you can solo or mute it.

All three buttons reset when you load another shot in Lighting or reopen the project.

## Keys

A **key** sets intensity and color or white temperature at a specific frame. The fade controls how those values change between keys.

- Select a light and press {{< kbd "K" >}} or choose **Add Key** at the playhead. Double-click a lane to add a key elsewhere.
- With no key selected, changing the light’s details creates a key at the playhead.
- Click a key to select it and jump to its frame. Drag to reposition it.
- Moving the playhead onto a key of the selected light selects it too. Moving off the key deselects it. If several keys are selected, they stay selected.

Lane height shows brightness. Lane color shows the light’s color at each frame.

### Intensity, color, and white

- **Intensity** accepts a number or slider adjustment. Choose 0%, 10%, 25%, 50%, 75%, or 100% directly, or adjust in steps of ⅓ or 1 stop.
- **Color temperature** accepts kelvin and displays mireds. Warm or cool the light with ¼, ½, or full CTO or CTB gels.
- **Color** accepts hue and saturation, RGB values, or `#RRGGBB`. Choose gels by Lee number, such as Primary Red 106 or Congo Blue 181.

| White preset | Kelvin | White preset | Kelvin |
|---|---|---|---|
| Candle | 1900 | Daylight | 5600 |
| Household | 2700 | Overcast | 6500 |
| Tungsten | 3200 | Shade | 7500 |
| Cool white | 4100 | Blue sky | 10000 |

### Fades

Choose a **fade** on the first key to control the transition to the next.

| Fade | Effect |
|---|---|
| Smooth | Eases out of the first key and into the second. The default. |
| Linear | At an even pace. |
| Slow out | Leaves the first key slowly and speeds up into the second. |
| Slow in | Leaves the first key quickly and settles slowly into the second. |
| Hold | Keeps the first setting until the next key, then switches instantly. |

### Editing a curve

Click between two keys to work on that fade. You can also select a key and choose **In** or **Out** on the **Curves** bar below the lanes. **In** edits the fade into the key. **Out** edits the fade to the next key. Brick highlights the interval on the timeline.

- Pull the line up or down to change the brightness at that point. Drag the round handles to shape the start and end of the fade. Hold {{< kbd "Shift" >}} to move a handle in one direction. Dragging a key itself still changes its frame or brightness.
- Drag the top edge of **Curves** to resize the graph. **Intensity** shows brightness. **Progress** shows how far the fade has gone from the first look to the next. For a color change at constant brightness, Brick opens Progress automatically.
- Each dot marks a frame. Hover to read the look at a frame or drag the numbers along the bottom to scrub. You can also type the handle coordinates. **Time** is a percentage of the interval between the keys.
- **Reverse** swaps how the fade starts and ends. Double-click the graph to restore **Smooth**. Double-clicking the lane still adds a key. For a **Hold**, choose another preset to bring back the handles.

Press {{< kbd "Escape" >}} during a curve drag to cancel it. Releasing the pointer saves the whole drag as one undo step.

Click the down arrow at the right of the **Curves** bar for more room on the timeline. The bar stays above the playback controls. You can still switch between **In** and **Out** and edit directly in the lane. Click the up arrow to reopen the graph at its previous height.

{{< screenshot name="lighting-folded" alt="Curves minimized above the playback controls, with In and Out on the left and an up arrow on the right. The handles remain on the key light’s lane." >}}

The same curve controls brightness and color. Colors mix in linear light and whites by their temperature.

### Selecting and changing many keys

Hold {{< kbd "Shift" >}} or {{< kbd "Ctrl" >}} while clicking keys, or drag a selection box. Double-click a light’s header to select its keys. Press {{< kbd "Ctrl+A" >}} to select all unlocked keys.

Drag the selection as a group. Hold {{< kbd "Shift" >}} to adjust only timing or intensity. Edits in the details panel apply to the entire selection.

**Curves** edits the fade from each selected key to its next key. Time and progress are percentages so the same curve can fit different durations and values. **Mixed** means the fades differ. The graph shows the active key’s fade until you edit it or choose a preset, which applies the new curve to all selected keys. **Reverse** reverses each fade individually.

{{< kbd "Shift+Left" >}} and {{< kbd "Shift+Right" >}} jump to the previous or next key. {{< kbd "Delete" >}} removes the selected keys, and {{< kbd "Alt+Left" >}} and {{< kbd "Alt+Right" >}} move them a frame.

Keys can be copied with {{< kbd "Ctrl+C" >}}, cut with {{< kbd "Ctrl+X" >}}, and pasted at the playhead with {{< kbd "Ctrl+V" >}}, even into another shot or project.

## Playing the lighting

Press {{< kbd "Space" >}} to play at the project frame rate. Enable **Lights follow** to see the set change as you play, step, or scrub. Disable it to edit without changing the set.

Watch the camera feed at the top of the details panel to judge the effect.

## On the other tabs

In **Animation**, live view uses the lighting for the next capture. Brick waits up to five seconds to send the settings. If a light is unreachable, Brick reports the error and allows capture to proceed.

Direct, Audio, Cinematography, and Export leave the lights unchanged. Set a look here, then switch to [Cinematography](../cinematography-tab/#test-shots) for a test shot.
