# Keyboard

- **K1** — Keyboard shortcuts work on the Animation tab without needing to focus a specific control. Shortcuts are disabled while a text field has focus.

- **K2** — Default shortcuts on the Animation tab, which the user can change (K3):
  - <kbd>Enter</kbd>: capture frame (AT2); hold it to type how many frames to capture (AT46)
  - <kbd>Alt</kbd>+<kbd>2</kbd> to <kbd>Alt</kbd>+<kbd>9</kbd>, and <kbd>Alt</kbd>+<kbd>0</kbd> for 10 (<kbd>Option</kbd> on macOS): capture that many frames one after another (F40, AT45)
  - <kbd>Alt</kbd>+<kbd>Enter</kbd>: type how many frames, or seconds, to capture (F40, AT46)
  - <kbd>Space</kbd>: play/stop (AT3)
  - <kbd>Left</kbd>/<kbd>Right</kbd>: step to the previous/next frame
  - <kbd>Home</kbd>/<kbd>End</kbd>: go to the first/last frame
  - <kbd>Escape</kbd>: return to live view, letting go of the X-sheet's selection (AT40)
  - <kbd>Delete</kbd>: remove the selected frame (P8), the selected drawing while the drawing panel is shown (AT30), or clear the X-sheet's selection while it has one (AT40)
  - <kbd>Backspace</kbd> twice, the key labeled delete on macOS: remove the previous frame (AT39)
  - <kbd>R</kbd>: replace the selected frame with a new capture, or cancel replacing it (AT47)
  - <kbd>O</kbd>: toggle the live view overlay, onion skinning or the difference view (AT18)
  - <kbd>G</kbd>: toggle the composition guides (AT20)
  - <kbd>L</kbd>: toggle loop
  - <kbd>H</kbd>: toggle high resolution playback (AT5)
  - <kbd>T</kbd>: collapse or expand the timeline (AT17)
  - <kbd>X</kbd>: show or hide the X-sheet (AT26)
  - <kbd>V</kbd>: show or hide the reference video (AU10)
  - <kbd>D</kbd>: show or hide the drawing panel (AT28)
  - <kbd>N</kbd>: show or hide the notes (DT16)
  - <kbd>M</kbd>: mute or unmute the shot's audio during playback (AU8)
  - <kbd>Ctrl</kbd>+<kbd>Z</kbd> / <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Z</kbd>: undo / redo (Cmd on macOS)

- **K3** — Every keyboard shortcut can be changed on the Keyboard Shortcuts page of Settings (F21). Each command has up to three shortcuts, any of which runs it, and can have none. A shortcut is a key, or up to three keys held together, with any modifiers (Ctrl, Cmd on macOS, Control, Alt, and Shift); keys held together run their command when the last of them is pressed while the others are held, in any order, and a key held with others that make no shortcut together still runs its own. The page lists every command grouped as Keyboard Shortcuts groups them (F13), with its shortcuts, and a search narrows the list to the commands whose name or shortcuts match. A shortcut is never a modifier key on its own. Clicking a command's add button waits for keys to be pressed, shows them as they are held, and gives them to the command once they are all let go; every key is taken meanwhile, so Escape and Enter can be given too, and clicking the button again, or picking another page, stops waiting. Clicking a shortcut removes it. Each command, and every command at once, can be returned to its default shortcuts. The shortcuts change when the user saves the dialog, and only the commands the user changed are saved, with the application settings (P11), not the project. Digits are matched by their place on the keyboard, whatever character Shift makes them type (F19).

- **K4** — A shortcut belongs to at most one command wherever it works: a File or Window menu shortcut, or the emergency stop's (MC16), which work on every tab, to no other command, and an Audio, Lighting, Cinematography, MOCO, Animation, or Export tab shortcut to no other command on its tab or among those, so the same key, such as Enter, can capture on two tabs, and Space can play on five. These work while a text field has focus (F10, F19), so they must hold Ctrl (Cmd on macOS), Control, or Alt, or be a function key, and never take a key from typing. A shortcut that breaks either rule, or a fourth shortcut, is refused with a message saying why and naming the command that has it. So is one holding a key controller firmware sends (K10).

- **K5** — Menus, tooltips, the project picker (P2), and Keyboard Shortcuts (F13) show the shortcuts as the user set them. A menu entry, and an action of the project picker, shows a command's first shortcut. On macOS the system menu bar reads the first shortcut of a File or Window menu command, where it can show its key, and the program reads the others; while Settings waits for a shortcut (K3) the menu bar reads none, so the key pressed reaches Settings.

- **K6** — Settings → Control Pads (F21) provides independent, opt-in numpad and programmable F13–F24 layouts. The Capture layout uses keypad Enter for one frame (hold for a count, AT46), + for two frames (AT45), and 0 and 5 for playback. F13 and F16 capture one and two frames respectively. Review omits capture commands. Blank starts unassigned. Changing layouts retains learned inputs. Resetting one key or the whole layout restores the original physical inputs and the chosen layout’s commands. Save persists changes outside the project and Cancel discards them.

- **K7** — With Animation active and focused, the enabled pad consumes its unmodified physical keys before keyboard shortcuts, including unassigned keys. Conflicting shortcuts are identified in Settings. Modifier combinations, text entry, menus and dialogs retain their normal handling. Presses repeat only for repeatable commands. Losing focus cancels a pending capture press. A held capture key cannot answer the count dialog.

- **K8** — In Control Pads a physical press selects and lights a key without running its command. Learn Key records one unmodified physical key, excluding modifiers, locks, Escape and inputs reserved for other pad positions. Escape cancels learning. A focused search field accepts keypad text and Enter assigns the first match without saving the dialog.

- **K9** — Firmware in `firmware/controllers/`, a folder for each pad, makes a pad a controller for Brick, with nothing to set up in the program and whatever the user's shortcuts are. The one for the Keychron V0 Ultra 8K has a layer of keys for each tab, sending the keys Brick keeps for firmware (K10), and lights each key in the color of what it does there. Its knob steps through the tabs in Brick and their layers together, in their order and around the ends, while M1 is held. Nothing else on the pad changes the tab, which leaves the rest of its left column but Fn free. Otherwise the knob steps through the frames, or dims the lights on Cinematography, which has none. On Animation, 1, 2, 3, and . are the playback options in the transport bar's order (AT14): the . key plays only the last frames, or all of them again, and sets how many with the knob while it is held (AT7). 4, 5, and 6 show and hide the drawings, the guides, and the overlay, in the bar's order too, and 6 sets the onion skin's opacity with the knob while it is held, and pressing the knob then sets the default (AT8). Its top right key is the emergency stop (MC16) on every layer. It is linked to the program (CL1), so it follows the tab Brick is on. Where it cannot be, it does not know the tab, and a tab changed in the program leaves the pad on its layer; the knob still goes to the tab next to the one the program is on. It is built from pinned sources of Keychron's fork of ZMK, the only firmware that supports the pad, and `flash.py` sends it over USB on Linux, macOS, and Windows, with nothing but Python, refusing an image for another keyboard. A build carries Brick's version (B8) and the short hash of the commit it was built from, marked when the firmware's sources had uncommitted changes, and `flash.py` says it for an image and for the pad, or that there is none, as in Keychron's own firmware. The documentation (B21) draws the pad with what each key does on each layer, from `website/data/pads/`.

- **K10** — Every command also has a key for controller firmware, such as QMK or ZMK, that the user cannot change, so a controller runs the command whatever its shortcuts are set to (K3), even none:
  - Each is one key held with Ctrl, Alt, and Shift, and on macOS Control, Option, and Shift, so the same firmware works on every platform. Keys are matched by their place on the keyboard, whatever its layout. They leave out the keys desktops use with those modifiers.
  - Commands that do the same on different tabs, such as playing, share a key, and the tab shown says which runs. No two commands of a key work at the same time.
  - They work where the command's shortcuts do (K1, K4), and a key held repeats, or captures a count (AT46), as a shortcut does. One that runs nothing does nothing, and never edits a text field. In a dialog, the capture key is Enter and the live view key is Escape, so a controller can answer it.
  - They are not listed in Settings, menus, or tooltips. Pressing one in Keyboard Shortcuts (F13) finds what it runs. They cannot be given to a command (K4), and one saved for a command before is left out.
  - `firmware/keys/` names them for ZMK and QMK, which a test compares with the program's own list. A key never changes once released, since controllers already flashed send it.
  - A linked pad says which key was pressed instead of typing it (CL4).

- **K11** — In a number field, one a number is dragged or typed in, the plus key never types a plus. Where the unit can be typed after the number, it adds the unit to the end, or removes it when it is there: the s of seconds for how many frames to capture (AT46), and a motor's unit for the position to send it to (MC10). Where the unit is fixed, it does nothing. So a number pad, which has no letters, can type everything the field takes. A linked pad is a number pad while such a field has the keyboard (CL3). Fields for text, such as names, notes, network addresses, and hex colors, are not number fields.
