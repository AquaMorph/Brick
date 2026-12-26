---
title: Export tab
description: Preview the cut with sound and export shots, audio, and a timeline.
weight: 9
---

The preview includes each shot’s audio. Export writes pictures, audio files, and a timeline that puts them together in your video editor, where you finish the movie.

{{< screenshot name="export" alt="The Export tab previewing the whole film, with its filmstrip, the chosen takes, and the export settings" >}}

## What to export

Select **Whole film**, a scene, a shot, or a single take. A single take exports even if you chose a different take for the film.

For all other selections, Brick uses each shot’s **chosen take** and skips shots without one. Check the frame count, running time, and estimated size. Selecting another take here also changes the [chosen take in Direct](../direct-tab/#the-chosen-take).

## Preview

Preview plays at the project frame rate, including holds. Each strip’s width represents its duration, with the waveform underneath. Click or drag to scrub. A hatched gap means a shot has no chosen take. Click the gap to open it in Direct.

{{< kbd "Space" >}} plays and stops, {{< kbd "Left" >}} and {{< kbd "Right" >}} step, and {{< kbd "Home" >}} and {{< kbd "End" >}} go to the first and last frames.

## Formats

| Format | Output |
|---|---|
| Original | Unmodified RAW or JPEG files with their original extensions, such as `.cr3`. |
| JPEG or PNG | Images with the shot’s orientation applied. Choose full resolution or a maximum height. Brick preserves proportions and never enlarges smaller frames. |

Each held frame gets its own file. Check `sequence.txt` beside the frames for the frame count and frame rate.

{{< note >}}
Check for missing originals before exporting. If Brick reports a missing file, it substitutes a high-resolution preview (about 2K). Restore the original first if you need full quality.
{{< /note >}}

On Windows and macOS, Brick develops RAW files for JPEG and PNG using Canon’s engine in a separate process for each image. Where the engine is unavailable, Brick uses the embedded JPEG.

## Files

| Files | Output |
|---|---|
| Shots and timeline | A folder for each shot with its frames and audio files, and a timeline named after what you export, such as `My Film.otio`. |
| One sequence | Every frame in one sequence, such as `frame_00001.jpg`, without audio. |

Open the timeline in an editor that imports OpenTimelineIO. In DaVinci Resolve, choose **File → Import → Timeline**. The shots appear in order with their audio in place.

- The timeline runs at 24 fps, or 30 fps for a 15 or 30 fps project. Each picture is held to match the project frame rate.
- Audio files are the originals, trimmed on the timeline. Muted sounds are left out. Volume changes aren’t included, so set levels in your editor.
- The timeline uses full paths. If you move the exported folder, relink the files in your editor.

## Exporting

Choose an empty or new folder outside the project. Check available space, then click **Export**. Brick blocks an Original export that won’t fit and warns if a converted sequence may exceed the available space.

You can keep working while the progress bar advances. If you cancel or the export fails, Brick removes the files it wrote. The source images stay intact.
