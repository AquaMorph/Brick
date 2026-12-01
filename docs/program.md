# Brick

Brick is a cross-platform stop motion application for Linux, Windows, and macOS.

## Program

- **R1** — Program will run natively on Linux, macOS, and Windows. The supported Linux package formats are deb, rpm, and AppImage. Windows is distributed as an MSI installer and macOS as a DMG containing an app bundle.
- **R2** — Program will support capturing images from both webcams and DSLRs.
- **R3** — Program must never delete captured images without explicit input from the user.
- **R4** — Program must be written in safe Rust. The only exception is foreign function interface code needed to talk to camera SDKs and platform camera APIs. That code must live in its own crate, expose a safe API, and document the invariants each `unsafe` block relies on.
- **R5** — The program is open source with the MIT license.
- **R6** — No GPL/LGPL/AGPL code, not even reading it: `cargo xtask licences --check`
- **R7** — The program must never export video footage. Exported footage will be frames only.
- **R8** — All project data must be self contained in the project save directory.
- **R9** — When the program is opened by default it will open the last project that was opened. If that project no longer exists or cannot be opened, the program shows the project picker (P2) with an error explaining why.
- **R10** — DSLR support for Canon is done with the EDSDK. The source code for which must not be included in this project. Documentation about how do take a download from Canon and install it into the build should be provided.
- **R11** — The program must build and run without the EDSDK installed. In that case DSLR support is compiled out and only webcams are available.
- **R12** — The program makes no network connections and collects no telemetry.
- **R13** — A crash or power loss must never lose a frame that was shown as captured, and must never leave a project in a state the program cannot open.

## Workflow

- **W1** — The only supported animation frame rates are 8, 12, 15, 24, and 30 fps.
- **W2** — The program guides you through different tabs, each designed for a different stage of the project.
- **W3** — The first tab is the Direct tab. This tab is used to break the film into scenes and manage which take is actively being worked on.
- **W4** — The second tab is Cinematography which is for adjusting camera settings and taking test photos to play with lighting and camera settings.
- **W5** — The third tab is Animation which is used for actually animating the take. It has tools like onion skinning, a difference view, and playback controls.
- **W6** — The fourth tab is Export, which writes frames out of the project (EX1-EX10).
- **W7** — Exactly one take is active at a time. The Cinematography window and captured test frames is tied to the active shot. Animation tabs always operate on the active take. The active scene and take is shown in the status bar on every tab.

## Projects

- **P1** — A project is organized as Project > Scene > Shot > Take > Frames.
- **P2** — The project picker lists recent projects and has actions to create a new project and open an existing one. It is shown on first launch, when R9 cannot open the last project, and after Close Project (F8).
- **P3** — Creating a project asks for a name, a save location, and a frame rate (W1). The save location starts at the folder picked in Settings (F22), or by default the operating system's folder for videos: Movies on macOS, Videos on Windows, and the XDG videos folder on Linux, or the home folder where there is none. The default frame rate is 24 fps. The frame rate can be changed later in project settings (F20).
- **P4** — The project directory is laid out as follows. Each level of the hierarchy (P1) is a directory containing a human readable config file describing that level.

  ```
  Project_Name/
  ├── project.conf
  ├── script/
  │   └── Film.fountain
  └── 0001_SCENE_ONE/
      ├── scene.conf
      └── 0001_SHOT_ONE/
          ├── shot.conf
          ├── audio/
          │   └── scene.wav
          ├── tests/
          │   ├── 000001.jpg
          │   ├── 000001.conf
          │   └── ...
          └── 0001_TAKE/
              ├── take.conf
              └── frames/
                  ├── preview/
                  │   ├── high_res/
                  │   │   ├── 000001.jpg
                  │   │   └── ...
                  │   └── low_res/
                  │       ├── 000001.jpg
                  │       └── ...
                  └── RAW/
                      ├── 000001.cr3
                      └── ...
  ```

- **P5** — Captured images are named with a six digit number (`000001`, `000002`, ...) assigned in capture order within their folder. A number is never reused, even after the image is moved to the trash (P8). Image files are never renamed or modified after capture. All files from one capture share the same number across `high_res/`, `low_res/`, and `RAW/`. Frame order and holds are defined only by `take.conf`, not by file numbers.
- **P6** — Every change is saved automatically. There is no save button. Config files are written atomically (write to a temporary file, then rename) so a crash can never leave a partially written config file.
- **P7** — A captured image is written and flushed to disk before it appears in the timeline.
- **P8** — Removing a frame, take, shot, or scene moves its images to a `.trash/` folder at the root of the project. Images are only permanently deleted when the user empties the project trash and confirms (R3, F20).
- **P9** — Generated data such as thumbnails and playback proxies is stored in `.cache/` at the root of the project. It can be deleted at any time and is rebuilt on demand.
- **P10** — Only one instance of the program may have a project open at a time. Opening a project that is already open shows an error instead of opening it twice.
- **P11** — Application settings that are not project data (recent projects, window layout, last used camera, theme, the folder for new projects (F22), the assumptions behind script length estimates (F23), the Animation tab's live view overlay and timeline frame width) are stored in the operating system's standard config directory.
- **P12** — Config files are TOML. `project.conf` holds project settings such as the frame rate (P3), the file name of the imported film script (DT12), and, in a `[guides]` table, the composition guides: whether they are shown, the aspect ratio guide and how dark its bars are, and which of the other guides are picked (CT4). `scene.conf` holds the scene name and notes, whether it is done (DT14), and, for a scene imported from a film script, in a `[script]` table, its scene heading and scene number in the script (DT10). `shot.conf` holds the shot name, notes, camera settings (CT7), chosen take (DT6), and the next take and test shot numbers so numbers are never reused (P5, DT2). `take.conf` holds the frame order, holds (AT10), notes, and the next frame number so numbers are never reused (P5). Each test shot has a config file holding the camera settings it was taken with (P15, CT11).
- **P13** — Scene and shot directories are named `NNNN_NAME`, where `NNNN` is the four digit position starting at `0001` and `NAME` is the user given name in upper case with spaces and characters that are not letters or digits replaced by underscores. Renaming or reordering a scene or shot renames its directory. Take directories are named `NNNN_TAKE`, where `NNNN` is the take number (DT2).
- **P14** — `preview/high_res/` holds the full resolution JPEG of each capture. `preview/low_res/` holds the live view frame shown at the moment of capture, used by the default animation preview (AT4). It is always the live view frame, for webcams and DSLRs alike, and never made from the captured image, so the preview matches what the animator was looking at. `RAW/` holds the camera RAW file when the camera captures RAW (C4) and keeps the camera's extension (for example `.cr3`).
- **P15** — Test shots (CT5) are stored in the shot's `tests/` folder, numbered the same way as frames (P5). Beside each test shot's JPEG is a TOML config file with the same number (`000001.conf`) recording every camera setting the camera reported when the test shot was taken. It is written before the JPEG.
- **P16** — Audio for a shot is stored in the shot's `audio/` folder.

## File Menu

- **F1** — The main window has a File menu. On macOS it lives in the system menu bar; on Linux and Windows it sits in a menu bar above the tab bar (U3). It is available on every tab.
- **F2** — The File menu contains, in order: New Project, Open Project, Open Recent, Save Project As, Project Settings (F20), Settings (F21), Close Project, and Quit. On macOS, Settings lives in the application menu instead, following platform convention.
- **F3** — New Project shows the create project dialog (P3). On success the new project is opened.
- **F4** — Open Project shows the operating system's folder picker. The chosen folder must contain a `project.conf`; otherwise an error explains why it cannot be opened (U5). Opening a project that is already open in another instance follows P10.
- **F5** — Open Recent is a submenu listing the recent projects (P11), most recent first, showing each project's name and path. Projects that no longer exist are shown disabled. The submenu ends with an action to clear the list. Clearing the list never touches project data.
- **F6** — There is no Save action, because every change is saved automatically (P6). Save Project As asks for a name and location and copies the whole project directory there, including `.trash/` but excluding `.cache/` (P9). The copy is then opened. The original project is left unchanged.
- **F7** — Save Project As writes to a temporary directory next to the destination and renames it into place when the copy is complete, so a failed or interrupted copy never leaves a partial project at the destination (R13). A copy into a location that already exists is refused.
- **F8** — Close Project closes the current project and shows the project picker (P2).
- **F9** — Opening, creating, or closing a project while one is open first closes the current project. No save prompt is shown. Any capture in progress finishes and is written to disk (P7) before the project closes, and playback stops.
- **F10** — Default shortcuts (Cmd instead of Ctrl on macOS): <kbd>Ctrl</kbd>+<kbd>N</kbd> new project, <kbd>Ctrl</kbd>+<kbd>O</kbd> open project, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>S</kbd> save project as, <kbd>Ctrl</kbd>+<kbd>W</kbd> close project, <kbd>Ctrl</kbd>+<kbd>,</kbd> settings (F21), <kbd>Ctrl</kbd>+<kbd>Q</kbd> quit. These work on every tab, including while a text field has focus.
- **F11** — The main window has a Help menu after the Window menu (F17), placed the same way as the File menu (F1). It is available on every tab and when no project is open.
- **F12** — The Help menu contains, in order: Keyboard Shortcuts, Report a Bug, Open Log Folder, and About Brick. On macOS, About Brick lives in the application menu instead, following platform convention.
- **F13** — Keyboard Shortcuts shows a dialog listing every shortcut (F10, F19, K2), grouped by where it applies.
- **F14** — Report a Bug opens the project's GitHub issues page (https://github.com/AquaMorph/Brick/issues/new) in the operating system's default browser, with the issue body filled in with the program version and the operating system name and version. The program itself sends nothing; the user fills in and submits the issue in the browser (R12).
- **F15** — Open Log Folder opens the log directory (B4) in the operating system's file manager so logs can be attached to bug reports (F14).
- **F16** — About Brick shows the program version, the MIT licence (R5), and the licences of bundled third party components, and a link to the project repository (https://github.com/AquaMorph/Brick) that opens in the default browser. It never checks for updates or opens a network connection (R12).
- **F17** — The main window has a Window menu between the View menu (U9) and the Help menu (F11), placed the same way as the File menu (F1). It is available on every tab and when no project is open.
- **F18** — The Window menu lists the tabs (W2) in order, with the current one checked. Picking one switches to that tab. The tabs are disabled when no project is open, and cannot be switched while a dialog is open or the project is being copied (F6). On macOS the menu also holds Minimize, Zoom, and Bring All to Front, following platform convention.
- **F19** — Default shortcuts (Cmd instead of Ctrl on macOS): <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>1</kbd> Direct, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>2</kbd> Cinematography, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>3</kbd> Animation, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>4</kbd> Export. They follow the tab order (W2) and work on every tab, including while a text field has focus. The digit is the key's place on the keyboard, whatever character Shift makes it type in the keyboard layout.
- **F20** — Project Settings opens a dialog with the project name, the frame rate (P3), and the space the project trash (P8) and cache (P9) take up. Changing the frame rate is meant to be rare, so the entry has no shortcut and is not offered anywhere else. The name and frame rate change only when the user saves the dialog. Renaming changes only the name shown in the program and the recent projects (F5), not the project directory. A new frame rate leaves captured images and frame order untouched; only how fast frames play changes. The trash and cache each show their number of files and size, with an action to empty them that is disabled while they are empty. Emptying the trash asks for confirmation in the dialog before anything is deleted (R3), and afterwards frame edits whose images it held can no longer be undone (AT11). A trash or cache being emptied is moved aside at once and deleted in the background, so the UI never waits for it; what a crash leaves is deleted the next time the project is opened and is never copied by Save Project As (F6). The dialog cannot be opened while the project is being copied (F6) or exported.
- **F21** — Settings opens a dialog with the application settings that are not project data (P11), saved with the application settings when the user saves the dialog. It is available on every tab and when no project is open, and cannot be opened while the project is being copied (F6).
- **F22** — Settings holds the folder new projects are saved in, which New Project fills in as the save location (P3). It can be typed or picked with the operating system's folder picker, and must be an existing folder. While none is picked, or the picked folder no longer exists, the default (P3) is used; the field shows the default greyed out, and an action returns it to the default.
- **F23** — Settings holds the assumptions behind script length estimates (DT13): the screen time a page of script runs, 60 seconds by default, and the lines of text on a page, 55 by default, the industry standard for a screenplay in the standard format. An action returns both to these defaults.

## Cameras

- **C1** — The camera abstraction supports live view, capture, and reading and writing settings. DSLRs and webcams both implement it.
- **C2** — Webcams are supported on Linux through V4L2, on Windows through Media Foundation, and on macOS through AVFoundation.
- **C3** — Canon DSLRs are supported through the EDSDK on all three platforms. Captured images are transferred directly to the computer, not saved to the camera's memory card.
- **C4** — When a DSLR is set to RAW+JPEG, both files are kept. The JPEG is stored in `preview/high_res/` and used for display, high resolution playback, and export by default. The RAW file is stored in `RAW/` for the user (P14). A DSLR set to save no JPEG (RAW or HEIF only) is switched to the largest JPEG, keeping its RAW setting, when it is opened.
- **C5** — Only one camera is active at a time. The user picks the camera from a list of detected cameras, and the program reconnects to the last used camera automatically when it is available.
- **C6** — Connecting and disconnecting a camera while the program is running is detected and shown in the status bar. A disconnect must not crash the program or affect frames already captured.
- **C7** — A failed capture shows an error and leaves the take unchanged. It never adds a blank or partial frame.
- **C8** — For webcams, auto exposure, auto white balance, and auto focus are turned off by default where the device allows it, to prevent flicker between frames.
- **C9** — A simulated camera is available in development builds so the program can be developed and tested without hardware. It offers every setting a Canon DSLR offers (CT1), with the values a Canon camera offers in thirds of a stop and named the same way: the JPEG sizes (C10), Bulb and shutter speeds from 30" to 1/8000, apertures from f/1.4 to f/22, and Auto and ISO 50 to 102400. The settings change its image the way they would on a camera, and Auto ISO keeps the exposure the same as far as ISO 100 to 25600 allows. It offers a few surrealist scenes to animate, each with something moving in it and listed as its own camera so the camera list switches between them: an art deco tabletop with stepped towers, a melting clock, and a focus target on an endless checkerboard, a rainy neon city at night under a huge moon with men in bowler hats hanging in the air, and an art deco moon base under the stars with a floating rock and a monorail running through it.
- **C10** — Cameras capture at their native (largest) resolution by default. The Cinematography tab offers a drop down of the lower resolutions the camera supports. For DSLRs the resolution is the size of the JPEG the camera saves (Large, Medium, Small, and so on). The resolution is saved per shot with the other camera settings (CT7).

## Direct Tab

- **DT1** — The direct tab supports adding scenes, shots, and takes.
- **DT2** — Scenes and shots can be renamed and reordered, and shots moved to another scene (DT9). Takes are numbered automatically within their shot.
- **DT3** — Scenes, shots, and takes each have an optional free text notes field.
- **DT4** — Selecting a take and making it active switches the Cinematography and Animation tabs to that take and scene.
- **DT5** — Each take shows its frame count, its duration at the project frame rate, and a thumbnail of its first frame.
- **DT6** — One take per shot can be marked as the chosen take. Export uses the chosen take by default (EX2).
- **DT7** — Removing a scene, shot, or take requires confirmation and follows P8.
- **DT8** — Hovering the pointer over a take plays a small preview of it in its thumbnail at the project frame rate, looping, using the low resolution previews (P14). The preview lasts at most 5 seconds; a longer take is sampled evenly across its length, so it plays faster than the take. All the preview's frames are decoded before it starts playing (AT6), with a progress bar shown on the thumbnail meanwhile, and they are freed when the pointer leaves the take.
- **DT9** — A shot can be moved to another scene, with its takes, test shots, notes, and camera settings, by dragging it in the scene list or picking the scene in its details. Dropped on a scene it goes to the end of that scene; dropped on a shot it goes before or after that shot, whichever half it is dropped on, which also reorders shots within a scene. The active take (W7) stays active and the chosen take (DT6) stays chosen. Its directory moves into the new scene's directory and is renamed for its new position (P13).
- **DT10** — A film script can be imported to build the scene list, with an Import Script action in the scene list. Fountain (`.fountain`, `.spmd`, and plain text `.txt`), Final Draft (`.fdx`), Fade In (`.fadein`) and Open Screenplay Format (`.osf`), Highland (`.highland`), Celtx (`.celtx`), PDF, Word (`.docx`), OpenDocument (`.odt`), RTF, and HTML scripts are read. Each scene heading (`INT.`, `EXT.`, and so on, or a heading the format marks as one) is a scene, named after its heading, shortened at a word to the longest name allowed. The scene number the script gives it is kept, and so is a scene's synopsis, for formats that have one, as a new scene's notes. The script is read in the background and the changes are listed for the user to confirm before anything is changed; a script that cannot be read, or has no scene headings, shows an error (U5). A copy of the script is kept in the project (DT12).
- **DT11** — Importing a script into a project that already has scenes updates the scene list instead of adding it again. A script scene is matched to a scene imported from an earlier draft by its heading and scene number together, then by its heading, then by its location (the heading without the time of day) and scene number, then by its location; a scene not imported from a script is matched when its name is the heading. A matched scene keeps its shots, takes, and notes, and takes its new heading as its name unless the user renamed it. Script scenes with no match are added. The scenes are put in the script's order; scenes that are not in the script are never removed (R3) and stay after the scene they followed. Importing a script that changes neither the scene list nor the copy of the script kept in the project (DT12) does nothing.
- **DT12** — Importing a script keeps a copy of the script file, unchanged and with its file name, in the project's `script/` folder. Importing a new draft replaces it, and the copy it replaces goes to the trash (P8). The copy is read in the background when the project is opened. Selecting a scene imported from the script shows its part of the script, from its scene heading to the next one, laid out like a screenplay page: action, character names, parentheticals, dialogue, and transitions at the indents of the standard screenplay format. A scene that is not in the script last imported, or whose script the project does not keep, says so instead.
- **DT13** — Each scene imported from the script has an estimated length, shown in its details and above its part of the script. The scene is laid out in the standard screenplay format and measured in eighths of a page, as script breakdowns count it: rounded up, and never less than an eighth. Its screen time follows the industry rule of thumb of a minute a page. The screen time of a page and the lines on a page can be changed in Settings (F23).
- **DT14** — A scene can be marked as done once it has shots and every one of them has a chosen take (DT6). Done scenes are marked in the scene list. A done scene's recorded length is the length of its shots' chosen takes at the project frame rate. A scene stops being done when one of its shots no longer has a chosen take, such as when a shot is added or a chosen take is cleared or removed.
- **DT15** — A bar across the top of the Direct tab shows the length of the film: the recorded length of done scenes (DT14) and the estimated length of the others (DT13). It has a part for each scene, in film order and as long as the scene runs, with done scenes filled in brick red, so it shows how much of the film is recorded. Beside it are the film's length, how much of it is recorded, and how many scenes are done, and how many scenes are left out because they are neither done nor in the script. Hovering a part shows the scene and its length, and clicking it selects the scene.

## Cinematography Tab

- **CT1** — DSLR control settings should be resolution (C10), shutter speed, aperture, and ISO. Webcam settings are resolution (C10), exposure time (shown as a shutter speed), gain, white balance, and focus, where the device supports them. Gain, white balance, and focus are sliders across the values the device offers; the setting changes when the slider is released. A webcam whose manual exposure only gives black frames keeps auto exposure and does not offer exposure time (C8).
- **CT2** — The tab shows a live view of the active camera, filling as much of the available area as possible while keeping the camera's aspect ratio. Live view always shows the newest frame from the camera; older frames are dropped so it never falls behind.
- **CT3** — Live view can be magnified to check focus.
- **CT4** — Optional overlays include a rule of thirds grid, a center mark, broadcast safe areas (action safe at 93% and title safe at 90% of the picture, EBU R 95), and an aspect ratio guide for 4:3, 16:9, 1.85:1, and 2.39:1 that shades the picture outside the ratio with bars. A slider sets how dark the bars are, from clear to opaque, and a double click on it returns it to its default. With opaque bars the picture is cropped to the ratio and drawn as large as the view allows, so the framed part fills it. The thirds, center mark, and safe areas describe the part of the picture the aspect ratio guide frames. The guides are shown with the same toggle and drop down menu as the Animation tab (AT20), in the toolbar above the viewer, with the menu opening below it. Opaque bars crop the picture only while the guides are shown. The guides, whether they are shown, and every setting in their menu are saved with the project (P12) and shared with the Animation tab, so changing them on either tab changes them for both and they are the same when the project is opened again.
- **CT5** — Test shots can be captured from this tab. They are stored in the active shot's `tests/` folder (P15) and are never part of the take's animation.
- **CT6** — Test shots can be viewed full size and compared side by side with live view.
- **CT7** — Camera settings are saved per shot. When a take is made active, the saved settings for its shot are applied to the camera, so every take of a shot uses the same exposure. Settings a shot has not saved yet are taken from the camera and saved when the shot is first used with a camera.
- **CT8** — Camera settings can only be changed on this tab. The Animation tab does not show them and cannot change them, so settings are never bumped by accident while animating.
- **CT9** — Shutter speed, aperture, and ISO are shown as rulers stacked on one scale of stops, sliding under a fixed center line that marks the current values. A third of a stop is the same width on every ruler, so their marks line up. Aperture gets brighter to the right and shutter speed and ISO to the left, so neighbouring rulers traded against each other slide the same way. The part of a ruler past the setting's last value is shaded. Dragging a ruler or clicking a value on it changes the setting. Above the rulers the current values are shown, each opening a list of every value and as wide as its widest value so the values stay in place as they change, beside the exposure in EV compared with the shot's exposure when it was first shown with the camera. Clicking the EV makes the current exposure 0 EV.
- **CT10** — One of the three settings can be locked. Nothing is locked by default. A locked setting cannot change, and moving either of the other two moves the other one the opposite way so the exposure stays the same. Values the other setting cannot make up for are skipped, and a drag stops as soon as either of the two runs out of values, even if the other could go further. With nothing locked, each setting changes the exposure on its own. Dragging the gap between two rulers trades those two the same way, whether or not a setting is locked, as long as neither of them is the locked one.
- **CT11** — Each test shot records the camera settings it was taken with (P15). The settings of the selected test shot are shown beside it, with the ones that differ from the shot's settings highlighted. A "Use these settings" action makes them the shot's settings (CT7) and sets the camera to them. Settings the test shot did not record are left as they are.
- **CT12** — A histogram above the camera settings shows how many pixels have each brightness, from black to white: brightness (Rec. 709 luma) filled, with the red, green, and blue channels as lines over it. It describes the test shot shown full size (CT6), and live view otherwise, and says which. Beneath it are the share of the picture with crushed shadows, every channel black, and with blown highlights, any channel at full brightness, highlighted with a mark at that end of the graph when they reach 0.1%. While opaque bars crop the picture (CT4) it counts only the framed part. It is counted in the background from an even sample of the picture, so live view never waits for it (CT2), and live view frames that arrive while it counts are skipped.

## Animation Tab

- **AT1** — Animation preview must always playback smoothly and match the set project frame rate. This is designed so the animator can preview the final animation and it being correct is critical.
- **AT2** — The enter key should capture a frame.
- **AT3** — The space key should playback the current animation at the set framerate.
- **AT4** — The default animation preview should playback the live preview as its last frame so it can be used to see what the current frame would look like in the animation without capturing it yet. The live view frame is the camera's newest frame each time it is shown, not one kept from when playback started, so a change made while playback loops shows the next time it comes round.
- **AT5** — A high resolution playback mode is selectable with a toggle which will playback the captured frames rather than the live view frames. It will not be a full resolution preview because playback must always match the projects fps.
- **AT6** — All frames needed for playback are decoded into memory before playback starts. Frame timing uses a monotonic clock, not the UI refresh rate.
- **AT7** — Playback can loop. Playback can be limited to the last N frames, with N set by the user, so the animator can review only the most recent motion. Its toggle reads "Last" and its tooltip gives N, and a drop down menu beside it, lined up with the toggle and its arrow as one button, sets N, so it takes no room in the transport bar (AT14). The menu also has a toggle, separate from the limit and whether or not it is on, that ends playback on a black frame instead of the live view frame (AT4), so each pass of a loop is easy to tell apart. The black frame needs no camera, so it plays in high resolution playback (AT5) too. When playback finishes on it, the viewer stays on the black frame until the user does something else, such as pressing Escape, stepping, capturing, or picking a frame. Changing N turns the limit on, and the menu stays open while N or the toggle is changed.
- **AT8** — Onion skinning overlays previous frames on the live view. The number of frames (0-5) and their opacity are adjustable. The opacity slider shows its whole range and fills up to its handle, and a double click on it returns it to its default, the middle of its range.
- **AT9** — A timeline shows thumbnails of every frame in the take. Clicking a frame shows it in the viewer. The viewer returns to live view when the user captures or presses Escape.
- **AT10** — Frames can be removed (P8), reordered, and held. A held frame repeats an existing image and does not copy the image file.
- **AT11** — Frame edits (remove, reorder, hold) and captures can be undone and redone. Undoing a capture moves its frame to the trash (P8), and redoing it brings the frame back.
- **AT12** — Capturing never blocks the UI. Live view keeps running and the new frame appears in the timeline as soon as P7 is satisfied.
- **AT13** — New frames are inserted where the capture frame is in the timeline. By default this is the end of the timeline unless the capture point is moved.
- **AT14** — A transport bar sits between the viewer and the timeline. From left to right it holds the position readout (AT15), followed by loop, playing only the last N frames (AT7), and high resolution playback (AT5); the transport controls: first frame, previous frame, play/stop, next frame, last frame, and live view, placed so the play button is in the centre of the window; and at the right, the guides (AT20), the live view overlay (AT18), the capture button (AT2), and the button that collapses the timeline (AT17). Each control does the same as its shortcut (K2), and its tooltip names the shortcut. Toggles show whether they are on.
- **AT15** — The position readout shows the timecode of the frame in the viewer as hours, minutes, seconds, and frames at the project frame rate, starting from `00:00:00:00` at the first frame. In live view it shows the position the next capture takes (AT13), and during playback the frame playing.
- **AT16** — A ruler runs above the timeline's thumbnails. It numbers every frame, marks where each second starts at the project frame rate, labels the live view card, and highlights the card shown in the viewer. When a take is made active, the timeline scrolls to the capture point.
- **AT17** — The timeline can be collapsed, its row of frame edit controls with it, so the viewer takes the room the timeline used, and expanded again, with a button to the right of the capture button in the transport bar (AT14) or the <kbd>T</kbd> key (K2). It slides between the two. Expanding it scrolls to the frame in the viewer. Whether it is collapsed is saved with the application settings (P11), not the project.
- **AT18** — A difference view shows live view with the frame before the capture point (AT13) subtracted from it, channel by channel, using that frame's live view image (P14). What has not changed is black and what has changed shows by how much, so the animator sees only what moved since the last frame. It is an alternative to onion skinning (AT8): one toggle, with the <kbd>O</kbd> key (K2), turns the live view overlay on and off, and a drop down menu beside it, lined up with the toggle and its arrow as one button, picks whether the overlay is onion skinning or the difference view and holds onion skinning's opacity and frame count, so they take no room in the transport bar (AT14). Picking an overlay turns it on, and the menu stays open while its settings are changed. The overlay last picked is the one the toggle shows from then on, and it is saved with the application settings (P11), not the project. With no frame before the capture point, live view is shown as it is. Live view keeps its border (U6), and the difference never falls behind the camera (CT2) or blocks the UI (AT12).
- **AT19** — When a frame is selected in the timeline (AT9), playback starts from it instead of the start of the take or of the last N frames (AT7). It plays up to the capture point (AT13) and then the live view frame (AT4), or, when the selected frame is past the capture point, to the end of the take. When playback is stopped, or finishes without ending on black (AT7), the viewer returns to the selected frame.
- **AT20** — The viewer can show the composition guides of the Cinematography tab (CT4) over live view, captured frames, and playback: the aspect ratio guide, the rule of thirds, the center mark, and the broadcast safe areas. One toggle, with the <kbd>G</kbd> key (K2), shows and hides them, and a drop down menu beside it, lined up with the toggle and its arrow as one button, picks the aspect ratio from a drop down list, sets how dark its bars are with a slider as wide as the menu, and picks which of the other guides show, so they take no room in the transport bar (AT14). Picking an aspect ratio, setting its bars, or turning a guide on shows the guides, and the menu stays open while they are changed. The guides, whether they are shown, and every setting in the menu are the project's (CT4), so changing them here, including with the <kbd>G</kbd> key, changes them for the Cinematography tab too. Opaque bars crop live view, the onion skins and difference view over it, captured frames, and playback alike, and only while the guides are shown. The rule of thirds is picked in a new project until the user changes it.
- **AT21** — A slider at the right of the timeline's row of frame edit controls sets how wide the timeline's frames are, from the default, its widest, down to a third of that, so more frames fit in view. The frames keep their height, and each image keeps the size it has at the widest, so a narrower frame crops the image's sides and shows its middle. A double click on the slider returns it to the widest. While it is dragged the frame in the viewer stays in sight. On a frame too narrow for both, the ruler's second label (AT16) is shown instead of the frame's number, unless the frame is in the viewer. The width is saved with the application settings (P11), not the project, when the slider is let go.
- **AT22** — A frame and its holds (AT10) are linked. In the timeline only the frame shows its image; its holds are one block outlined with it, with an arrow running to where they end and a label giving how many frames the frame is held for. Dragging or moving the frame or any of its holds moves them all, landing before or after another frame's holds and never between them. The capture point (AT13) splits them, so live view is never inside them. The right quarter of the last of them is a handle: dragging it right adds holds and dragging it left removes them, one for each frame's width it is dragged, counting from half way across, down to the frame itself. While it is dragged the timeline shows the holds reaching to where they will end and how many frames the frame is held for, and letting go changes them as one edit to undo (AT11).

## Export

- **EX1** — Export writes a numbered image sequence (for example `frame_00001.jpg`) to a directory chosen by the user outside the project.
- **EX2** — Export can be run for a single take, a shot, a scene, or the whole film. For shots, scenes, and the film, the chosen take of each shot is used (DT6).
- **EX3** — Held frames are written as separate files so the sequence plays correctly at the project frame rate in other software.
- **EX4** — The output format is either the original captured files unchanged or JPEG/PNG at a user selected resolution.
- **EX5** — Export never changes anything in the project.
- **EX6** — Export writes a small text file with the sequence describing the project frame rate and frame count.
- **EX7** — The Export tab lists the whole film, its scenes, its shots, and their takes. Selecting one chooses what is exported (EX2). The tab shows how many frames will be written and their duration at the project frame rate, and names the shots left out because they have no chosen take.
- **EX8** — The destination must be outside the project directory and must be empty (hidden files aside) or not exist yet, so an export never mixes with an earlier one or overwrites other files.
- **EX9** — Exporting runs in the background with a progress bar and can be cancelled. A cancelled or failed export removes the files it wrote, leaving the destination as it was.
- **EX10** — When the original files are exported (EX4), their RAW files (C4) can be included, named like their JPEG (`frame_00001.cr3`). Frames written as JPEG or PNG are turned upright according to the camera's orientation tag and scaled down to the chosen height keeping their aspect ratio. They are never scaled up.

## Keyboard

- **K1** — Keyboard shortcuts work on the Animation tab without needing to focus a specific control. Shortcuts are disabled while a text field has focus.
- **K2** — Default shortcuts on the Animation tab:
  - <kbd>Enter</kbd>: capture frame (AT2)
  - <kbd>Space</kbd>: play/stop (AT3)
  - <kbd>Left</kbd>/<kbd>Right</kbd>: step to the previous/next frame
  - <kbd>Home</kbd>/<kbd>End</kbd>: go to the first/last frame
  - <kbd>Escape</kbd>: return to live view
  - <kbd>Delete</kbd>: remove the selected frame (P8)
  - <kbd>O</kbd>: toggle the live view overlay, onion skinning or the difference view (AT18)
  - <kbd>G</kbd>: toggle the composition guides (AT20)
  - <kbd>L</kbd>: toggle loop
  - <kbd>H</kbd>: toggle high resolution playback (AT5)
  - <kbd>T</kbd>: collapse or expand the timeline (AT17)
  - <kbd>Ctrl</kbd>+<kbd>Z</kbd> / <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Z</kbd>: undo / redo (Cmd on macOS)

## UI

- **U1** — The UI design must be that of a professional piece of software. The interface design is flat.
- **U2** — The default theme is black. Color accents in every theme (U8) are the color of a brick, dark red.
- **U3** — The main window has the File, View, Window, and Help menus (F1, U9, F17, F11) and tab bar at the top and a status bar at the bottom. The status bar shows the active camera and its connection state, the active scene/shot/take, the project frame rate, and the frame count.
- **U4** — The minimum supported window size is 1280x720. Layouts must scale correctly on high DPI displays.
- **U5** — Errors are shown inside the program window and never only in a log.
- **U6** — Live view is framed by a brick red border (U2) wherever it is shown, so it is never mistaken for a captured frame or test shot.
- **U7** — The program's icon is a brick red (U2) brick wall on a black rounded square. The program sets it as its window icon, so the taskbar or dock shows it, and the installers use the same icon (B6, B7).
- **U8** — The built-in themes are Black (U2), Dark Grey, Light, High Contrast, and Match System, which uses Black or Light following the operating system's dark mode setting and switches when it changes. Every theme is flat (U1) with brick red accents, and text stays readable on every background and accent of every theme. Live view keeps its brick red border (U6), and labels drawn over camera images look the same in every theme.
- **U9** — The main window has a View menu between the File and Window menus (F17), placed the same way as the File menu (F1). It is available on every tab and when no project is open. Its Theme submenu lists the themes (U8) with the current one checked, and its UI Scale submenu sets the size of the interface (U10). Picking a theme applies it at once, even while a project is being copied or exported, and it is saved with the application settings (P11), not the project.
- **U10** — The View menu (U9) has a UI Scale submenu listing 80%, 90%, 100%, 110%, 125%, 150%, 175%, and 200%, with the current one checked. The default is 100%. The scale sizes the whole interface on top of the operating system's display scaling (U4). Picking a scale applies it at once, even while a project is being copied or exported, and it is saved with the application settings (P11), not the project. There are no keyboard shortcuts for it. The minimum window size (U4) grows with scales above 100% so layouts keep the same space, as far as the screen allows.

## Languages

- **L1** — Every piece of text the program shows, including menus, buttons, labels, tooltips, dialogs, the status bar, and error messages (U5), is looked up by key from a translation file. No user visible text is written in the code.
- **L2** — Translation files use Project Fluent (`.ftl`), one per language, in `crates/brick/locales/` named by the language tag (for example `en-US.ftl`). They are built into the program, so it needs no files beside it.
- **L3** — English (`en-US`) is the only translation for now and is the reference: it has every key. Adding a language takes only a new translation file and one line listing it in the program. Tests check that every key the program uses is in the English file and that every translation file is valid.
- **L4** — The program uses the operating system's language when there is a translation for it, matching the language alone when there is none for the region (for example `en-GB` uses `en-US`), and English otherwise. Text a translation is missing is shown in English.
- **L5** — Plurals, and where values such as names and numbers go in a sentence, are written in the translation file, not the code, so each language follows its own grammar.
- **L6** — Log messages (B4), config files, and file and folder names (P4, P13) are not translated, so logs can be read in bug reports and a project is the same in every language. The program's name, Brick, camera names, and camera setting values as the camera names them (such as `Large` or `Bulb`, which are saved in `shot.conf`) are not translated.

## Build and Release

- **B1** — Development tasks run through `cargo xtask`, including the licence check (R6), packaging, and EDSDK setup.
- **B2** — Documentation in `docs/edsdk.md` explains how to download the EDSDK from Canon and where to place it so the build finds it (R10). The EDSDK location is ignored by git.
- **B3** — Continuous integration builds and tests on Linux, Windows, and macOS, with and without EDSDK support where the SDK is available.
- **B4** — Logs are written to the operating system's standard log directory to help with bug reports.
- **B5** — `cargo xtask package` builds the installer for the platform it runs on into `dist/` (R1). On macOS it is a DMG holding `Brick.app` beside a link to Applications. When Brick is built with the EDSDK, the app bundles `EDSDK.framework` and finds it there rather than where it was installed (B2), and About Brick acknowledges the Independent JPEG Group as Canon requires. The app is signed with the identity in `BRICK_CODESIGN_IDENTITY` under the hardened runtime, or ad hoc without it.
- **B6** — On Linux, `cargo xtask package` builds a deb, an rpm, and an AppImage (R1), or only the formats named on the command line. Each installs the program, a desktop entry, and an icon, and declares the libraries the program loads while it runs. When Brick is built with the EDSDK, `libEDSDK.so` is installed in `/usr/lib/brick/` (inside the AppImage, its `usr/lib/brick/`) and the program finds it there through a relative library path rather than where it was installed (B2). The packages are built on the oldest supported distribution so they run on as many as possible.
- **B7** — On Windows, `cargo xtask package` builds an MSI installer (R1) with the WiX Toolset. It installs Brick for all users in `Program Files\Brick` with a Start menu shortcut, lets the user choose another folder, and replaces an earlier installed version. Uninstalling removes only the files it installed, never projects (R3). The program links the C runtime statically and release builds open no console window. When Brick is built with the EDSDK, the EDSDK DLLs are installed beside the program, where Windows finds them (B2).
- **B8** — Versions are date based: `YEAR.MONTH.RELEASE`, where `YEAR` and `MONTH` are when the version is released, without leading zeros, and `RELEASE` counts the releases within that month from `0` (for example `2026.11.0`, then `2026.11.1`). Every crate in the workspace shares the one version. The MSI installer (B7), whose versions only allow up to 255 in the first field, counts the year from 2000 (`26.11.0`).
- **B9** — Pushing a tag named `v` and the version (B8), for example `v2026.11.0`, publishes a release on GitHub. The tag must match the workspace version, every CI check (B3) must pass, and the release holds the installers for every platform (B5, B6, B7) and a `SHA256SUMS` file of their checksums. Release builds are made without the EDSDK, because it cannot be distributed (R10, R11).
- **B10** — The release notes (B9) are written by `cargo xtask changelog` from the commit messages (`docs/commits.md`) since the previous version tag. Features, fixes, and performance changes are listed under their own headings, with changes to the build, CI, and packaging apart from the program's, and breaking changes first. Other commits, such as documentation and refactors, are left out.
- **B11** — A `commit-msg` git hook in `.githooks/` rejects a commit whose message does not follow `docs/commits.md`: a lower case `type(scope): description` subject with a known type and at most 120 characters, a blank line before any body, and no credit to an AI assistant as a co-author. `cargo xtask hooks` turns it on for a clone, and `cargo xtask commit-msg` runs the same check. Merge commits and the `fixup!` and `squash!` commits git writes are allowed.
