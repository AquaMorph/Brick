---
title: Projects
description: Create a project, find its files, and recover deleted work.
weight: 2
---

## The project picker

Choose **New Project…**, **Open Project…**, or a recent project. The newest appears first. Brick flags missing folders. Right-click an entry to open its folder or choose **Remove from Recent Projects**. The **×** also clears the entry and leaves the files intact.

{{< screenshot name="project-picker" alt="The project picker: Brick's title card above New Project and Open Project, and the recent projects" >}}

The picker appears on first launch, after **File → Close Project**, or when automatic reopening is off. If Brick can’t reopen a project, the picker explains why.

## New projects

Choose **File → New Project** ({{< kbd "Ctrl+N" >}}). Enter a name, parent folder, and frame rate. Brick shows the resulting path and flags conflicts such as an existing folder. New projects default to your videos folder and 24 fps. Change both defaults in [Settings](../settings/#general).

Choose 8, 12, 15, 24, or 30 frames per second. Changing the rate later in **File → Project Settings** changes playback speed while preserving the images and their order.

## Scenes, shots, takes, and frames

Each project contains scenes, shots, takes, and frames.

- A **scene** is a part of the film's story, such as one scene of the script.
- A **shot** is one camera setup within a scene. Its camera settings, audio, lights, X-sheet, and drawings belong to the shot, so every take of it shares them.
- A **take** is one attempt at animating the shot. Takes are numbered as they're made.
- **Frames** are the pictures captured in a take, in order.

## What's in the folder

Each folder has a readable configuration file. Here’s a project with one scene, one shot, and one take.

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
        ├── moco.conf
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

Brick numbers scene and shot folders in film order and updates their names when you rename or reorder them. Each capture has three files with the same six-digit number.

| Folder | What it holds |
|---|---|
| `full_res/` | The final image exactly as the camera made it: a RAW file such as `000001.cr3`, or a JPEG. |
| `preview/high_res/` | A JPEG about 2048 pixels wide, used by high resolution playback. |
| `preview/low_res/` | The live view picture at the moment of capture, exactly what you were looking at, used by normal playback. |

Image files are never renamed or changed after they're captured. Their order, and how long each one is held, is written in `take.conf`.

## Saving, the trash, and the cache

Brick saves automatically. It writes each file to a temporary location before moving it into place. Captures appear on the timeline only after they reach disk.

Each configuration file has a recovery copy, such as `take.conf.bak`. If Brick detects damage on opening, it restores the copy when possible, reports the recovery, and keeps the damaged file with a `.damaged` suffix.

If the project uses a newer file format, update Brick before opening it.

### Restore a scene, shot, or take

1. Open **File → Project Settings → Removed**. Check the frame count and hover over the last frame to enlarge it.
2. Choose **Restore**. Restore the parent first if needed, starting with the scene, then the shot, then the take.

For a single frame you just removed, use [Undo in Animation](../animation-tab/#the-timeline).

**Emptying the trash permanently deletes removed files.** Brick asks for confirmation before clearing `.trash/`. You can clear `.cache/` at any time. Brick rebuilds thumbnails and other cached data as needed.

{{< note >}}
Close the project in one copy of Brick before opening it in another.
{{< /note >}}

## Backups

Choose a **Backup folder** in [Settings](../settings/#general), preferably on another drive. Brick copies each new frame as you capture it and updates other files within a minute. If the drive disconnects, Brick alerts you and catches up when it reconnects.

To recover a project, copy the backup to a working drive and open that copy. The backup keeps removed files in its own `.trash/` until you clear it manually.

## The File menu

| Command | Shortcut | What it does |
|---|---|---|
| New Project | {{< kbd "Ctrl+N" >}} | Makes a new project and opens it. |
| Open Project | {{< kbd "Ctrl+O" >}} | Opens a folder containing `project.conf`. |
| Open Recent | | Lists recent projects. Clearing the list leaves files intact. |
| Save Project As | {{< kbd "Ctrl+Shift+S" >}} | Copies the project, including its trash, and opens the copy. |
| Project Settings | | Edit the name or frame rate, manage disk space, and restore scenes, shots, or takes. |
| Settings | {{< kbd "Ctrl+," >}} | Brick's own [settings](../settings/). On macOS, they're in the Brick menu. |
| Close Project | {{< kbd "Ctrl+W" >}} | Closes the project and shows the project picker. |
| Quit | {{< kbd "Ctrl+Q" >}} | Quits Brick. |

On macOS, use {{< kbd "Cmd" >}} in place of {{< kbd "Ctrl" >}}. Menus appear at the top of the screen on macOS and at the top of the window on Linux and Windows.

**Save Project As** copies the project to a temporary folder and renames it when complete. Renaming a project in **Project Settings** changes its display name only.
