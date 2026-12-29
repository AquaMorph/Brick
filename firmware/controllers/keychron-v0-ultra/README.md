# Brick for the Keychron V0 Ultra 8K

Firmware that makes a Keychron V0 Ultra 8K number pad a controller for Brick. Each tab has its own layer of keys, each key is lit in the color of what it does there, and the knob turns through the frames.

The pad runs ZMK, not QMK: its Realtek RTL8762G chip is only supported by [Keychron's fork of ZMK](https://github.com/Keychron/zmk/tree/rtl8762g). This folder holds what Brick changes, and `build.sh` fetches the rest.

## Keys

The pad sends the [keys Brick keeps for firmware](../../keys/README.md), so there is nothing to set up in Brick, and it works whatever shortcuts you have set, on Linux, Windows, and macOS. Brick must be a version that has those keys. The pad and Brick are [linked](#linked-to-brick), so the pad follows the tab you are on. Over Bluetooth on Windows it cannot be, and does not know the tab: keep to M1 and the knob to change tabs. If the two get out of step, connect the pad with the cable, with its switch set to the cable, until it follows Brick again.

These are the same on every layer:

| Key | Does |
| --- | --- |
| Top right, red | Emergency stop for every MOCO motor. Unless the pad is linked, Brick must have the keyboard's focus. It does not replace a switch that cuts the power |
| M1, held, with the knob | The next or previous tab, in Brick's order and around the ends. Nothing else on the pad changes the tab |
| M2, held, with the knob | Drags. On Animation, how long the frame is held: the selected one, or in live view the one last captured. On Lighting and MOCO the selected keys, and on Audio the selected sound, along the timeline. Undo takes back the whole drag, until you pause for a second |
| M3, held, with the knob | Selects the lane above or below on the timeline: a light on Lighting, an axis on MOCO, and a sound on Audio. On Animation it makes the timeline's frames wider or narrower, and pressed, it collapses or expands the timeline |
| M4, and Fn with M1, M2, or M3 | Nothing yet |
| Fn (M5) | Held, more keys |
| Fn with M4 | A plain number pad, and back. While the pad is linked, number fields in Brick turn it on by themselves |
| Knob | A frame back or forward. On Cinematography, and with Fn, it dims the lights |
| Knob, pressed | Back to the live view, or deselect |

### Animation

1, 2, 3, and . are the playback options, and 4, 5, and 6 what shows over the viewer, in the order Brick has them below it. The knob steps through the frames. The rest of the number pad is as in Brick's own Capture layout, so there is no need to turn on Settings → Control Pads.

| | | | | |
| --- | --- | --- | --- | --- |
| *Knob* | Replace frame | Remove frame | Remove previous (press twice) | **Emergency stop** |
| *Tabs* | X-sheet | Undo | Redo | Remove previous (press twice) |
| *Drag* | First frame | Live view | Last frame | Capture 2 |
| Timeline, or held, with the knob, how wide its frames are | Drawings | Guides | Onion skin, or held, with the knob, how strong, and pressing the knob for 50% | |
| | Loop | High resolution | Mute | **Capture**, or hold to type a count |
| *Fn* | Play | | Only the last frames, or held, with the knob, how many | |

With Fn held, 2 to 9 capture that many frames, and 0 captures 10. The others are drawing (/), reference video (*), notes (-), timeline (1), and capture a count (Enter).

### Lighting and MOCO

Undo, redo, the X-sheet, and the first and last frames are as on Animation. 4 and 6 go back and forward a frame, 5 plays, and:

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

With Fn held, the first three top keys pick Bluetooth 1 to 3, and Num picks 2.4 GHz; hold one for 3 seconds to pair. If the computer shows a code, type it on the pad and press Enter: the keys are digits until then, whatever tab the pad is on. The . key turns the lights off and on. Fn, 9, and 1 held for 3 seconds is the factory reset.

## Building

You need Python 3.10 or later and about 3 GB of space. On Linux you also need Podman or Docker. On a Mac with Apple silicon you need neither: `build.sh` fetches the compiler and tools into `.workspace`, and installs nothing outside it.

```sh
./build.sh           # out/brick-pad.bin
./build.sh --stock   # out/keychron-stock.bin, Keychron's own, to go back to
```

The build is stamped with Brick's version and the commit it was built from, such as `2026.11.0+a49aa4d`, with a `*` after it when the firmware's sources had uncommitted changes. `./flash.py check` says what an image is, and `info` what the pad runs. The version Keychron's own tools show, such as `1.0.2`, is that of Keychron's sources, and is the same with or without Brick's changes.

## Flashing

This is for the V0 Ultra 8K (USB ID `3434:0c00`) only. [Brick's website](https://brick.aquamorph.com/docs/controllers/keychron-v0-ultra/#flash-the-pad) flashes it from Chrome or another Chromium browser, with the released firmware or a file you built. On Linux that needs the rule in [Linked to Brick](#linked-to-brick).

To flash it from the command line instead, plug the pad in with a cable, set its switch to the cable, and close the Keychron Launcher. On macOS:

```sh
./flash.py info                      # what the pad runs now
./flash.py flash out/brick-pad.bin
```

On Linux, put `sudo` before each. On Windows, put `py` before each, as in `py flash.py info`; this has not been tried on a pad yet. If macOS does not let the tool open the pad, allow the terminal under System Settings → Privacy & Security → Input Monitoring.

The pad checks an image before it starts it, so one that is cut off or damaged does no harm. But **firmware that does not start cannot be replaced over USB**, and there is no known way to recover the pad from it without opening it. Do not unplug the pad until its lights come back.

The first start clears the keys and macros stored by the Keychron Launcher, since they would replace this keymap's. To go back, flash `out/keychron-stock.bin`, or use the Launcher's firmware update.

## Releasing

A release holds, and the website offers, only firmware that has been tried on a pad (B45):

1. Run the **Pad firmware** workflow from GitHub's Actions tab. It builds the default branch and publishes a prerelease, such as `pad-firmware-1`.
2. Download its `brick-pad.bin`, flash it, and check that the pad starts, connects, and can be flashed again.
3. Put the two lines from the prerelease's notes in `tested.sha256`, in place of any there, and commit it.

Brick's next release has it. Until a newer build is named there, releases keep the one before.

## Linked to Brick

The pad and Brick talk to each other as [the specification](../../../docs/specs/controller-link.md) says, over the cable and 2.4 GHz on every system, and over Bluetooth on Linux and macOS. There is nothing to set up but, on Linux, the rule below. While they are linked:

- The pad follows the tab Brick is on.
- Its keys for Brick are not typed, so no other program reacts to them. They still run only while Brick has the keyboard's focus, except the emergency stop, which always works.
- While a number field in Brick has the keyboard, such as the one for how many frames to capture, the pad is the plain number pad, and then goes back. + adds or removes the unit where the field takes one, such as the s of seconds, - is Backspace, and the second small key types the minus. Backspace with no count left closes the window that asks how many frames to capture.
- The pad goes dark as you press a key that captures, and while the camera takes a picture or a series of them, and the emergency stop's key blinks until the rig is resumed.
- Backlight brightness, on the Control Pads page of Brick's Settings, and the knob where it dims the lights, set the same brightness.
- The pad says how full its battery is. Brick shows it on the Control Pads page of its Settings, and in its status bar at 20% or less.

Over Bluetooth on Windows, and once Brick closes, the pad types its keys instead.

On Linux, the cable and 2.4 GHz need access to the pad's raw HID device. Put this in `/etc/udev/rules.d/70-brick-pad.rules`, run `sudo udevadm control --reload`, and plug the pad in again:

```udev
KERNEL=="hidraw*", ATTRS{idVendor}=="3434", TAG+="uaccess"
```

To check the pad's side over Bluetooth on Linux, close Brick and run `./link_test.py`, which needs PyGObject.

## Changing It

- `config/keychron_v0_ultra_ansi.keymap`: the keys, by their names in `firmware/keys/brick_zmk.h`.
- `src/brick_pad.c`: the lights, laid out as the keys are. Change it with the keymap. It also refuses to build a layer without a knob binding, which would crash the pad as it starts.
- `src/behavior_tab_wheel.c`: M1, which held makes the knob go through the tabs, in the order the keymap lists them.
- `src/behavior_knob_key.c`: a key that does one thing pressed, and held gives the knob two others, as ., 6, and M3 on Animation do for the last frames, the onion skin, and the timeline. M2 has only the knob's, as does M3 on the other tabs.
- `src/behavior_knob_press.c`: the knob's press on Animation, which the key held can take.
- `src/brick_link.c`: the link to Brick, with the layer of each tab. Change it with the layers.
- `src/brick_version.c`: tells `flash.py` the version `build.sh` gave the build.
- `patches/brick-pad.patch`: draws the lights, gives Brick its keys while it is linked, counts the knob's first click after it changes direction, gives the knob to M1 and the keys above while they are held, keeps the tab keys and the knob's modifiers when the Launcher's keys are reset, as they are at the first start, answers `flash.py` with the version, and sets a new build date in `launcher.h`. The pad stores its keys and clears them only when that date changes, so change it whenever you change the keymap, or the pad goes on using the old one.
- `config/west.yml`: the exact versions of Keychron's sources.
