---
title: Your own firmware
description: Run Brick’s commands from any QMK or ZMK keyboard, whatever your shortcuts are.
weight: 2
---

Every command in Brick has a key that never changes, for keyboards and pads you program yourself. It runs its command whatever shortcuts you set, on Linux, Windows, and macOS.

Each is one key held with {{< kbd "Ctrl" >}}, {{< kbd "Alt" >}}, and {{< kbd "Shift" >}}, which QMK calls Meh.

## Add them to your keymap

Brick’s source has a header for [ZMK](https://github.com/AquaMorph/Brick/blob/main/firmware/keys/brick_zmk.h) and one for [QMK](https://github.com/AquaMorph/Brick/blob/main/firmware/keys/brick_qmk.h). Copy the one you need beside your keymap and include it, then use the names below:

- **ZMK**: `&kp BRICK_CAPTURE`
- **QMK**: `BRICK_CAPTURE`
- **VIA**: the key itself, such as `MEH(KC_ENT)`

To check a key, open **Help → Keyboard Shortcuts** and press it. Brick shows what it runs.

## How they work

- A key works on the tab you’re on, so one play key plays on every tab that can.
- Hold the capture key on Animation to choose how many frames to capture.
- In a dialog, the capture key is {{< kbd "Enter" >}} and the live view key is {{< kbd "Escape" >}}.
- While you type in a text field, only the keys for every tab work.
- Brick must have the keyboard’s focus, for the emergency stop too.

## The keys

The key column has QMK’s names, without Meh.

### Every tab

| Name | Key | Does |
|---|---|---|
| `BRICK_EMERGENCY_STOP` | `KC_E` | Emergency stop for every MOCO rig |
| `BRICK_TAB_DIRECT` | `KC_F13` | Open Direct |
| `BRICK_TAB_AUDIO` | `KC_F14` | Open Audio |
| `BRICK_TAB_LIGHTING` | `KC_F15` | Open Lighting |
| `BRICK_TAB_CINEMATOGRAPHY` | `KC_F16` | Open Cinematography |
| `BRICK_TAB_MOCO` | `KC_F17` | Open MOCO |
| `BRICK_TAB_ANIMATION` | `KC_F18` | Open Animation |
| `BRICK_TAB_EXPORT` | `KC_F19` | Open Export |
| `BRICK_NEXT_TAB` | `KC_BSLS` | Next tab |
| `BRICK_PREVIOUS_TAB` | `KC_GRV` | Previous tab |
| `BRICK_NEW_PROJECT` | `KC_F` | New project |
| `BRICK_OPEN_PROJECT` | `KC_I` | Open project |
| `BRICK_SAVE_PROJECT_AS` | `KC_S` | Save project as |
| `BRICK_CLOSE_PROJECT` | `KC_W` | Close project |
| `BRICK_SETTINGS` | `KC_F20` | Settings |
| `BRICK_QUIT` | `KC_Q` | Quit |

### The tab you’re on

| Name | Key | Does |
|---|---|---|
| `BRICK_PLAY` | `KC_SPC` | Play or stop |
| `BRICK_FIRST_FRAME` | `KC_HOME` | First frame |
| `BRICK_PREVIOUS_FRAME` | `KC_COMM` | Previous frame |
| `BRICK_NEXT_FRAME` | `KC_DOT` | Next frame |
| `BRICK_LAST_FRAME` | `KC_END` | Last frame, or the end of the shot |
| `BRICK_LIVE_OR_DESELECT` | `KC_SLSH` | Back to live view on Animation, or deselect |
| `BRICK_REMOVE` | `KC_Z` | Remove what is selected |
| `BRICK_UNDO` | `KC_U` | Undo |
| `BRICK_REDO` | `KC_Y` | Redo |
| `BRICK_XSHEET` | `KC_X` | X-sheet |
| `BRICK_NOTES` | `KC_N` | Notes |
| `BRICK_CAPTURE` | `KC_ENT` | Capture a frame, or a test shot on Cinematography |

### Lighting, MOCO, Audio, and Animation

| Name | Key | Does |
|---|---|---|
| `BRICK_ADD_KEY` | `KC_K` | Add a key (Lighting, MOCO) |
| `BRICK_KEY_ALL_MOTORS` | `KC_J` | Set a key for every motor (MOCO), or set the onion skin back to 50% (Animation) |
| `BRICK_SELECT_ALL_KEYS` | `KC_A` | Select every key (Lighting, MOCO), or show or hide all drawings (Animation) |
| `BRICK_PREVIOUS_KEY` | `KC_LBRC` | Previous key (Lighting, MOCO), or a fainter onion skin (Animation) |
| `BRICK_NEXT_KEY` | `KC_RBRC` | Next key (Lighting, MOCO), or a stronger onion skin (Animation) |
| `BRICK_MOVE_EARLIER` | `KC_SCLN` | Move the selection a frame earlier (Audio, Lighting, MOCO), or hold the frame one frame shorter (Animation) |
| `BRICK_MOVE_LATER` | `KC_QUOT` | Move the selection a frame later (Audio, Lighting, MOCO), or hold the frame one frame longer (Animation) |
| `BRICK_UP` | `KC_EQL` | Previous character (Audio), increase the position (MOCO), or play one more of the last frames (Animation) |
| `BRICK_DOWN` | `KC_MINS` | Next character (Audio), decrease the position (MOCO), or play one fewer of the last frames (Animation) |
| `BRICK_OVERLAY` | `KC_O` | Select the lane above (Audio, Lighting, MOCO), or onion skin or difference (Animation) |
| `BRICK_GUIDES` | `KC_G` | Select the lane below (Audio, Lighting, MOCO), or composition guides (Animation) |
| `BRICK_DIGIT_0` to `BRICK_DIGIT_9` | `KC_0` to `KC_9` | Mark a [mouth](../../audio-tab/#lip-sync) (Audio), or capture 2 to 9 frames, and 10 for 0 (Animation) |

### Animation

| Name | Key | Does |
|---|---|---|
| `BRICK_CAPTURE_COUNT` | `KC_C` | Capture a number of frames you type |
| `BRICK_REMOVE_PREVIOUS` | `KC_B` | Remove the frame just captured (press twice) |
| `BRICK_REPLACE` | `KC_P` | Replace the selected frame |
| `BRICK_LOOP` | `KC_L` | Loop |
| `BRICK_LAST_FRAMES` | `KC_BSPC` | Play only the last frames |
| `BRICK_HIGH_RES` | `KC_H` | High resolution playback |
| `BRICK_TIMELINE` | `KC_T` | Collapse the timeline |
| `BRICK_WIDER_FRAMES` | `KC_PPLS` | Make the timeline’s frames wider |
| `BRICK_NARROWER_FRAMES` | `KC_INS` | Make the timeline’s frames narrower |
| `BRICK_REFERENCE` | `KC_V` | Reference video |
| `BRICK_DRAWING` | `KC_D` | Drawing panel |
| `BRICK_MUTE` | `KC_M` | Mute the audio |
