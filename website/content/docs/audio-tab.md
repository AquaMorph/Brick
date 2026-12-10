---
title: Audio tab
description: Place dialogue, music, and a reference video on a shot's timeline, and scrub them frame by frame.
weight: 4
---

The Audio tab holds what a shot is animated to: audio files on a timeline, and one reference video. It works on the shot of the active take, and every take of the shot shares them.

{{< screenshot name="audio" alt="The Audio tab with the mix and a music file's lane on the timeline, and the music's details beside it" >}}

## Adding sound

**Add Audio…** adds one or more audio files: WAV, AIFF, MP3, FLAC, Ogg Vorbis, AAC and ALAC (`.m4a` and `.aac`), and CAF. You can also drop files on the tab from your file manager. Each file is copied into the shot's `audio/` folder and placed on the timeline starting at the playhead. Files are copied and read in the background, so Brick never waits on them.

Removing a sound moves its file to the project's trash.

## The reference video

A shot can have one reference video: footage of an actor, or a previous version of the shot, to match the animation against. Choose **Set Reference Video…**, or drop a video on the tab. MP4 and QuickTime files (`.mp4`, `.mov`, `.m4v`) are supported. On Linux the video must be H.264; on macOS and Windows, anything the system can play works, HEVC and ProRes included. A video recorded on an upright phone is turned upright.

The video is read into a picture for each frame of the shot at the project's frame rate, and its audio can be heard as part of the mix. See [the reference video on the Animation tab](../animation-tab/#the-reference-video).

## The timeline

The timeline has the **mix** at the top, the sound of the whole shot, and a lane for the reference video and each audio file below it. Each sound is a bar from the frame it starts on, drawn with its waveform.

- Drag a bar to change the frame it starts on. A sound can start before frame 1, so only its later part is heard.
- Each lane's header has the sound's name, its volume, and its **mute** and **solo** buttons. Click it to select the sound.
- The ruler marks seconds and frames, and where the take's frames end and the X-sheet's planned length.
- Zoom with the slider, by pinching, or by scrolling with {{< kbd "Ctrl" >}} held ({{< kbd "Cmd" >}} on macOS). **Fit** shows the whole shot.
- Drag the bottom edge of a lane's header to make every lane taller or shorter.

## Volume, mute, and solo

Each sound plays at 0% to 200% of how it was recorded, set in its lane's header or its details. Double click the slider to return it to 100%. **Mute** takes a sound out of the mix on every tab. **Solo** is only for listening on this tab: while any sound is soloed, only the soloed sounds play. Solo is never saved.

## Playing and scrubbing

Press {{< kbd "Space" >}} or the play button to play from the playhead, and again to stop. {{< kbd "Home" >}}, {{< kbd "Left" >}}, {{< kbd "Right" >}}, and {{< kbd "End" >}} go to the first frame, step a frame back or on, and go to the last frame.

Each frame you step or drag the playhead to is heard for that frame's length, so you can find each sound frame by frame, as lip sync needs. You can turn this off in [Settings](../settings/).

## A sound's details

Select a sound to see its name, format, and length; its whole waveform, with clipping marked where turning it up makes it too loud; the frames it starts and ends on; whether it's in the mix; its volume; and a button to remove it. The reference video's picture for the playhead's frame is shown above.

With a sound selected, {{< kbd "Delete" >}} removes it, {{< kbd "Alt+Left" >}} and {{< kbd "Alt+Right" >}} move it a frame, and {{< kbd "Escape" >}} cancels a drag or deselects it.

## Undo

Adding, moving, muting, changing the volume of, and removing sounds can be undone with {{< kbd "Ctrl+Z" >}} and redone with {{< kbd "Ctrl+Shift+Z" >}}. Undoing a removal brings the file back from the trash. Replacing the reference video can't be undone.
