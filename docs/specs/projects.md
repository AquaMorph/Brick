# Projects

- **P1** — A project is organized as Project > Scene > Shot > Take > Frames.

- **P2** — The project picker lists recent projects and has actions to create a new project and open an existing one. It is shown on first launch, when R9 cannot open the last project, the last project was closed, or Settings says not to reopen it (F33), and after Close Project (F8). It opens on the title card of About Brick (F16), where Buddy hops each time the picker is shown and whenever it is clicked. Each action shows its command's first shortcut (K5). The picker grows wider with the window, up to a limit, so a large window is not left mostly empty. The recent projects are listed most recent first, and clicking one opens it. Each shows its cover beside its name, what it holds, and its folder, with when it was last opened or closed at the right: how long ago for the last month, and its date before that. What a project holds is remembered as it is closed, or as the program quits with it open, so it is shown without opening the project, which may be open in another instance (P10): its cover, the low resolution preview of the last frame of the take last worked on, or else of the last take with frames (P14); how many frames its takes hold, or that it has none yet; and, once the film has a length, how much of it is recorded of about how long it is (DT15). A project closed before this was remembered shows a film strip in place of its cover and only its name and folder. A project no longer on disk is marked missing and cannot be opened. The list scrolls when there are more than fit. When there are none, it says so, and that the projects created or opened are listed there.

- **P3** — Creating a project asks for a name, a save location, and a frame rate (W1). The save location starts at the folder picked in Settings (F22), or by default the operating system's folder for videos: Movies on macOS, Videos on Windows, and the XDG videos folder on Linux, or the home folder where there is none. The frame rate starts at the one picked in Settings (F24), 24 fps by default. The frame rate can be changed later in project settings (F20). The dialog opens on a brick red card, as the project picker does (P2), with the name typed on it beside Buddy. Buddy hops at the frame rate picked, so each rate shows how smoothly the film will move: when the dialog opens, whenever Buddy is clicked, and at once when a frame rate is picked. Its surprises (F16) are drawn at the frame rate too. The folder the project will be written to is shown as the name and location are typed, or why it cannot be, such as when that folder already exists (F7), and Create is offered once it can be.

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
          ├── drawings.conf
          ├── lighting.conf
          ├── audio/
          │   ├── line.wav
          │   └── music.mp3
          ├── reference/
          │   └── walk.mp4
          ├── tests/
          │   ├── 000001.jpg
          │   ├── 000001.conf
          │   ├── full_res/
          │   │   ├── 000001.cr3
          │   │   └── ...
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
                  └── full_res/
                      ├── 000001.cr3
                      └── ...
  ```

- **P5** — Captured images are named with a six digit number (`000001`, `000002`, ...) assigned in capture order within their folder. A number is never reused, even after the image is moved to the trash (P8). Image files are never renamed or modified after capture. All files from one capture share the same number across `full_res/`, `high_res/`, and `low_res/`. Frame order and holds are defined only by `take.conf`, not by file numbers.

- **P6** — Every change is saved automatically. There is no save button. Config files are written atomically (write to a temporary file, then rename) so a crash can never leave a partially written config file.

- **P7** — A captured image is written and flushed to disk before it appears in the timeline.

- **P8** — Removing a frame, take, shot, or scene moves its images to a `.trash/` folder at the root of the project. Images are only permanently deleted when the user empties the project trash and confirms (R3, F20).

- **P9** — Generated data such as thumbnails and playback proxies, and copies of audio files and videos while they are added (AU2, AU4), is stored in `.cache/` at the root of the project. It can be deleted at any time and is rebuilt on demand.

- **P10** — Only one instance of the program may have a project open at a time. Opening a project that is already open shows an error instead of opening it twice.

- **P11** — Application settings that are not project data (recent projects, when each was last opened and what it held when last closed (P2), window layout, last used camera, theme, the folder for new projects (F22) and their frame rate (F24), whether the last project is reopened at launch (F33), whether the window opens where it was last closed (F34), whether the computer is kept awake (F25), whether frames are heard while scrubbing audio (F30), how loud the project's audio plays (F36), the playback resolution (F38), the capture delay (F26), whether live view is black while capturing (F37), the frames a webcam averages by default (F27), whether a DSLR's screen shows live view (F28), whether a DSLR's lens stabilizer is turned off and a picture taken with it on is warned about (F32), the assumptions behind script length estimates (F23), the Animation tab's live view overlay, timeline frame width, whether its X-sheet is shown and its width (AT26), the default X-sheet column titles (F29), whether the Animation tab's audio is muted (AU8), whether its waveform is shown and its height (AU9), whether and where its reference video is shown (AU10, AU11), whether its drawing panel is shown (AT28), the width of the Lighting tab's details, the height of its lanes, and whether the lights follow its playhead (LT8), the width of the MOCO tab's details (MC3), the Home Assistant server and its access token and the DMX output (F31), the sound effects and their sounds (F35), the Cinematography tab's Monitor settings (CT18), its scope (CT13), whether its scopes are collapsed (CT16) and their height (CT21), the width of its camera controls (CT14), and the keyboard shortcuts (K3)) are stored in the operating system's standard config directory.

- **P12** — Config files are TOML. `project.conf` holds project settings such as the frame rate (P3), the file name of the imported film script (DT12), and, in a `[guides]` table, the composition guides: whether they are shown, the aspect ratio guide and how dark its bars are, and which of the other guides are picked (CT4); and the lights on the set, each in a `[[lights]]` table with its id, its name, how it looks without keys, and in a `dmx` table its universe, start address, channels, and color temperature range, or in a `home_assistant` table its entity ID and what it can show, with the id the next light gets so ids are never reused (LT2-LT4); and the axes of the MOCO rig, each in an `[[axes]]` table with its id, its name, its kind, and its settle time, with the id the next axis gets (MC2, MC5). `scene.conf` holds the scene name and notes, whether it is done (DT14), and, for a scene imported from a film script, in a `[script]` table, its scene heading and scene number in the script (DT10). `shot.conf` holds the shot name, notes, camera settings (CT7), how the camera is mounted (C19), chosen take (DT6), the next take and test shot numbers so numbers are never reused (P5, DT2), the X-sheet in an `[xsheet]` table: its planned length, the titles the shot gives its columns (AT27), the built-in columns it removed, the columns of its own, each with an id and its title, and in a `widths` table the widths its columns were given (AT42), and the rows written in, each by its frame number with its tag (AT43) and, in a `lasts` table, how many rows after it each cell's duration line runs (AT41) (AT23); and the shot's audio in an `[audio]` table: its reference video and its audio files, each by its file name with the frame it starts on and its volume, and for the reference video whether its audio is heard (AU3-AU6). `drawings.conf`, beside `shot.conf`, holds the shot's reference drawings (AT29): whether they are all hidden, and for each drawing its kind, color, line width, points on the picture from 0 to 1, whether it is hidden, its ticks, whether they are reversed, the velocity curve they are spaced by, and their style, size, and color (AT32-AT34, AT37), and the point it follows in each take, by take and image number, with the frames it was placed on by hand, each by image number (AT35, AT38); it is left out while the shot has none. `lighting.conf`, beside `shot.conf`, holds how the project's lights look on the shot's frames (LT6): for each light keyed, by its id, its keys, each with its frame, its intensity, its color or color temperature, and how it fades to the next; it is left out while the shot has no keys. `moco.conf`, beside `shot.conf`, holds how the rig's axes are keyed on the shot's frames (MC1): for each axis keyed, by its id, its keys, each with its frame, its position, and how it goes to the next (MC4); it is left out while the shot has no keys. `take.conf` holds the frame order, holds (AT10), notes, the next frame number so numbers are never reused (P5), and the images whose previews were turned upside down or mirrored (C19). Each test shot has a config file holding the camera settings it was taken with (P15, CT11).

- **P13** — Scene and shot directories are named `NNNN_NAME`, where `NNNN` is the four digit position starting at `0001` and `NAME` is the user given name in upper case with spaces and characters that are not letters or digits replaced by underscores. Renaming or reordering a scene or shot renames its directory. Take directories are named `NNNN_TAKE`, where `NNNN` is the take number (DT2).

- **P14** — `full_res/` holds the final image of each capture, at the resolution the shot captures at (C10), exactly as the camera made it and with the camera's extension: a RAW file (`.cr3`) or a JPEG (`.jpg`). `preview/high_res/` holds a JPEG of about 2K, 2048 pixels on its long edge, used for high resolution playback (AT5) and for viewing captured frames while it is on (AT9). It is not a setting. It is the JPEG the camera saves beside a RAW final image (C4), and otherwise, or when the camera's JPEG is much larger, the final image scaled down to 2048 pixels by the program; a JPEG no more than 2560 pixels on its long edge is kept as the camera made it, unless the shot's orientation turns it (C19). `preview/low_res/` holds the live view frame shown at the moment of capture, used by the default animation preview (AT4). It is always the live view frame, for webcams and DSLRs alike, and never made from the captured image, so the preview matches what the animator was looking at.

- **P15** — Test shots (CT5) are stored in the shot's `tests/` folder, numbered the same way as frames (P5). Each test shot's JPEG is its high resolution preview (P14), and its final image is in `tests/full_res/` with the same number. Beside each test shot's JPEG is a TOML config file with the same number (`000001.conf`) recording every camera setting the camera reported when the test shot was taken. It is written before the JPEG. A test shot whose config file is missing, or cannot be read, still shows, with no settings recorded, so it never keeps the project from opening.

- **P16** — A shot's audio files are kept in its `audio/` folder (AU2) and its reference video in its `reference/` folder (AU4), each under the name of the file it was copied from.

- **P17** — A project's folder has Brick's icon in the file manager: the operating system's own folder in brick red (U2), keeping the system's shading, with Buddy in light gray on its front as on the app icon (U7), so a project stands out among other folders and keeps the shape of the system's own. It is set when a project is created or opened, in the background, so a project made before it gets the icon too. A folder that already has an icon of its own, from Brick or the user, keeps it. The icon is only decoration: when it cannot be set, the reason is logged and nothing is shown. On macOS it is drawn on Finder's folder art at every size Finder shows, built from the parts Finder draws its folders from (back flap, paper, and front flap) where macOS has them, and kept in the folder's hidden `Icon\r` file. The folder is marked with an extended attribute holding the version of the drawing and of macOS, so Brick's icon is drawn again after either changes, as when macOS draws its folders anew; an icon without the mark is the user's and is kept. On Windows it is drawn on Explorer's folder art into a hidden `.brick-folder.ico`, which a hidden `desktop.ini` names by a relative path, and the folder is marked read only so Explorer reads it, as Windows does for customized folders. On Linux, whose file managers draw folders from the icon theme, it is drawn on a flat folder in the style of Adwaita and Breeze into a hidden `.brick-folder.png`, which the folder's `.directory` names for Dolphin and its `metadata::custom-icon` names for Nautilus, set with `gio` where it is installed. Both name it by its full path, so they are pointed at it again when the project is opened after it moved, and a `.directory` file's other settings are kept. Save Project As (F6) leaves these files out, since they work only beside the system's marks on the folder itself, and the copy gets its own icon when it opens. Otherwise they travel with the project, so on another system a project shows the files the first system made, such as `Icon\r` or `desktop.ini`.
