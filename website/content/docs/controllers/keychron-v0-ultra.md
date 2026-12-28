---
title: Keychron V0 Ultra 8K
description: Turn this number pad into a controller for Brick, with a layer of lit keys for each tab.
weight: 1
---

This firmware gives each of Brick’s tabs its own layer of keys. Each key is lit in the color of what it does there, and the knob steps through your frames.

{{< pad "keychron-v0-ultra" >}}

It is only for the V0 Ultra 8K (USB ID `3434:0c00`). To set it up, [build the firmware](#build-the-firmware), then [flash the pad](#flash-the-pad).

## Before you start

- **Build Brick and the firmware from the same source.** The pad sends keys that older versions of Brick don’t know.
- **Set any shortcuts you like.** The pad’s keys work whatever you change in [Settings](../../settings/#keyboard-shortcuts).
- **Leave [Control Pads](../../settings/#controllers) as it is.** The pad doesn’t need it.
- **Use Bluetooth if Brick runs on Linux.** The pad then [follows Brick](#over-bluetooth-on-linux). Otherwise it can’t tell which tab you’re on, so if you change tabs with the mouse or keyboard, press that tab’s key on the pad to match.

## Keys on every tab

- **Knob**: turn it to go back or forward a frame, and press it to return to live view or deselect. On Cinematography, and while you hold **Fn**, it dims the pad’s lights instead.
- **M1** to **M4** open Animation, Cinematography, Lighting, and MOCO.
- **M5** is **Fn**. Hold it and press **M1**, **M2**, or **M3** to open Export, Direct, or Audio.
- **✕**, at the top right, is the [emergency stop](../../moco-tab/#emergency-stop) for every MOCO rig. It is lit red on every tab.

{{< note warning >}}
Unless the pad is [linked to Brick](#over-bluetooth-on-linux), the emergency stop works only while Brick has the keyboard’s focus. Either way, keep a switch within reach that cuts the motors’ power.
{{< /note >}}

### Over Bluetooth on Linux

Set the pad’s switch to Bluetooth and pair it with your computer. Brick finds the pad by itself within a few seconds, and the two are linked:

- The pad changes layers with Brick, however you change tabs.
- Other programs don’t see the pad’s Brick keys.
- The emergency stop works even while you’re in another program. The other keys need Brick’s window to have the keyboard’s focus.
- The pad goes dark while the camera takes a picture, so it doesn’t light your set.
- After an emergency stop, **✕** blinks until you resume the rig.

With the cable, 2.4 GHz, Windows, or macOS, the pad’s keys work as a keyboard’s.

### What the colors mean

A key lights up in the color of what it does. On this page, the bar at the bottom of a key is its color. Keys with nothing to do on a tab stay dark, and the tabs you aren’t on are dim.

{{< pad-colors "keychron-v0-ultra" >}}

## Animation

{{< pad-keys "keychron-v0-ultra" "animation" >}}

To capture a longer [series](../../animation-tab/#capture-a-series), hold **Fn** and press a digit.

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

On Direct, the pad is a plain number pad for typing. **Fn** with **M4** gives you the same keys on any tab.

{{< pad-keys "keychron-v0-ultra" "direct" >}}

## While you hold Fn {#fn}

The capture, panel, and playback keys here are for Animation. The others work on any tab. The pad prints 2.4 GHz on **✕**, but this firmware keeps that key for the emergency stop.

{{< pad-keys "keychron-v0-ultra" "fn" >}}

Hold **Fn**, **9**, and **1** for 3 seconds to reset the pad to factory settings.

## Build the firmware

There is no ready-made download, so you build it from Brick’s source. You need Git, Bash, Python 3.10 or later, Podman or Docker, and about 3 GB of space.

{{< copy >}}
```sh
git clone https://github.com/AquaMorph/Brick.git
cd Brick/firmware/controllers/keychron-v0-ultra
./build.sh
```
{{< /copy >}}

This writes `out/brick-pad.bin`.

## Flash the pad

The flashing tool needs Python 3.10 or later. The commands here are for macOS. On Linux, put `sudo` before each. On Windows, put `py` before each instead, as in `py flash.py info`. The tool hasn’t been tried with a pad on Windows yet.

{{< note warning >}}
Flash only an image `build.sh` made. The pad refuses a damaged image, but **firmware that doesn’t start can’t be replaced over USB**, and there is no known way to recover the pad without opening it.
{{< /note >}}

1. Plug the pad in with its cable, set its switch to the cable, and close the Keychron Launcher.
2. Check that the tool finds the pad:

   ```sh
   ./flash.py info
   ```

   If macOS doesn’t let it open the pad, allow your terminal under **System Settings → Privacy & Security → Input Monitoring**.

3. Send the firmware:

   ```sh
   ./flash.py flash out/brick-pad.bin
   ```

4. Leave the cable in until the pad’s lights come back.

The first start clears any keys and macros you stored with the Keychron Launcher.

## Go back to Keychron’s firmware

Use the firmware update in the Keychron Launcher. You can also build Keychron’s own firmware from its source and flash that:

```sh
./build.sh --stock
./flash.py flash out/keychron-stock.bin
```

## Change the keys

The keys are in `config/keychron_v0_ultra_ansi.keymap` and the lights in `src/brick_pad.c`. The pad runs ZMK rather than QMK, because only [Keychron’s fork of ZMK](https://github.com/Keychron/zmk/tree/rtl8762g) supports its chip. The [firmware’s README](https://github.com/AquaMorph/Brick/tree/main/firmware/controllers/keychron-v0-ultra) covers the rest.
