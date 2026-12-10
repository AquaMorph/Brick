---
title: Export tab
description: Preview the film with its sound, then write its frames out as an image sequence.
weight: 8
---

The Export tab writes frames out of the project as a numbered image sequence, ready for an editor or compositing program. Brick never exports video: you keep every frame, at full quality, to finish the film however you like.

{{< screenshot name="export" alt="The Export tab previewing the whole film, with its filmstrip, the chosen takes, and the export settings" >}}

## What to export

The list on the left has the **whole film**, each scene, each shot, and each take. Select one to export it. For the film, a scene, or a shot, the chosen take of each shot is used.

The details show how many frames will be written, how long they run, and how much room they take. Shots left out because they have no chosen take are marked. Each shot's take can be changed right here, which changes its chosen take, and with a single take selected, a button marks it as its shot's chosen take.

## Preview

The middle of the tab plays what's selected as it will be written, holds included, at the project's frame rate, with each shot's audio. The filmstrip under it shows each take as wide as it plays, with the audio's waveform; click or drag along it to move through the film. Shots without a chosen take are hatched gaps; click one to find it on the Direct tab.

{{< kbd "Space" >}} plays and stops, {{< kbd "Left" >}} and {{< kbd "Right" >}} step, and {{< kbd "Home" >}} and {{< kbd "End" >}} go to the first and last frames.

## Formats

| Format | What's written |
|---|---|
| Original | The final images exactly as the camera made them, RAW files or JPEGs, each keeping its extension, such as `frame_00001.cr3`. |
| JPEG or PNG | Each frame at the height you pick, never scaled up. RAW files are developed the way the camera would, with the settings they were taken with. |

Held frames are written as separate files, so the sequence plays correctly at the project's frame rate anywhere. Beside the frames, Brick writes a small text file with the frame rate and frame count.

{{< note >}}
RAW files are developed with Canon's RAW engine on Windows and macOS. Each is developed by a separate short-lived copy of Brick, so a file that crashes the engine never stops the export. Where the engine isn't available, a RAW file is written from the full size JPEG every Canon RAW file holds.
{{< /note >}}

## Exporting

Pick a destination outside the project that's empty or doesn't exist yet, so an export never mixes with an earlier one. Brick shows the space free on that disk, and won't start an export of original files that can't fit.

Exporting runs in the background with a progress bar and can be canceled. A canceled or failed export removes what it wrote. Exporting never changes anything in the project.
