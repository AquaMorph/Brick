---
title: Getting started
description: Install Brick, make a project, and capture your first frames.
weight: 1
---

## Install Brick

Download Brick for your computer from the [download page](../../download/). There are installers for macOS, Windows, and several Linux package formats, and every one of them supports Canon DSLRs and webcams.

## Make a project

The first time Brick opens, it shows the **project picker**. Choose **New Project…**, give your film a name, pick where to keep it, and choose a frame rate: 8, 12, 15, 24, or 30 frames a second. Buddy hops at the rate you pick, so you can see how smoothly each one moves. Many brickfilms are animated at 12 or 15 frames a second.

{{< screenshot name="new-project" alt="The New Project dialog, with the project's name typed on a brick red card beside Buddy" >}}

Brick makes a folder for the project and opens it. From then on, Brick opens the last project you worked on whenever it starts. Every change is saved as you make it, so there's no Save button.

{{< note tip >}}
The project is a plain folder of images and readable text files. You can back it up, copy it to another computer, or look inside it at any time. See [Projects](../projects/) for how it's laid out.
{{< /note >}}

## Plug in a camera

Connect a Canon DSLR with USB and turn it on, or plug in a webcam. Brick finds cameras as they come and go, connects to the last camera you used, and shows the active camera and its connection in the status bar at the bottom of the window. See [Cameras](../cameras/) for what each kind of camera can do.

## The seven tabs

A film moves through the tabs from left to right. You can switch tabs at any time with the tab bar, the **Window** menu, or {{< kbd "Ctrl+Shift+1" >}} through {{< kbd "Ctrl+Shift+7" >}} ({{< kbd "Cmd" >}} on macOS).

| Tab | What it's for |
|---|---|
| [Direct](../direct-tab/) | Break the film into scenes, shots, and takes, and pick the take you're working on. |
| [Audio](../audio-tab/) | Add the dialogue, music, and reference video a shot is animated to. |
| [Lighting](../lighting-tab/) | Key how the lights on the set change from frame to frame. |
| [Cinematography](../cinematography-tab/) | Set up the camera, check exposure and focus, and take test shots. |
| [MOCO](../moco-tab/) | Key a motion control rig frame by frame, starting with the camera's focus, and preview its moves. |
| [Animation](../animation-tab/) | Capture frames, play them back, and refine the motion. |
| [Export](../export-tab/) | Preview the film and write its frames out of the project. |

Exactly one take is **active** at a time. The Audio, Lighting, Cinematography, MOCO, and Animation tabs all work on the active take and its shot, and the status bar always says which one it is. When the disk the project is on has room for less than five minutes of frames (you can change this in [Settings](../settings/#capture)), the status bar shows about how many more fit, in red after the active take, worked out from the size of the last frame captured. Brick tells you when the disk is almost full, so you can make room before a shot is cut short.

## Capture your first frames

1. On the **Direct** tab, choose **Add scene**, then **Add shot**, then **New take**. Select the take and choose **Active take** in its details, if it isn't active already.
2. On the **Cinematography** tab, set up the camera's exposure and focus.
3. On the **Animation** tab, press {{< kbd "Enter" >}} to capture a frame. Move your puppet a little, and press {{< kbd "Enter" >}} again.
4. Press {{< kbd "Space" >}} to play the take back. Playback ends on live view, so you can see how the next frame will look before you take it.

{{< screenshot name="animation" alt="The Animation tab with live view of the set and the timeline of captured frames" >}}

That's the whole loop: move, capture, play, repeat. The [Animation tab](../animation-tab/) has the tools that help along the way, such as onion skins, the X-sheet, and drawings over the picture.

## Getting help

**Help → Documentation** opens these pages in your browser. **Help → Keyboard Shortcuts** lists every shortcut. **Help → Report a Bug** opens the bug report form on GitHub with your version and operating system filled in, and **Help → Open Log Folder** shows the logs to attach to it. **Help → Request a Feature** opens the feature request form with your version filled in, to say what you are trying to do and what would help. Brick never sends anything itself.
