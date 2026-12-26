---
title: Getting started
description: Animate a one-second shot and export it for editing.
weight: 1
---

## Install Brick

[Download Brick](../../download/) for macOS, Windows, or Linux. All installers support webcams and [compatible Canon cameras](../camera-compatibility/). For this exercise, set a small object on a table and keep the camera steady.

## Make a project

Choose **New Project…** in the project picker. Name your film, choose a folder, and select **12 fps**. At that speed, 12 pictures give you one second of animation. Try the other rates (8, 15, 24, or 30 fps) to see how Buddy’s hop changes.

{{< screenshot name="new-project" alt="The New Project dialog, with the project's name typed on a brick red card beside Buddy" >}}

Brick saves each change automatically and reopens your last project by default.

## Plug in a camera

Turn on a Canon camera connected by USB or plug in a webcam. Brick reconnects to the last camera you used if it’s available. Select the camera in **Cinematography** and check its connection in the status bar at the bottom of the window.

## Capture your first frames

1. In **Direct**, choose **Add Scene**, **Add Shot**, then **New Take**. Select the take and check **Active take** in its details. The status bar identifies the take that will receive your frames.
2. In **Cinematography**, set exposure and focus. Press {{< kbd "Enter" >}} to take a test shot. It stays out of the animation.
3. Switch to **Animation**. Press {{< kbd "Enter" >}} to capture the first frame. Move the object a small step, then capture again. Repeat until you have 12 frames.
4. Press {{< kbd "Space" >}} to play the take. Playback ends on live view so you can judge the next move before you capture it.

{{< screenshot name="animation" alt="Live view above the captured frames on the Animation timeline" >}}

Press {{< kbd "O" >}} to compare the object’s position with earlier frames. If one step looks too large, select that frame and press {{< kbd "R" >}} to [replace it](../animation-tab/#replacing-a-frame).

## Export your shot

In **Export**, select your take, choose **PNG**, and pick an empty folder outside the project. Click **Export**. In your editor, import the `.otio` timeline to open the shot with its [frames and audio in place](../export-tab/#files).

To include the shot in a whole film, use **Mark as Chosen Take** in Direct. The **active** take is where you capture. The **chosen** take is the one you want in the film.

## The seven tabs

Switch tabs at any time using the tab bar, the **Window** menu, or {{< kbd "Ctrl+Shift+1" >}} through {{< kbd "Ctrl+Shift+7" >}}. On macOS, use {{< kbd "Cmd" >}} in place of {{< kbd "Ctrl" >}}.

| Tab | Use it to |
|---|---|
| [Direct](../direct-tab/) | Import a script, organize shots, and choose takes. |
| [Audio](../audio-tab/) | Time dialogue, music, and reference footage. |
| [Lighting](../lighting-tab/) | Program fades and color changes. |
| [Cinematography](../cinematography-tab/) | Set up the camera and compare test shots. |
| [MOCO](../moco-tab/) | Plan and preview focus pulls and motor moves. |
| [Animation](../animation-tab/) | Capture, edit, and play frames. |
| [Export](../export-tab/) | Preview the film and export shots, audio, and a timeline. |

Watch the status bar for a remaining frame count in red. Brick uses the last capture’s file size and warns you when less than five minutes of footage will fit. Adjust the [warning threshold](../settings/#capture) or [set up a backup](../projects/#backups) before a long shoot.

## Getting help

Open **Help → Documentation** or **Keyboard Shortcuts** for quick reference. **Report a Bug** opens a GitHub form with your Brick version and operating system. Use **Open Log Folder** to find logs to attach. **Request a Feature** fills in your version. You review and submit either form yourself.
