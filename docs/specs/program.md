# Program

- **R1** — Program will run natively on Linux, macOS, and Windows. The supported Linux package formats are deb, rpm, AppImage, and Flatpak. Windows is distributed as an MSI installer and macOS as a DMG containing an app bundle.

- **R2** — Program will support capturing images from both webcams and DSLRs.

- **R3** — Program must never delete captured images without explicit input from the user.

- **R4** — Program must be written in safe Rust. The only exception is foreign function interface code needed to talk to camera SDKs and platform camera APIs, to the file manager for the icon of project folders (P17), to the operating system to keep the computer awake (F25), and to Bluetooth for controller pads (CL5). That code must live in its own crate, expose a safe API, and document the invariants each `unsafe` block relies on.

- **R5** — The program is open source with the MIT license. The license covers the code, not the Brick name or its branding (`docs/branding.md`), which are trademarks (`TRADEMARKS.md`).

- **R6** — No GPL/LGPL/AGPL code, not even reading it: `cargo xtask licenses --check`

- **R7** — The program must never export video footage. Exported footage will be frames only.

- **R8** — All project data must be self contained in the project save directory.

- **R9** — By default the program opens the last project that was opened, unless that project was closed with Close Project (F8) before the program was closed, or Settings says to start at the project picker (F33); then it shows the project picker (P2). If that project no longer exists or cannot be opened, the program shows the project picker (P2) with an error explaining why.

- **R10** — DSLR support for Canon is done with the EDSDK. The source code for which must not be included in this project. Documentation about how do take a download from Canon and install it into the build should be provided.

- **R11** — The program must build and run without the EDSDK installed. In that case DSLR support is compiled out and only webcams are available.

- **R12** — The program collects no telemetry and makes no network connections, except to the lights the user sets up: the Home Assistant server set up in Settings (F31, LT4) and the project's Art-Net and sACN devices (LT18).

- **R13** — A crash or power loss must never lose a frame that was shown as captured, and must never leave a project in a state the program cannot open.

- **R14** — The program must launch in under 100 ms, from when it is started to its first frame on screen. To do so it starts only the graphics API quickest to start on its platform (OpenGL on Linux, Direct3D 12 on Windows, Metal on macOS), trying the others only when that one cannot draw its window, and its window's icon (U7) is drawn when it is built rather than each time it starts.

- **R15** — Once a camera has given the program a capture's image, the capture must be ready in under 100 ms: its final image and its high and low resolution previews (P14), ready to be written. This holds for the largest pictures of the cameras the program supports: Canon's 50 megapixel RAW files and JPEGs, and 4K webcams, a single frame or 16 frames averaged (C11). To do so a camera's JPEG is shrunk to the high resolution preview as it is decoded, at a half, a quarter, or an eighth of its size where that is still at least as large, its picture data read on every core even where the camera put no restart markers in it, and the preview is made with a quarter of the chroma (4:2:0), as photos are kept. A webcam's frames are averaged as they come, each motion JPEG frame added as the luma and chroma it holds, and the average keeps the chroma the webcam kept. The low resolution preview is made while the camera takes the picture, and the memory a large picture takes is kept for the next one, which the operating system would otherwise have to clear first.
