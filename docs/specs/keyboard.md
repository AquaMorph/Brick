# Keyboard

- **K1** — Keyboard shortcuts work on the Animation tab without needing to focus a specific control. Shortcuts are disabled while a text field has focus.
- **K2** — Default shortcuts on the Animation tab, which the user can change (K3):
  - <kbd>Enter</kbd>: capture frame (AT2)
  - <kbd>Space</kbd>: play/stop (AT3)
  - <kbd>Left</kbd>/<kbd>Right</kbd>: step to the previous/next frame
  - <kbd>Home</kbd>/<kbd>End</kbd>: go to the first/last frame
  - <kbd>Escape</kbd>: return to live view
  - <kbd>Delete</kbd>, and on macOS also <kbd>Backspace</kbd>, the key labeled delete: remove the selected frame (P8)
  - <kbd>O</kbd>: toggle the live view overlay, onion skinning or the difference view (AT18)
  - <kbd>G</kbd>: toggle the composition guides (AT20)
  - <kbd>L</kbd>: toggle loop
  - <kbd>H</kbd>: toggle high resolution playback (AT5)
  - <kbd>T</kbd>: collapse or expand the timeline (AT17)
  - <kbd>X</kbd>: show or hide the X-sheet (AT26)
  - <kbd>Ctrl</kbd>+<kbd>Z</kbd> / <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Z</kbd>: undo / redo (Cmd on macOS)
- **K3** — Every keyboard shortcut (F10, F19, CT15, K2) can be changed on the Keyboard Shortcuts page of Settings (F21). Each command has up to three shortcuts, any of which runs it, and can have none. A shortcut is a key, or up to three keys held together, with any modifiers (Ctrl, Cmd on macOS, Control, Alt, and Shift); keys held together run their command when the last of them is pressed while the others are held, in any order, and a key held with others that make no shortcut together still runs its own. The page lists every command grouped as Keyboard Shortcuts groups them (F13), with its shortcuts, and a search narrows the list to the commands whose name or shortcuts match. A shortcut is never a modifier key on its own. Clicking a command's add button waits for keys to be pressed, shows them as they are held, and gives them to the command once they are all let go; every key is taken meanwhile, so Escape and Enter can be given too, and clicking the button again, or picking another page, stops waiting. Clicking a shortcut removes it. Each command, and every command at once, can be returned to its default shortcuts. The shortcuts change when the user saves the dialog, and only the commands the user changed are saved, with the application settings (P11), not the project. Digits are matched by their place on the keyboard, whatever character Shift makes them type (F19).
- **K4** — A shortcut belongs to at most one command wherever it works: a File or Window menu shortcut, which works on every tab, to no other command, and a Cinematography or Animation tab shortcut to no other command on its tab or in those menus, so the same key, such as Enter, can capture on both tabs. File and Window menu shortcuts work while a text field has focus (F10, F19), so they must hold Ctrl (Cmd on macOS), Control, or Alt, or be a function key, and never take a key from typing. A shortcut that breaks either rule, or a fourth shortcut, is refused with a message saying why and naming the command that has it.
- **K5** — Menus, tooltips, and Keyboard Shortcuts (F13) show the shortcuts as the user set them. A menu entry shows a command's first shortcut. On macOS the system menu bar reads the first shortcut of a File or Window menu command, where it can show its key, and the program reads the others; while Settings waits for a shortcut (K3) the menu bar reads none, so the key pressed reaches Settings.
