# Export

- **EX1** — Export writes a numbered image sequence (for example `frame_00001.jpg`) to a directory chosen by the user outside the project.
- **EX2** — Export can be run for a single take, a shot, a scene, or the whole film. For shots, scenes, and the film, the chosen take of each shot is used (DT6).
- **EX3** — Held frames are written as separate files so the sequence plays correctly at the project frame rate in other software.
- **EX4** — The output format is either the original captured files unchanged or JPEG/PNG at a user selected resolution. The original files are the final images (P14), RAW files or JPEGs, each keeping its extension (`frame_00001.cr3`).
- **EX5** — Export never changes anything in the project.
- **EX6** — Export writes a small text file with the sequence describing the project frame rate and frame count.
- **EX7** — The Export tab lists the whole film, its scenes, its shots, and their takes. Selecting one chooses what is exported (EX2). The tab shows how many frames will be written and their duration at the project frame rate, and names the shots left out because they have no chosen take.
- **EX8** — The destination must be outside the project directory and must be empty (hidden files aside) or not exist yet, so an export never mixes with an earlier one or overwrites other files.
- **EX9** — Exporting runs in the background with a progress bar and can be canceled. A canceled or failed export removes the files it wrote, leaving the destination as it was.
- **EX10** — Frames written as JPEG or PNG are made from their final image (P14): a JPEG as it is, and a RAW file developed the way the camera would, with the settings it was taken with, by Canon's EDSDK for RAW Develop when Brick is built with it (B2). Each RAW file is developed by a separate short lived copy of the program, so a file that crashes Canon's RAW engine never stops Brick or the export. Otherwise a RAW file is written from the full size JPEG it holds, which the program reads itself without decoding RAW data, so no other RAW decoder is needed (R6); it is more compressed than the camera's own JPEGs. A RAW file that can be neither developed nor read is written from its high resolution preview. They are turned upright according to the camera's orientation tag and scaled down to the chosen height keeping their aspect ratio. They are never scaled up.
