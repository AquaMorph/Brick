# Keys for Controller Firmware

Every command in Brick has a key that never changes, for the firmware of keyboards, number pads, and macro pads. It runs its command whatever shortcuts are set in Settings, on Linux, Windows, and macOS alike, and with any keyboard layout.

Each is one key held with Ctrl, Alt, and Shift, which QMK calls Meh. The headers here name them all:

- `brick_zmk.h` for ZMK
- `brick_qmk.h` for QMK

Copy the one you need beside your keymap.

ZMK:

```c
#include <dt-bindings/zmk/keys.h>
#include "brick_zmk.h"

bindings = <&kp BRICK_CAPTURE &kp BRICK_PLAY>;
```

QMK:

```c
#include QMK_KEYBOARD_H
#include "brick_qmk.h"

const uint16_t PROGMEM keymaps[][MATRIX_ROWS][MATRIX_COLS] = {
    [0] = LAYOUT(BRICK_CAPTURE, BRICK_PLAY),
};
```

In VIA, which has no names for them, type the key itself, such as `MEH(KC_ENT)`.

## What to Know

- Commands that do the same on different tabs share a key, so `BRICK_PLAY` plays on whichever tab is shown.
- `BRICK_DIGIT_0` to `BRICK_DIGIT_9` mark a mouth on the Audio tab. On the Animation tab, 2 to 9 capture that many frames, and 0 captures 10.
- Holding `BRICK_CAPTURE` on the Animation tab asks how many frames to capture. `BRICK_REMOVE_PREVIOUS` must be pressed twice.
- In a dialog, `BRICK_CAPTURE` is Enter and `BRICK_LIVE_OR_DESELECT` is Escape. The other keys do nothing there, except `BRICK_EMERGENCY_STOP`.
- While you type in a text field, only the keys that work on every tab run.
- Brick must have the keyboard's focus.
- Firmware that can send more than keys can also [talk with Brick](../../docs/specs/controller-link.md), which tells it the tab and more. Only Bluetooth on Linux works so far.

## Changing Them

The keys are listed in `crates/brick/src/firmware_keys.rs`, and Brick's tests compare the headers with it. Never change or reuse a released key, since controllers people have already flashed send it. Give a new command a new key.
