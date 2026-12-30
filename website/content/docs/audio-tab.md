---
title: Audio tab
description: Time dialogue, music, and reference video to the frame.
weight: 4
---

Every take of a shot shares the same mix and one optional reference video. Position dialogue before marking mouth shapes. Moving a clip leaves those marks on their original frames.

{{< screenshot name="audio" alt="The Audio tab with the mix and a music file's lane on the timeline, and the music's details beside it" >}}

## Adding sound

Choose **Add Audio…** or drag files onto the tab. Brick copies them into the shot’s `audio/` folder in the background and places each clip at the playhead. Supported formats include WAV, AIFF, MP3, FLAC, Ogg Vorbis, AAC and ALAC (`.m4a` and `.aac`), and CAF.

Removing a sound moves its file to the project's trash.

## The reference video

Choose **Set Reference Video…** or drop an MP4 or QuickTime file (`.mp4`, `.mov`, `.m4v`) onto the tab. Linux requires H.264. Windows and macOS use system codecs, including HEVC and ProRes where available. Brick respects phone video orientation.

Brick samples the video at the project frame rate and includes its sound in the mix. Press {{< kbd "V" >}} in [Animation](../animation-tab/#the-reference-video) to match your pose to the corresponding video frame.

## The timeline

The top waveform shows the combined **mix**. Below it, each audio file and the reference video have separate lanes.

- Drag a bar to change the frame it starts on. A sound can start before frame 1, so only its later part is heard.
- Each lane's header has the sound's name, its volume, and its **mute** and **solo** buttons. Click it to select the sound.
- The ruler marks seconds and frames, and where the take's frames end and the X-sheet's planned length.
- Zoom with the slider, by pinching, or by scrolling with {{< kbd "Ctrl" >}} held ({{< kbd "Cmd" >}} on macOS). **Fit** shows the whole shot.
- Drag a lane's header up or down to change the order of the lanes.
- Drag the bottom edge of a lane's header to make every lane taller or shorter.

## Lip sync

Scrub to the first frame of a sound. Click a shape in the **Mouth** chart on the right or press its number key. The [X-sheet](../animation-tab/#the-x-sheet) shows which mouth to use on each frame.

| Key | Mouth |
| --- | --- |
| {{< kbd "1" >}} | A, I |
| {{< kbd "2" >}} | E |
| {{< kbd "3" >}} | O |
| {{< kbd "4" >}} | U |
| {{< kbd "5" >}} | C, D, G, K, N, R, S, Th, Y, Z |
| {{< kbd "6" >}} | F, V |
| {{< kbd "7" >}} | L |
| {{< kbd "8" >}} | M, B, P |
| {{< kbd "9" >}} | W, Q |
| {{< kbd "0" >}} | Rest, not speaking |

Each shape lasts until the next mark. Tap the keys during playback for a first pass, then drag marks under the waveform to refine their timing. Choose the same shape on its starting frame to remove it.

Choose **Add Character** and enter a name for each speaker. Each gets a separate band and X-sheet column. Click a band header or use {{< kbd "Up" >}} and {{< kbd "Down" >}} to switch speakers. The trash button removes that character and their marks.

## Volume, mute, and solo

Set volume from 0% to 200% in the lane header or details. Double-click to restore 100%. **Mute** excludes a sound on every tab. **Solo** isolates one or more sounds on this tab only and resets between sessions.

## Playing and scrubbing

Press {{< kbd "Space" >}} to play or stop. Step with {{< kbd "Left" >}} and {{< kbd "Right" >}} or jump to the first and last frames with {{< kbd "Home" >}} and {{< kbd "End" >}}.

Dragging or stepping the playhead plays one frame of sound at a time. Disable **Hear frames while scrubbing** in [Settings](../settings/#general) for silent scrubbing.

## A sound's details

Select a clip to see its name, format, duration, start and end frames, mix status, volume, and removal button. Check the waveform for clipping after raising the volume. The video preview above follows the playhead.

With a sound selected, {{< kbd "Delete" >}} removes it, {{< kbd "Alt+Left" >}} and {{< kbd "Alt+Right" >}} move it a frame, and {{< kbd "Escape" >}} cancels a drag or deselects it.

## Undo

Use {{< kbd "Ctrl+Z" >}} and {{< kbd "Ctrl+Shift+Z" >}} to undo and redo clip edits, volume and mute changes, and character or mouth edits. Undoing removal restores the file from the trash. **Replacing the reference video cannot be undone.**
