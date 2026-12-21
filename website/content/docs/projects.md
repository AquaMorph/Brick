---
title: Projects
description: The project picker, how a project is organized on disk, and how Brick keeps it safe.
weight: 2
---

## The project picker

The project picker opens on Brick's title card, with actions to make a **New Project…** and to **Open Project…**, and a list of your recent projects, most recent first. Click one to open it. A project that's no longer on disk is marked missing. To take a project off the list, point at it and click the **×** at its right, or right-click it and choose **Remove from recent projects**. The project itself isn't touched. The right-click menu can also open the project's folder in your file manager.

{{< screenshot name="project-picker" alt="The project picker: Brick's title card above New Project and Open Project, and the recent projects" >}}

The picker shows on first launch, after **File → Close Project**, when the last project can't be opened (with a message saying why), and whenever Settings says not to reopen the last project.

## New projects

**File → New Project** ({{< kbd "Ctrl+N" >}}) asks for a name, a folder to save the project in, and a frame rate. The folder starts at your system's videos folder, or the one picked in [Settings](../settings/), and the frame rate starts at 24 fps unless Settings says otherwise. As you type, the dialog shows the folder the project will be written to, or why it can't be, such as a folder of that name already being there.

Brick supports 8, 12, 15, 24, and 30 frames a second. You can change the rate later in **File → Project Settings**, which never changes your captured images or their order, only how fast they play.

## Scenes, shots, takes, and frames

A project is organized as **Project → Scene → Shot → Take → Frames**:

- A **scene** is a part of the film's story, such as one scene of the script.
- A **shot** is one camera setup within a scene. Its camera settings, audio, lights, X-sheet, and drawings belong to the shot, so every take of it shares them.
- A **take** is one attempt at animating the shot. Takes are numbered as they're made.
- **Frames** are the pictures captured in a take, in order.

## What's in the folder

Every level of the project is a folder with a readable text file describing it:

```text
The Clockwork Moon/
├── project.conf
├── script/
│   └── The Clockwork Moon.fountain
└── 0001_EXT__CHECKERBOARD_PLAIN___SUNSET/
    ├── scene.conf
    └── 0001_BALL_ROLLS_IN/
        ├── shot.conf
        ├── drawings.conf
        ├── lighting.conf
        ├── audio/
        ├── reference/
        ├── tests/
        └── 0001_TAKE/
            ├── take.conf
            └── frames/
                ├── full_res/
                └── preview/
                    ├── high_res/
                    └── low_res/
```

Scene and shot folders are numbered in film order and named after the scene or shot, and Brick renames them when you rename or reorder. Each capture is saved three ways, all with the same six digit number:

| Folder | What it holds |
|---|---|
| `full_res/` | The final image exactly as the camera made it: a RAW file such as `000001.cr3`, or a JPEG. |
| `preview/high_res/` | A JPEG about 2048 pixels wide, used by high resolution playback. |
| `preview/low_res/` | The live view picture at the moment of capture, exactly what you were looking at, used by normal playback. |

Image files are never renamed or changed after they're captured. Their order, and how long each one is held, is written in `take.conf`.

## Saving, the trash, and the cache

Brick saves every change as you make it. Its files are written to a temporary file first and then put in place, so a crash can never leave a half-written file, and a frame is written to disk before it appears in the timeline. A frame you've seen captured is never lost.

Beside each of its text files Brick keeps a copy as it last saved it, such as `take.conf.bak`. If a file is damaged later, by a failing disk or a sync service, Brick puts the copy back when you open the project, tells you, and keeps the damaged file with `.damaged` after its name.

A project saved by a newer version of Brick doesn't open in an older one, which would lose what it doesn't know about. Update Brick to open it.

Removing a frame, take, shot, or scene moves its images to the project's `.trash/` folder. Nothing is deleted for good until you empty the trash in **File → Project Settings** and confirm. Until then, a removed scene, shot, or take is listed there under **Removed**, with its last frame and how many frames it holds, so you can see what you are getting back. Hover over the picture to see it larger, and **Restore** puts it back where it was. A shot or take can only go back while its scene or shot is still there, so put a removed scene back before its shots. Brick also keeps thumbnails and other things it can make again in `.cache/`, which you can empty at any time.

{{< note >}}
Only one copy of Brick can have a project open at a time. Opening a project that's already open shows an error rather than opening it twice.
{{< /note >}}

## Backups

Pick a **Backup folder** in **File → Settings** and Brick keeps a second copy of the open project there, on another drive if you can. Each frame is copied as it's captured, and everything else within a minute. The copy is a whole project, so if the drive you work on fails, copy it to a new drive and open it.

Nothing in a backup is ever deleted. When you remove a frame, or something happens to the project, the backup's copy moves to a `.trash/` folder inside the backup, which you can empty yourself if you need the room. If the backup drive isn't plugged in, Brick tells you and catches up once it is.

## The File menu

| Command | Shortcut | What it does |
|---|---|---|
| New Project | {{< kbd "Ctrl+N" >}} | Makes a new project and opens it. |
| Open Project | {{< kbd "Ctrl+O" >}} | Opens a project folder, one with a `project.conf` in it. |
| Open Recent | | Lists your recent projects. The list can be cleared, which never touches the projects. |
| Save Project As | {{< kbd "Ctrl+Shift+S" >}} | Copies the whole project, trash included, to a new folder and opens the copy. The original is left as it was. |
| Project Settings | | The project's name and frame rate, the space its trash and cache take, and the scenes, shots, and takes that can be put back. |
| Settings | {{< kbd "Ctrl+," >}} | Brick's own [settings](../settings/). On macOS, they're in the Brick menu. |
| Close Project | {{< kbd "Ctrl+W" >}} | Closes the project and shows the project picker. |
| Quit | {{< kbd "Ctrl+Q" >}} | Quits Brick. |

On macOS, use {{< kbd "Cmd" >}} in place of {{< kbd "Ctrl" >}}. On macOS the menus are in the menu bar at the top of the screen; on Linux and Windows they're at the top of the window.

**Save Project As** copies into a temporary folder and only renames it into place once the copy is complete, so an interrupted copy never leaves half a project behind. Renaming a project in Project Settings changes only the name Brick shows, not its folder.
