---
title: Animation tab
description: Capture, play back, and refine the motion with onion skins, the X-sheet, and drawings.
weight: 8
---

The Animation tab is where the animating happens. Live view is in the middle, the transport bar below it, and the timeline of the take's frames at the bottom. The X-sheet, the drawing panel, or the reference video can sit beside the viewer.

{{< screenshot name="animation-onion-skin" alt="The Animation tab with onion skins over live view, the X-sheet beside it, and the take's frames in the timeline" >}}

Its shortcuts work without clicking on anything first, and are off while you type in a text field. Every shortcut can be changed in [Settings](../settings/#keyboard-shortcuts).

## Capturing

Press {{< kbd "Enter" >}}, or the **Capture** button, to capture a frame. Capturing never holds the program up: live view keeps running, and the frame appears in the timeline as soon as it's safely on disk.

New frames go where the **live view card** is in the timeline, the end of the take by default. Drag the live view card to another place to capture there instead.

While a capture runs, live view goes black, so the screen doesn't light the set, and a sound plays when it starts and when it's done, so you can work without watching the screen. Both can be turned off in [Settings](../settings/), which also has a **capture delay** that counts down before each capture so your hands and their shadows can leave the set.

Press {{< kbd "Backspace" >}} twice quickly to remove the frame you just captured. A single press does nothing, so a stray key never costs a frame.

### Replacing a frame

To capture one frame again without redoing the frames after it, such as when a puppet got bumped, select the frame and choose **Replace**, **Replace This Frame** in its menu, or press {{< kbd "R" >}}. Live view comes back with the capture point just before the frame, so the lights, the [MOCO rig](../moco-tab/), and onion skins are all as they were for that frame. The next capture takes its place, keeping its holds, and the capture point goes back to where it was. **Undo** puts the old frame back. {{< kbd "Escape" >}} or **Cancel** stops without capturing.

### Waiting for the MOCO rig

When the shot has [MOCO](../moco-tab/) keys, the rig is sent to the next frame's position after each capture. While it moves, a badge in the corner of live view says about how many seconds it has left, and a capture waits for it, with the capture button saying so.

## Playback

Press {{< kbd "Space" >}} to play the take at the project's frame rate, and again to stop. Playback runs on its own clock, never the screen's, and never skips a frame, so what you see is how the film will move.

Playback ends on **live view**, so you can see how the next frame will look in the motion before you capture it. The live view frame is always the camera's newest, so a change you make while playback loops shows the next time round.

The transport bar holds:

| Control | Key | What it does |
|---|---|---|
| Loop | {{< kbd "L" >}} | Plays the take over and over. |
| Last | | Plays only the last N frames, set in its menu, to review the newest motion. The menu can also end each pass on a black frame. |
| High resolution | {{< kbd "H" >}} | Plays the captured pictures rather than the live view previews. |
| Mute | {{< kbd "M" >}} | Mutes the shot's audio, when it has some. |
| First, previous, next, last | {{< kbd "Home" >}} {{< kbd "Left" >}} {{< kbd "Right" >}} {{< kbd "End" >}} | Moves through the frames. |
| Live | {{< kbd "Escape" >}} | Returns to live view. |

When a frame is selected in the timeline, playback starts from it. The position readout shows the timecode of the frame in the viewer, such as `00:00:01:06`.

## Onion skins and the difference view

The live view overlay, {{< kbd "O" >}}, helps you place the next frame:

- **Onion skin** shows up to five frames before the capture point through live view, at the opacity you set.
- **Difference** shows only what changed since the last frame: live view with the last frame subtracted, black where nothing moved.

Pick which one, and the onion skins' frames and opacity, from the menu beside the toggle.

## The timeline

The timeline shows a thumbnail of every frame, under a ruler numbering frames and marking seconds. Click a frame to see it in the viewer. The slider at its right makes the frames narrower so more fit, and {{< kbd "T" >}} collapses the timeline to give the viewer more room.

With a frame selected, you can:

- **Remove** it with {{< kbd "Delete" >}}. It goes to the project's trash.
- **Move** it left or right, or drag it.
- **Hold** it, repeating its picture for more frames without copying the image. A held frame and its holds move as one block; drag the right end of the block to add or remove holds.

Frame edits and captures can be undone with {{< kbd "Ctrl+Z" >}} and redone with {{< kbd "Ctrl+Shift+Z" >}}. Undoing a capture moves the frame to the trash, and redoing it brings it back.

## The X-sheet

The X-sheet, {{< kbd "X" >}}, is an exposure sheet: it plans the shot frame by frame, as a paper one does. It has a row for each frame, with a heavier line each second, and columns to write in: **Action**, **Audio**, and **Camera** by default. Add columns of your own with **Add Column**, such as one for each character.

The X-sheet belongs to the shot, so every take follows the same plan, and what's written stays on its frame number. Set the planned length at its top. It also shows the active take against the plan: a mark beside each row that has a frame, a line down through held frames, and the live view row in brick red. A shot with mouths marked for [lip sync](../audio-tab/#lip-sync) also has a column of them for each character.

- Click a cell to write in it. {{< kbd "Enter" >}} moves down, {{< kbd "Tab" >}} across.
- Drag the handle at a cell's bottom left down to draw a **duration line**, for a sound or action that lasts several frames.
- Click the narrow column beside a row's number to tag it as a **Key**, **Breakdown**, or **In-between**. The tag shows on the frame in the timeline too.
- Select rows or cells by dragging, then copy, cut, paste, clear, or move them. Copied cells paste into a spreadsheet, and back.
- Right-click a selection to insert or delete rows.

## Drawings

The drawing panel, {{< kbd "D" >}}, draws references over the picture: freehand strokes, straight lines, and curves. They show over live view, captured frames, and playback, and belong to the shot, so every take shows them.

{{< screenshot name="animation-drawing" alt="A curve drawn over live view with ticks spacing out the ball's path, and the drawing panel beside the viewer" >}}

- **Pen** draws freehand, **Line** draws a straight line ({{< kbd "Shift" >}} keeps it to 15 degree steps), and **Curve** draws a curve with two handles to bend it.
- **Select** picks a drawing to move it or drag its handles.
- Each drawing has its own color and line width.

### Spacing charts

A line or curve can have **ticks**, like an animator's spacing chart: a key at each end and a tick for each frame between them. A velocity graph in the panel spaces them, with **Even**, **Slow out**, **Slow in**, and **Slow in and out** a click away, or drag a tick along the path over the picture and the spacing follows. Ticks can be numbered, drawn as lines, dots, rings, or a chart, and can mark where the next frame goes.

### Following a point

A drawing can **follow a point** of the picture, so it moves with the puppet it belongs to. Choose **Pick Point** and click the picture; a magnifier shows how well the point there can be followed. Brick follows it through the take's frames and live view, even when it's turned, nearer, or partly hidden by a hand. Where it goes astray, drag its target to put it right, and it's followed from there.

## The reference video

With a reference video on the [Audio tab](../audio-tab/#the-reference-video), {{< kbd "V" >}} shows its picture for the frame in the viewer, beside the viewer or in a window of its own, which you can put on another screen.

## Composition guides

{{< kbd "G" >}} shows the composition guides set up on the [Cinematography tab](../cinematography-tab/#composition-guides) over live view, frames, and playback.

## Themes

The Animation tab, like every tab, follows the theme picked in **View → Theme**: Black, Dark Gray, Light, High Contrast, or Match System.

{{< screenshot name="animation-light" alt="The Animation tab in the Light theme, with a frame selected in the timeline" >}}
