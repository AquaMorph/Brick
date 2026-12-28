---
title: Animation tab
description: Capture frames, check the motion, and plan each pose with the X-sheet and drawings.
weight: 8
---

The **live view card** in the timeline marks where the next frame goes. Leave it at the end to extend the take, or drag it between frames to insert a pose. You can also use **Capture After This Frame** and **Capture at End**.

{{< screenshot name="animation-onion-skin" alt="The Animation tab with onion skins over live view, the X-sheet beside it, and the take's frames in the timeline" >}}

[Shortcuts](../keyboard-shortcuts/#animation-tab) work anywhere on this tab unless you’re typing in a text field.

## Capturing

Press {{< kbd "Enter" >}} or click **Capture**. Brick saves the frame to disk before adding it to the timeline.

By default, live view goes black during exposure to keep screen light off the set. Sounds mark the start and finish. In [Settings](../settings/#capture), you can change both cues or add a delay to give yourself time to step away.

Press {{< kbd "Backspace" >}} twice quickly to remove the last capture. A single press leaves it in place.

### Capture a series

For a pause while the lights or focus change, capture a series. Each frame is a separate exposure. For a perfectly still pause, use a [hold](#the-timeline) to repeat one picture.

- Press {{< kbd "Alt+2" >}} through {{< kbd "Alt+9" >}} for 2–9 frames or {{< kbd "Alt+0" >}} for 10.
- For a custom length, press {{< kbd "Alt+Enter" >}} or hold {{< kbd "Enter" >}} for half a second. Enter 1–999 frames or a duration such as `1.5s`. On a number pad, press {{< kbd "+" >}} for the `s`. To back out, delete the number and press {{< kbd "Backspace" >}} again. At 12 fps, that gives you 18 pictures. Brick rounds to the nearest frame.
- **Stop** shows the capture count. Press the capture key again to stop early. Switching tabs or a failed capture also ends the series.

### Replacing a frame

1. Select the frame and press {{< kbd "R" >}}, click **Replace**, or choose **Replace This Frame** from its menu.
2. Check live view. Brick moves the capture point just before the selected frame and restores its lighting, rig position, and onion skins.
3. Capture again. The new picture keeps the original holds, and the capture point returns to its previous position.

To cancel before capturing, press {{< kbd "Escape" >}} or click **Cancel**. After capture, **Undo** restores the original picture.

### Waiting for the MOCO rig

After each capture, the [MOCO rig](../moco-tab/) moves to the next frame’s position. The live view badge estimates the time remaining. Capture waits until the rig is ready.

## Playback

Press {{< kbd "Space" >}} to play from the selected frame at the project frame rate. Press again to stop. Playback uses its own clock and shows every frame in order.

Each pass ends on the latest live view. Turn on **Loop** and adjust the puppet between passes to try out the next pose.

| Control | Key | What it does |
|---|---|---|
| Loop | {{< kbd "L" >}} | Plays the take over and over. |
| High resolution | {{< kbd "H" >}} | Plays high-resolution previews of the captured images. |
| Mute | {{< kbd "M" >}} | Mutes the shot's audio, when it has some. |
| Last | | Plays only the last N frames, set in its menu, to review the newest motion. The menu can also end each pass on a black frame. |
| First, previous, next, last | {{< kbd "Home" >}} {{< kbd "Left" >}} {{< kbd "Right" >}} {{< kbd "End" >}} | Moves through the frames. |
| Live | {{< kbd "Escape" >}} | Returns to live view. |

The viewer’s timecode shows the current position in hours, minutes, seconds, and frames. At 12 fps, `00:00:01:06` is 1.5 seconds into the take.

## A monitor for the viewer

With a second monitor connected, choose it in **View → Full Screen Viewer** to fill it with live view and playback, along with your overlay, guides, and drawings. The controls stay in the main window. On other tabs, the monitor shows live view. Choose **Off** to close it.

Brick remembers the monitor and uses it again the next time you open a project.

## Onion skins and the difference view

Press {{< kbd "O" >}} to toggle the overlay. Use the adjacent menu to choose a mode, frame count, and opacity. Double-click the opacity slider to reset it.

- **Onion skin** overlays up to five frames before the capture point.
- **Difference** compares live view with the previous frame. Unchanged areas appear black.

## The timeline

Click a thumbnail to inspect a frame. The ruler marks frames and seconds. Adjust the slider on the right to fit more thumbnails, or press {{< kbd "T" >}} to collapse the timeline.

- **Remove** a selected frame with {{< kbd "Delete" >}}. It goes to the project trash.
- **Move** a frame left or right with the controls or by dragging.
- **Hold** a pose by dragging the right edge of its block. The picture and its holds move together.

Use {{< kbd "Ctrl+Z" >}} to undo edits or captures and {{< kbd "Ctrl+Shift+Z" >}} to redo them. Undo moves a capture to the trash. Redo restores it.

## The X-sheet

Press {{< kbd "X" >}} to open the exposure sheet. Set the planned length at the top. Each row represents one frame, with a heavier line every second. Start with **Action**, **Audio**, and **Camera**, or use **Add Column** for each character.

All takes share the shot’s plan. Entries stay on their frame numbers as you edit the take. Marks show captured frames, vertical lines show holds, and brick red marks live view. [Lip sync](../audio-tab/#lip-sync) adds a mouth column for each character.

- Click a cell to write in it. {{< kbd "Enter" >}} moves down, {{< kbd "Tab" >}} across.
- Drag the handle at a cell's bottom left down to draw a **duration line**, for a sound or action that lasts several frames.
- Click the narrow column beside a row's number to tag it as a **Key**, **Breakdown**, or **In-between**. The tag shows on the frame in the timeline too.
- Select rows or cells by dragging, then copy, cut, paste, clear, or move them. Copied cells paste into a spreadsheet, and back.
- Right-click a selection to insert or delete rows.

## Drawings

Press {{< kbd "D" >}} to draw over live view, captured frames, or playback. All takes of the shot share the drawings.

{{< screenshot name="animation-drawing" alt="A curve drawn over live view with ticks spacing out the ball's path, and the drawing panel beside the viewer" >}}

- **Pen** draws freehand, **Line** draws a straight line ({{< kbd "Shift" >}} keeps it to 15° steps), and **Curve** draws a curve with two handles to bend it.
- **Select** picks a drawing to move it or drag its handles.
- Each drawing has its own color and line width.

### Spacing charts

Add ticks to a line or curve to plan the distance between poses. Each end marks a key pose. Each tick marks an intermediate frame.

Choose **Even**, **Slow out**, **Slow in**, or **Slow in and out** in the velocity graph. For finer control, drag a tick along the path. Display ticks as lines, dots, rings, or a chart. You can number them and highlight the next frame.

### Following a point

To anchor a drawing to a moving puppet, choose **Pick Point**. Use the magnifier to find a distinctive detail, then click it. Brick tracks that point through the take and live view as the puppet turns, changes size, or briefly slips behind a hand. If the target drifts, drag it back to resume tracking.

## The reference video

Press {{< kbd "V" >}} to see the matching frame of the [reference video](../audio-tab/#the-reference-video) beside the viewer. Open it in a separate window to use a second screen.

## Composition guides

{{< kbd "G" >}} shows the composition guides set up on the [Cinematography tab](../cinematography-tab/#composition-guides) over live view, frames, and playback.

## Themes

Choose **View → Theme** to change the appearance of every tab. The example below uses **Light**.

{{< screenshot name="animation-light" alt="The Animation tab in the Light theme, with a frame selected in the timeline" >}}
