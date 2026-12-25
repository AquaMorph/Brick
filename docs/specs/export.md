# Export

- **EX1** — Export writes a numbered image sequence (for example `frame_00001.jpg`) to a directory chosen by the user outside the project.

- **EX2** — Export can be run for a single take, a shot, a scene, or the whole film. For shots, scenes, and the film, the chosen take of each shot is used (DT6).

- **EX3** — Held frames are written as separate files so the sequence plays correctly at the project frame rate in other software.

- **EX4** — The output format is either the original captured files unchanged or JPEG/PNG at a user selected resolution. The original files are the final images (P14), RAW files or JPEGs, each keeping its extension (`frame_00001.cr3`). A frame whose final image is gone is written from its high resolution preview, and the tab says how many are before the export is started.

- **EX5** — Export never changes anything in the project. Choosing takes on the Export tab (EX14) is not part of exporting.

- **EX6** — Export writes a small text file with the sequence describing the project frame rate and frame count.

- **EX7** — The Export tab lists the whole film, its scenes, its shots, and their takes. Selecting one chooses what is exported (EX2). The tab shows how many frames will be written and their duration at the project frame rate, and names the shots left out because they have no chosen take.

- **EX8** — The destination must be a full path without `..` in it, outside the project directory, and must be empty (hidden files aside) or not exist yet, so an export never mixes with an earlier one or overwrites other files.

- **EX9** — Exporting runs in the background with a progress bar and can be canceled. Until it ends, the other tabs can be looked at but nothing in them changed. A canceled or failed export removes the files it wrote and the folders it made, leaving the destination as it was.

- **EX10** — Frames written as JPEG or PNG are made from their final image (P14): a JPEG as it is, and a RAW file developed the way the camera would, with the settings it was taken with, by Canon's EDSDK for RAW Develop when Brick is built with it (B2). Each RAW file is developed by a separate short lived copy of the program, so a file that crashes Canon's RAW engine never stops Brick or the export. Otherwise a RAW file is written from the full size JPEG it holds, which the program reads itself without decoding RAW data, so no other RAW decoder is needed (R6); it is more compressed than the camera's own JPEGs. A RAW file that can be neither developed nor read is written from its high resolution preview. They are turned upright according to the camera's orientation tag, then turned as their previews were for a camera mounted upside down or mirrored (C19), and scaled down to the chosen height keeping their aspect ratio. They are never scaled up.

- **EX11** — The middle of the Export tab is a preview that plays what is selected for export (EX2) as it will be written, holds included (EX3), at the project frame rate. Its viewer shows each frame whole, with the shot and take it comes from in its corner. A transport bar under it shows the position as a timecode and in frames, and has buttons to go to the first frame, step back a frame, play or stop, step forward a frame, and go to the last frame, with the <kbd>Home</kbd>, <kbd>Left</kbd>, <kbd>Space</kbd>, <kbd>Right</kbd>, and <kbd>End</kbd> keys by default (K3). Playing from the last frame starts from the first, and a loop toggle starts playback over at the end. Each shot's audio (AU7) plays with its take's frames, from the take's first frame, and is cut off where the take ends so it never plays over the next shot. A toggle mutes it. Frames are decoded ahead of the one playing. Playback waits up to a second for the first frames, then keeps to the clock, skipping frames not decoded in time so the picture stays with the sound. While stopped, the frame shown is decoded from its high resolution preview. Picking something else to export goes back to its first frame.

- **EX12** — A filmstrip under the preview shows what is exported in order: each take as wide as it plays, filled with thumbnails of its frames and numbered with its shot, the waveform of the audio under it, and a playhead at the frame shown. Clicking or dragging along it moves the playhead. Shots left out because they have no chosen take (EX7) are narrow hatched gaps where they would play, never more than half the strip, and the shots named beside the preview are links. Clicking either shows that shot on the Direct tab, where its take can be chosen (DT6).

- **EX13** — Beside the frame count and duration (EX7), the tab shows how much room the export takes, worked out in the background: to the byte for the original files, counting every held frame, and for JPEG or PNG, about how much from a few frames made as the export makes them. Under the destination it shows the space free on the disk the folder is, or would be, made on. An export of original files that cannot fit is not started, so one waits to be started until its size is known. One written as JPEG or PNG that may not fit can be started, with a warning.

- **EX14** — The Export tab shows the chosen take (DT6) of each shot in what is selected for export (EX2), and each can be changed there to another of the shot's takes or to none. Shots without a chosen take are marked. Each shot's name shows it on the Direct tab. With a single take selected, a button marks it as its shot's chosen take, or clears it if it is; the same is in a menu on each take in the list of what can be exported (EX7). What is exported, its preview (EX11), and its filmstrip (EX12) follow the change at once.
