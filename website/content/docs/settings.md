---
title: Settings
description: Set defaults for new projects and adjust capture, sound, lighting, shortcuts, and controllers.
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

Set **Playback** volume from 0% to 100% across all tabs. For sound effects, adjust the volume, disable them, or choose separate files for the start of a capture, the end of a capture, and removing a frame.

## Lighting {#lighting}

Enter your **Home Assistant** address (for example, `http://homeassistant.local:8123`) and a long-lived access token from your Home Assistant profile. Choose **Test** to check the connection and count available lights.

DMX devices belong to the project. Set them up with [DMX Devices](../lighting-tab/#dmx-devices) on the Lighting tab.

The Home Assistant server and your DMX devices are the only network connections Brick ever makes. It collects no telemetry and never checks for updates.

## Keyboard shortcuts {#keyboard-shortcuts}

Search for a command, click its add button, and press the new combination. Each command accepts up to three shortcuts. Each shortcut can include up to three keys plus modifiers. Click a binding to remove it, or restore [defaults](../keyboard-shortcuts/) for one command or all commands.

## Control Pads {#controllers}

Open **Settings → Control Pads**, choose **Numpad** or **Macro pad**, turn on **Enable controller**, then choose **Save**. Both pads start off. You can enable either or both. To set up motors, use Controllers in the MOCO tab.

Some pads can run [firmware made for Brick](../controllers/) instead, with a layer of keys for each tab. **Backlight brightness** sets how bright their keys are, and changes with the knob if you dim them on the pad. **Battery** shows how much charge the pad has left.

{{< screenshot name="controllers" alt="Control Pads with keypad Enter selected, plus assigned to capture two frames and zero assigned to playback" >}}

### Try the Capture layout

- On a **numpad**, tap **Enter** to capture a frame, hold it to enter a count, or press **+** just above Enter to capture two frames. Press **0** or **5** to play or stop, **4** and **6** to step between frames, **8** to return to live view, and **3** to toggle the overlay. The number row and main Enter key keep their usual shortcuts by default.
- On a **macro pad**, the buttons start at **F13** and run through **F24**, from left to right across three rows. **F13** captures one frame and **F16** captures two. If your operating system takes a key before Brick receives it, program the pad to send another key and use **Learn Key**.

### Customize a pad

Press a physical button or click a key in the diagram. The key lights up without running its command. Click a command, or search and press **Enter** to assign the first match. Search also recognizes short labels such as **Count**. A dot marks a customized key. A red line marks a capture command.

To change the physical input, select a position, click **Learn Key**, then press a single key without modifiers. **Escape** cancels learning. Brick reserves the original pad keys so each position can be reset independently. Devices that send the same key share its assignment.

Use **Review** for playback without capture commands, or **Blank** to start with every button unassigned. Changing layouts keeps learned inputs. **Reset Key** restores one original input and its command in the selected layout. **Reset Layout** does this for every button on the pad. **Cancel** discards unsaved edits.

Enabled pads take priority over keyboard shortcuts in Animation, even for **Unassigned** buttons. Check the shortcut notice below the diagram for conflicts. While you type, use a menu, or work in another tab, the keyboard works normally.

## The View menu

Choose **View → Theme** for **Black** (default), **Dark Gray**, **Light**, **High Contrast**, or **Match System**. **View → UI Scale** resizes the interface from 80% to 200%. Both changes take effect immediately.

## Project Settings

Open **File → Project Settings** to rename the project, adjust playback speed, check disk usage, or [restore removed items](../projects/#restore-a-scene-shot-or-take). Clearing the cache removes rebuildable files. Confirming **Empty Trash** permanently deletes removed files.

## About Brick

**About Brick** shows your version and license. Click Buddy a few times for a surprise.

{{< screenshot name="about" alt="About Brick, with Buddy beside the wordmark on a brick red title card" >}}
