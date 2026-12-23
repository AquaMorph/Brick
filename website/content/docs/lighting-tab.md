---
title: Lighting tab
description: Key DMX fixtures and Home Assistant lights frame by frame, for fades, flickers, and sunsets.
weight: 5
---

The Lighting tab controls the lights on your set, so a light can change from frame to frame as the shot is animated: a fade, a flicker, a sunset. When you capture on the Animation tab, each light is set to how it should look on that frame first.

{{< screenshot name="lighting" alt="The key light dims from 70% to 45% between frames 16 and 34. The timeline shows both handles and a larger intensity curve below the three lights." >}}

The lights belong to the project, the same in every shot. How each light looks on each frame belongs to the shot, shared by its takes.

## Adding lights

**Add Light…** adds a light, which is either a **DMX fixture** or a light in **Home Assistant**. First add your [DMX devices](#dmx-devices), or set up the Home Assistant server on the Lighting page of [Settings](../settings/#lighting).

The dialog asks for the light's name, how it's reached, and how it looks in a shot that has no keys for it: at an intensity and color of your choosing, or left alone, so Brick sends it nothing in that shot. **Edit Light** in its details changes these later, and **Remove Light** takes it off the project.

### DMX devices {#dmx-devices}

**DMX Devices…** in the toolbar holds what your fixtures are connected to. Add as many as the set has, and mix them freely. They're saved with the project. Each has a name and one of:

- **Art-Net** or **sACN**, to an address you type, or to the whole network when you leave it blank. To add more than one of either, give each its own address.
- **USB Pro**, an ENTTEC DMX USB Pro or compatible interface on a serial port. Brick recognizes an interface by its serial number, if it has one, so you can plug several in, in any order. Each sends one universe.

If you remove a device, its lights stay in the project. Use **Edit Light** to put them on another one.

### DMX fixtures

A DMX fixture has the device it's on, a universe, numbered from 1 as sACN numbers them, a start address from 1 to 512, and its channels in order. Each channel is the intensity, the intensity's fine byte for 16 bit dimming, red, green, blue, white, the color temperature, or a fixed value the fixture needs. Presets fill in the common layouts: Dimmer, Dimmer 16 bit, RGB, RGBW, Dimmer and RGB, Dimmer and RGBW, and Dimmer and color temperature.

A universe is sent as soon as it changes, at most about 40 times a second.

### Home Assistant lights

Pick a light from the list Brick reads from your server, with a search for servers with many lights, or type its entity ID, such as `light.key_light`. Brick reads whether it dims and which colors it takes from the server. A color temperature the light can't show is mixed from red, green, and blue where it can.

## Solo, mute, and lock

Each light has three buttons below its name. Click a button again to turn it off.

- **Mute** (eye) turns the light off in the preview, even if it's soloed. A crossed-out eye means the light is muted.
- **Solo** (film light) shows just that light on the set. Solo several lights to see them together.
- **Lock** (padlock) protects the light and its keys from edits. You can still scrub through the shot to inspect the light. Bulk selections and paste skip locked lanes. If Undo or Redo would change a locked lane, unlock it first.

Solo and Mute work while **Lights follow** is on. They leave the keys intact, and Animation uses the shot's full lighting for capture. A light set to be left alone needs a key or a default look before you can solo or mute it.

All three buttons reset when you load another shot in Lighting or reopen the project.

## Keys

A **key** sets how a light looks from its frame on: its intensity, and its color or white. Between two keys, the light fades from one to the next.

- **Add Key** in the toolbar, or {{< kbd "K" >}}, keys the selected light at the playhead. Double click a lane to key it there.
- With no key selected, the light's details still show how it looks at the playhead. Changing them keys the light on that frame.
- Click a key to select it and move the playhead to it. Drag it to move it.

{{< note tip >}}
Each lane draws the light frame by frame, as tall as it's bright and in its color, so the whole shot's lighting reads at a glance.
{{< /note >}}

### Intensity, color, and white

A key's details hold:

- **Intensity**, typed, on a slider, set to 0, 10, 25, 50, 75, or 100% with a click, or opened up or stopped down by a third of a stop or a stop.
- **Color temperature**, typed or on a slider, with its mireds beside it. Pick a named white: candle 1900 K, household 2700 K, tungsten 3200 K, cool white 4100 K, daylight 5600 K, overcast 6500 K, shade 7500 K, or blue sky 10000 K. Or warm or cool it with a gel: ¼, ½, or full CTO and CTB.
- **Color**, by hue and saturation, as `#RRGGBB`, as red, green, and blue, or picked from the standard color gels by their Lee numbers, such as Primary Red 106 or Congo Blue 181.

### Fades

How a light gets from one key to the next is the first key's **fade**:

| Fade | How it goes |
|---|---|
| Smooth | Eases out of the first key and into the second. The default. |
| Linear | At an even pace. |
| Slow out | Leaves the first key slowly and speeds up into the second. |
| Slow in | Leaves the first key quickly and settles slowly into the second. |
| Hold | Stays as the first key until the second's frame, for a cut or a flicker. |

### Editing a curve

Click between two keys to work on that fade. You can also select a key and choose **In** or **Out** on the **Curves** bar below the lanes. **In** edits the fade into the key. **Out** edits the fade to the next key. Brick highlights the interval on the timeline.

- Pull the line up or down to change the brightness at that point. Drag the round handles to shape the start and end of the fade. Hold {{< kbd "Shift" >}} to move a handle in one direction. Dragging a key itself still changes its frame or brightness.
- Drag the top edge of **Curves** to resize the graph. **Intensity** shows brightness. **Progress** shows how far the fade has gone from the first look to the next. For a color change at constant brightness, Brick opens Progress automatically.
- Each dot marks a frame. Hover to read the look at a frame or drag the numbers along the bottom to scrub. You can also type the handle coordinates. **Time** is a percentage of the interval between the keys.
- **Reverse** swaps how the fade starts and ends. Double click the graph to restore **Smooth**. Double clicking the lane still adds a key. For a **Hold**, choose another preset to bring back the handles.

Press {{< kbd "Escape" >}} during a curve drag to cancel it. Releasing the pointer saves the whole drag as one undo step.

Choose **Minimize** for more room on the timeline. The **Curves** bar stays above the playback controls. You can still switch between **In** and **Out** and edit directly in the lane. Click **Show Curves** to reopen the graph at its previous height.

{{< screenshot name="lighting-folded" alt="Curves minimized above the playback controls, with In and Out on the left and Show Curves on the right. The handles remain on the key light’s lane." >}}

The same curve controls brightness and color. Colors mix in linear light and whites by their temperature.

### Selecting and changing many keys

{{< kbd "Shift" >}}-click or {{< kbd "Ctrl" >}}-click keys to select several, or drag a box across the lanes. Double click a light's header to select all its keys, and {{< kbd "Ctrl+A" >}} selects every key in the shot. Dragging one selected key moves them all; holding {{< kbd "Shift" >}} keeps the drag to frames or to intensities. A change made in the details goes to every selected key.

**Curves** edits the fade from each selected key to its next key. Time and progress are percentages so the same curve can fit different durations and values. **Mixed** means the fades differ. The graph shows the active key’s fade until you edit it or choose a preset, which applies the new curve to all selected keys. **Reverse** reverses each fade individually.

{{< kbd "Shift+Left" >}} and {{< kbd "Shift+Right" >}} jump to the previous or next key. {{< kbd "Delete" >}} removes the selected keys, and {{< kbd "Alt+Left" >}} and {{< kbd "Alt+Right" >}} move them a frame.

Keys can be copied with {{< kbd "Ctrl+C" >}}, cut with {{< kbd "Ctrl+X" >}}, and pasted at the playhead with {{< kbd "Ctrl+V" >}}, even into another shot or project.

## Playing the lighting

The tab plays the lighting at the project's frame rate with {{< kbd "Space" >}}, the same way the Animation tab plays the frames. While **Lights follow** is on, every light follows the playhead as it plays, steps, or is dragged, so you can see the set change. Turn it off to edit without touching the lights.

Live view of the camera is shown at the top of the details, so you can watch the set as the lights change.

## On the other tabs

On the Animation tab, each light is set to how it looks on the frame the next capture takes, so live view always shows the set as the next frame will be captured. A capture waits until every light has been sent its look, for up to five seconds. A light that can't be reached doesn't hold a capture up; an error says why.

On the Direct, Audio, Cinematography, and Export tabs, the lights are left as they are, so you can try a look from the Lighting tab in a test shot.

Changes to keys can be undone and redone. Changes to the lights themselves can't.
