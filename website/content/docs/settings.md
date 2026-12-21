---
title: Settings
description: Brick's own settings, the View menu's themes and sizes, and Project Settings.
weight: 12
---

**Settings** ({{< kbd "Ctrl+," >}}, or {{< kbd "Cmd+," >}} in the Brick menu on macOS) holds the settings that belong to Brick rather than to a project. They're saved when you choose **Save**.

{{< screenshot name="settings" alt="The Settings dialog on its General page" >}}

## General

| Setting | What it does |
|---|---|
| Folder for new projects | Where New Project saves, starting at your videos folder. |
| Backup folder | A second copy of the open project is kept here, updated as you capture. Off until you pick a folder, ideally on another drive. See [Backups](../projects/#backups). |
| Frame rate for new projects | 24 fps unless changed. Never changes an existing project. |
| Reopen the last project | On by default. Off, Brick always starts at the project picker. |
| Remember the window | On by default, so the window opens where and how big it was. |
| Keep the computer awake | On by default, so the screen never goes dark and the camera never disconnects between frames. |
| Script estimates | How long a page of script runs, 60 seconds by default, and the lines on a page, 55 by default. |
| X-sheet column titles | Your own default titles for the Action, Audio, and Camera columns. |
| Hear frames while scrubbing | On by default, for lip sync on the Audio tab. |

## Capture

| Setting | What it does |
|---|---|
| Capture delay | 0 to 60 seconds of countdown before each capture, so hands and shadows can leave the set. Capturing again stops the countdown. |
| Low disk warning | When fewer than this many minutes of frames fit on the project's disk, the status bar shows how many are left, in red. 5 minutes by default; 0 turns it off, though Brick still tells you when the disk is almost full. |
| Black while capturing | On by default, so the screen doesn't light the set while a picture is taken. |
| Frames averaged | The webcam averaging new shots start with. |
| DSLR screen | Whether a DSLR shows live view on its own screen too. Off by default. |
| Lens stabilizer | Whether a DSLR's stabilizer is turned off, and whether a picture taken with it on is warned about. |

## Sounds

A **Playback** volume for the project's audio on every tab, from 0 to 100%, and the **sound effects** that play when a capture starts and when it's done. Turn them all off, set how loud they are, or pick your own sound file for each.

## Lighting {#lighting}

The connections for the [Lighting tab](../lighting-tab/):

- **Home Assistant**: the server's address, such as `http://homeassistant.local:8123`, and a long-lived access token, made on your profile page in Home Assistant. **Test** checks that the server answers and counts its lights.
- **DMX**: Off, **Art-Net** or **sACN** to an address you type or the whole network, or **USB Pro**, an ENTTEC DMX USB Pro or compatible interface on a serial port.

These are the only network connections Brick ever makes. It collects no telemetry and never checks for updates.

## Keyboard shortcuts {#keyboard-shortcuts}

Every shortcut can be changed. Each command can have up to three shortcuts, or none, and a shortcut can be up to three keys held together with any modifiers. Search to find a command, click its add button and press the keys, and click a shortcut to remove it. Commands can be returned to their defaults one at a time or all at once. See [Keyboard shortcuts](../keyboard-shortcuts/) for the defaults.

## The View menu

**View → Theme** picks the look: **Black**, the default, **Dark Gray**, **Light**, **High Contrast**, or **Match System**, which follows your system's dark mode. **View → UI Scale** makes the whole interface 80% to 200% of its size. Both apply at once.

## Project Settings

**File → Project Settings** is the project's own: its name, its frame rate, and how much space its trash and cache take, each with an action to empty it, and the scenes, shots, and takes removed on the Direct tab, each with **Restore** to put it back. Emptying the trash asks first, and is the only way Brick ever deletes a captured image for good.

## About Brick

**About Brick** shows the version and the license. Click Buddy. Then click Buddy a few more times.

{{< screenshot name="about" alt="About Brick, with Buddy beside the wordmark on a brick red title card" >}}
