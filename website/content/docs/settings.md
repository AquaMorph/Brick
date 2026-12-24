---
title: Settings
description: Set defaults for new projects and adjust capture, sound, lighting, and shortcuts.
weight: 12
---

Open **File → Settings** ({{< kbd "Ctrl+," >}}) or **Brick → Settings** ({{< kbd "Cmd+," >}}) on macOS. Choose **Save** to apply your preferences. To change the current project’s frame rate, use [Project Settings](#project-settings).

{{< screenshot name="settings" alt="The Settings dialog on its General page" >}}

## General

| Setting | Default and behavior |
|---|---|
| Folder for new projects | Your system’s videos folder. |
| Backup folder | Off until you choose a folder. Use another drive for [automatic backups](../projects/#backups). |
| Frame rate for new projects | 24 fps. Existing projects keep their rate. |
| Reopen the last project | On. Disable to start at the project picker. |
| Remember the window | On. Restores window size and position. |
| Keep the computer awake | On. Prevents sleep between captures. |
| Script estimates | 60 seconds and 55 lines per page. |
| X-sheet column titles | Action, Audio, and Camera. Customize the starting labels here. |
| Hear frames while scrubbing | On. Plays a frame of sound as you scrub in Audio. |

## Capture

| Setting | Default and behavior |
|---|---|
| Capture delay | Set a countdown of 0–60 seconds. Press Capture again to cancel it. |
| Low disk warning | The status bar turns the remaining frame count red below five minutes of footage. Set 0 to disable this warning. The nearly full disk alert stays on. |
| Black while capturing | On. Darkens live view to keep screen light off the set. |
| Frames averaged | Sets [webcam averaging](../cameras/#reduce-noise) for new shots. |
| Activity LED | Off. Sets the [activity light](../cameras/#logitech-webcams) of supported Logitech webcams to Off, On, Blink, or Auto. |
| Anti-flicker | Default keeps the webcam’s own setting. Choose 50 Hz or 60 Hz to match the local power frequency and reduce flicker under artificial light on supported webcams. |
| DSLR screen | Off. Enable to display live view on the camera too. |
| Lens stabilizer | Choose whether to disable stabilization and warn when it’s active during capture. |

## Sounds

Set **Playback** volume from 0% to 100% across all tabs. For capture sounds, adjust the effects volume, disable effects, or choose separate files for the start and end of each exposure.

## Lighting {#lighting}

Enter your **Home Assistant** address (for example, `http://homeassistant.local:8123`) and a long-lived access token from your Home Assistant profile. Choose **Test** to check the connection and count available lights.

DMX devices belong to the project. Set them up with [DMX Devices](../lighting-tab/#dmx-devices) on the Lighting tab.

The Home Assistant server and your DMX devices are the only network connections Brick ever makes. It collects no telemetry and never checks for updates.

## Keyboard shortcuts {#keyboard-shortcuts}

Search for a command, click its add button, and press the new combination. Each command accepts up to three shortcuts. Each shortcut can include up to three keys plus modifiers. Click a binding to remove it, or restore [defaults](../keyboard-shortcuts/) for one command or all commands.

## The View menu

Choose **View → Theme** for **Black** (default), **Dark Gray**, **Light**, **High Contrast**, or **Match System**. **View → UI Scale** resizes the interface from 80% to 200%. Both changes take effect immediately.

## Project Settings

Open **File → Project Settings** to rename the project, adjust playback speed, check disk usage, or [restore removed items](../projects/#restore-a-scene-shot-or-take). Clearing the cache removes rebuildable files. Confirming **Empty Trash** permanently deletes removed files.

## About Brick

**About Brick** shows your version and license. Click Buddy a few times for a surprise.

{{< screenshot name="about" alt="About Brick, with Buddy beside the wordmark on a brick red title card" >}}
