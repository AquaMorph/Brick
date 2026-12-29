---
title: Keychron V0 Ultra 8K
description: Turn this number pad into a controller for Brick, with a layer of lit keys for each tab.
weight: 1
---

This firmware gives each of Brick’s tabs its own layer of keys. Each key is lit in the color of what it does there, and the knob steps through your frames.

{{< pad "keychron-v0-ultra" >}}

It is only for the V0 Ultra 8K (USB ID `3434:0c00`). To set it up, [flash the pad](#flash-the-pad).

## Before you start

- **Keep Brick up to date.** The pad sends keys that older versions of Brick don’t know. If you build the firmware, build Brick from the same source.
- **Set any shortcuts you like.** The pad’s keys work whatever you change in [Settings](../../settings/#keyboard-shortcuts).
- **Leave [Control Pads](../../settings/#controllers) as it is.** The pad doesn’t need it.
- **Connect it any way you like.** Over the cable, 2.4 GHz, or Bluetooth, the pad [follows Brick](#linked-to-brick). The exception is Bluetooth on Windows.

## Keys on every tab

- **Knob**: turn it to go back or forward a frame, and press it to return to live view or deselect. On Cinematography, and while you hold **Fn**, it dims the pad’s lights instead.
- **Hold M1 and turn the knob** to go through every tab in order. After the last tab, it starts again from the first. Let go on the one you want. Nothing else on the pad changes the tab.
- **M5** is **Fn**. [Hold it](#fn) for more keys.
- **Hold M2 and turn the knob** to [drag](#drag-with-m2) what is selected along the timeline.
- **Hold M3 and turn the knob** to [pick a lane](#pick-a-lane-with-m3) of the timeline. On Animation, it sets how wide the timeline’s frames are, and a press collapses or expands the timeline.
- **M4** does nothing on its own yet.
- **✕**, at the top right, is the [emergency stop](../../moco-tab/#emergency-stop) for every MOCO rig. It is lit red on every tab.

{{< note warning >}}
Unless the pad is [linked to Brick](#linked-to-brick), the emergency stop works only while Brick has the keyboard’s focus. Either way, keep a switch within reach that cuts the motors’ power.
{{< /note >}}

### Drag with M2

Hold **M2** and turn the knob. What it drags depends on the tab:

- **Animation**: how long the frame is held. Turn right to hold it longer, and left to shorten it, down to the frame itself. It is the frame you selected, or in live view the one you just captured.
- **Lighting** and **MOCO**: the selected keys, later or earlier. Move the playhead onto a key of the selected light or motor to select it. Keys pass over other keys and never replace one.
- **Audio**: the selected sound, later or earlier.

A drag is one change to undo. If you pause for a second, the next turn is a new change.

### Pick a lane with M3

On Lighting, MOCO, and Audio, hold **M3** and turn the knob right to select the lane below, or left for the one above: a light, an axis, or a sound. The timeline scrolls to show it. On Lighting and MOCO, this also selects the key under the playhead, so you can go straight on to [drag it with M2](#drag-with-m2).

On Animation, hold **M3** and turn the knob right to make the timeline’s frames wider, or left to make them narrower and fit more in view. Press **M3** to collapse the timeline, and press it again to bring it back.

### Linked to Brick

Set the pad’s switch to the cable, 2.4 GHz, or Bluetooth, and connect it to your computer. Brick finds the pad by itself within a few seconds, and the two are linked:

- The pad changes layers with Brick, however you change tabs.
- The pad turns into a [number pad](#direct-and-the-number-pad) while you’re in a number field, such as the one for how many frames to capture, and then goes back. Press **+** to add the unit where the field takes one, such as the `s` for seconds. **−** is Backspace there, and **△**, the second small key, types a minus. When you’re asked how many frames to capture, press **−** once the number is gone to close the window.
- Other programs don’t see the pad’s Brick keys.
- The pad always controls Brick, even with its window behind others or minimized. When you hold **Enter** to type a count, Brick comes to the front.
- The pad goes dark as soon as you press a key that captures, and stays dark until the last picture is taken, so it doesn’t light your set. The emergency stop still works while it’s dark.
- **Settings → Control Pads → Backlight brightness** sets how bright the keys are. It follows the pad’s knob, too.
- **Settings → Control Pads → Battery** shows how much charge the pad has left. At 20% or less, the status bar shows it in red until you plug the pad in. If Brick asks you to update the pad’s firmware instead, [flash the pad](#flash-the-pad) again.
- After an emergency stop, **✕** blinks until you resume the rig.

On macOS, Brick asks to use Bluetooth the first time you connect the pad that way. If you say no, turn it on later in **System Settings → Privacy & Security → Bluetooth**.

On Linux, the cable and 2.4 GHz need access to the pad’s `/dev/hidraw` device. The [firmware’s README](https://github.com/AquaMorph/Brick/tree/main/firmware/controllers/keychron-v0-ultra#linked-to-brick) has a rule that gives it. With Wayland, keep part of Brick’s window in view for the pad to work.

Over Bluetooth on Windows, the pad’s keys work as a keyboard’s, and it can’t tell which tab you’re on. Keep to **M1** and the knob to change tabs. If the two get out of step, connect the pad with the cable, with its switch set to the cable, until it follows Brick again.

To pair the pad over Bluetooth, hold **Fn** and the first small key beside the knob for 3 seconds, then connect to the pad in your computer’s Bluetooth settings. If the computer shows a code, type it on the pad, not the keyboard, and press the pad’s **Enter**. The pad switches to digits by itself until you do.

### What the colors mean

A key lights up in the color of what it does. On this page, the bar at the bottom of a key is its color. Keys with nothing to do on a tab stay dark, and **M1** and **Fn** are dim.

{{< pad-colors "keychron-v0-ultra" >}}

## Animation

{{< pad-keys "keychron-v0-ultra" "animation" >}}

Press **.** to play only the last frames, and press it again to play them all. To change how many, hold it and turn the knob. **Last** under the viewer shows the number.

Press **−** twice quickly to remove the frame just captured, as Backspace does on the keyboard. A single press does nothing.

Press **6** to turn the onion skin on or off. To make it stronger or fainter, hold **6** and turn the knob. Press the knob while you hold **6** to set it back to 50%. Either switches from the difference view to the onion skin.

To capture a longer [series](../../animation-tab/#capture-a-series), hold **Fn** and press a digit, or hold **Enter** to type a count.

## Lighting

{{< pad-keys "keychron-v0-ultra" "lighting" >}}

## MOCO

{{< pad-keys "keychron-v0-ultra" "moco" >}}

## Audio

The digits mark the same [mouths](../../audio-tab/#lip-sync) as on the keyboard.

{{< pad-keys "keychron-v0-ultra" "audio" >}}

## Cinematography

{{< pad-keys "keychron-v0-ultra" "cinematography" >}}

## Export

{{< pad-keys "keychron-v0-ultra" "export" >}}

## Direct and the number pad {#direct-and-the-number-pad}

On Direct, the pad is a plain number pad for typing. **Fn** with **M4** gives you the same keys on any tab, and so does a number field in Brick while the pad is [linked](#linked-to-brick).

{{< pad-keys "keychron-v0-ultra" "direct" >}}

## While you hold Fn {#fn}

The capture, panel, and playback keys here are for Animation. The others work on any tab. The pad prints 2.4 GHz on **✕**, but this firmware keeps that key for the emergency stop.

{{< pad-keys "keychron-v0-ultra" "fn" >}}

Hold **Fn**, **9**, and **1** for 3 seconds to reset the pad to factory settings.

## Flash the pad

You can flash the pad from this page, in Chrome, Edge, or another Chromium browser on a computer. Firefox and Safari can’t reach the pad.

{{< note warning >}}
Use only the firmware offered here, or an image `build.sh` made. The pad refuses a damaged image, but **firmware that doesn’t start can’t be replaced over USB**, and there is no known way to recover the pad without opening it.
{{< /note >}}

1. Plug the pad in with its cable, set its switch to the cable, and close the Keychron Launcher.
2. Click **Connect the Pad** and pick the pad.
3. If no firmware is listed under **To flash**, choose a file you [built](#build-the-firmware).
4. Click **Flash the Pad**, and leave the cable in until the pad’s lights come back.

{{< pad-flasher >}}

The first start clears any keys and macros you stored with the Keychron Launcher.

On Linux, the browser needs access to the pad’s `/dev/hidraw` device. The [firmware’s README](https://github.com/AquaMorph/Brick/tree/main/firmware/controllers/keychron-v0-ultra#linked-to-brick) has a rule that gives it.

## Build the firmware

To change the firmware, or when this page has none to offer, build it from Brick’s source. You need Git, Bash, Python 3.10 or later, and about 3 GB of space. You also need Podman or Docker, except on a Mac with Apple silicon.

{{< copy >}}
```sh
git clone https://github.com/AquaMorph/Brick.git
cd Brick/firmware/controllers/keychron-v0-ultra
./build.sh
```
{{< /copy >}}

This writes `out/brick-pad.bin`, which you can [flash from this page](#flash-the-pad).

### Flash it from the command line

The flashing tool needs Python 3.10 or later. The commands here are for macOS. On Linux, put `sudo` before each. On Windows, put `py` before each instead, as in `py flash.py info`. The tool hasn’t been tried with a pad on Windows yet.

1. Check that the tool finds the pad, and see which firmware it runs:

   ```sh
   ./flash.py info
   ```

   If macOS doesn’t let it open the pad, allow your terminal under **System Settings → Privacy & Security → Input Monitoring**.

2. Send the firmware:

   ```sh
   ./flash.py flash out/brick-pad.bin
   ```

## Go back to Keychron’s firmware

Use the firmware update in the Keychron Launcher. You can also build Keychron’s own firmware from its source and flash that:

```sh
./build.sh --stock
./flash.py flash out/keychron-stock.bin
```

## Change the keys

The keys are in `config/keychron_v0_ultra_ansi.keymap` and the lights in `src/brick_pad.c`. The pad runs ZMK rather than QMK, because only [Keychron’s fork of ZMK](https://github.com/Keychron/zmk/tree/rtl8762g) supports its chip. The [firmware’s README](https://github.com/AquaMorph/Brick/tree/main/firmware/controllers/keychron-v0-ultra) covers the rest.
