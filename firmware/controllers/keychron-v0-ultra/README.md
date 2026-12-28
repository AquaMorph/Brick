# Brick for the Keychron V0 Ultra 8K

Firmware that makes a Keychron V0 Ultra 8K number pad a controller for Brick. Each tab has its own layer of keys, each key is lit in the color of what it does there, and the knob turns through the frames.

The pad runs ZMK, not QMK: its Realtek RTL8762G chip is only supported by [Keychron's fork of ZMK](https://github.com/Keychron/zmk/tree/rtl8762g). This folder holds what Brick changes, and `build.sh` fetches the rest.

## Keys

The pad sends Brick's default keyboard shortcuts, so it works with nothing to set up in Brick. If you have changed a shortcut in Settings, its key on the pad stops working. The pad does not know which tab Brick is on. If you change tabs with the mouse, press that tab's key on the pad.

These are the same on every layer:

| Key | Does |
| --- | --- |
| Top right, red | Emergency stop for every MOCO motor. Brick must have the keyboard's focus, so it does not replace a switch that cuts the power |
| M1, M2, M3, M4 | Animation, Cinematography, Lighting, MOCO |
| Fn (M5) with M1, M2, M3 | Export, Direct, Audio |
| Fn with M4 | A plain number pad, and back |
| Knob | A frame back or forward. On Cinematography, and with Fn, it dims the lights |
| Knob, pressed | Back to the live view, or deselect |

### Animation

The number pad is Brick's own Capture layout, so there is no need to turn on Settings → Control Pads.

| | | | | |
| --- | --- | --- | --- | --- |
| *Knob* | Replace frame | Remove frame | Remove previous (press twice) | **Emergency stop** |
| *M1* | X-sheet | Undo | Redo | Mute |
| *M2* | First frame | Live view | Last frame | Capture 2 |
| *M3* | Back | Play | Forward | |
| *M4* | Guides | Loop | Overlay | **Capture**, or hold to type a count |
| *Fn* | Play | | Capture a count | |

With Fn held, 2 to 9 capture that many frames, and 0 captures 10. The others are drawing (/), reference video (*), notes (-), high resolution (+), timeline (1), and capture a count (Enter).

### Lighting and MOCO

As Animation for moving through the frames, undo, redo, and the X-sheet, and:

| Key | Lighting | MOCO |
| --- | --- | --- |
| Enter | Add a key | Add a key |
| + | Select every key | Key every motor where it is |
| 1 and 3 | Previous and next key | Previous and next key |
| 8 and 2 | Deselect (8) | Move the position up and down a step |
| Second top key | Remove the key | Remove the key |
| First and third top keys | Move the key a frame earlier or later | |
| - | Notes | Notes |

### Audio, Cinematography, and Export

- **Audio**: the digits mark mouths, as they do on the keyboard. - and + pick the character above and below, Enter plays, and . shows the notes. The top keys move the selected sound earlier, remove it, and move it later.
- **Cinematography**: Enter captures a test shot, and - shows the notes.
- **Export**: 7 and 9 for the first and last frame, 4 and 6 to step, and 5, 0, or Enter to play.

### The Pad Itself

With Fn held, the first three top keys pick Bluetooth 1 to 3, and Num picks 2.4 GHz; hold one for 3 seconds to pair. The . key turns the lights off and on. Fn, 9, and 1 held for 3 seconds is the factory reset.

On macOS, Brick's shortcuts use Cmd where the pad sends Ctrl, so the tab keys, undo, redo, and select every key do not work there yet.

## Building

You need Podman or Docker, Python 3.10 or later, and about 3 GB of space:

```sh
./build.sh           # out/brick-pad.bin
./build.sh --stock   # out/keychron-stock.bin, Keychron's own, to go back to
```

## Flashing

This is for the V0 Ultra 8K (USB ID `3434:0c00`) only. Plug the pad in with a cable, set its switch to the cable, and close the Keychron Launcher. On Linux:

```sh
sudo ./flash.py info                      # what the pad runs now
sudo ./flash.py flash out/brick-pad.bin
```

The pad checks an image before it starts it, so one that is cut off or damaged does no harm. But **firmware that does not start cannot be replaced over USB**, and there is no known way to recover the pad from it without opening it. Do not unplug the pad until its lights come back.

The first start clears the keys and macros stored by the Keychron Launcher, since they would replace this keymap's. To go back, flash `out/keychron-stock.bin`, or use the Launcher's firmware update.

## Changing It

- `config/keychron_v0_ultra_ansi.keymap`: the keys.
- `src/brick_pad.c`: the lights, laid out as the keys are. Change it with the keymap. It also refuses to build a layer without a knob binding, which would crash the pad as it starts.
- `patches/brick-pad.patch`: draws the lights, counts the knob's first click after it changes direction, keeps the tab keys when the Launcher's keys are reset, and sets a new build date in `launcher.h`. The pad clears the Launcher's keys when that date changes, so change it when you add or remove a layer.
- `config/west.yml`: the exact versions of Keychron's sources.
