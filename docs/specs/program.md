# Program

- **R1** — Program will run natively on Linux, macOS, and Windows. The supported Linux package formats are deb, rpm, AppImage, and Flatpak. Windows is distributed as an MSI installer and macOS as a DMG containing an app bundle.
- **R2** — Program will support capturing images from both webcams and DSLRs.
- **R3** — Program must never delete captured images without explicit input from the user.
- **R4** — Program must be written in safe Rust. The only exception is foreign function interface code needed to talk to camera SDKs and platform camera APIs. That code must live in its own crate, expose a safe API, and document the invariants each `unsafe` block relies on.
- **R5** — The program is open source with the MIT license.
- **R6** — No GPL/LGPL/AGPL code, not even reading it: `cargo xtask licenses --check`
- **R7** — The program must never export video footage. Exported footage will be frames only.
- **R8** — All project data must be self contained in the project save directory.
- **R9** — When the program is opened by default it will open the last project that was opened, unless that project was closed with Close Project (F8) before the program was closed; then it shows the project picker (P2). If that project no longer exists or cannot be opened, the program shows the project picker (P2) with an error explaining why.
- **R10** — DSLR support for Canon is done with the EDSDK. The source code for which must not be included in this project. Documentation about how do take a download from Canon and install it into the build should be provided.
- **R11** — The program must build and run without the EDSDK installed. In that case DSLR support is compiled out and only webcams are available.
- **R12** — The program collects no telemetry and makes no network connections, except to the lights the user sets up: the Home Assistant server and the Art-Net or sACN DMX output picked in Settings (F31, LT3, LT4).
- **R13** — A crash or power loss must never lose a frame that was shown as captured, and must never leave a project in a state the program cannot open.
- **R14** — The program must launch in under 100 ms, from when it is started to its first frame on screen. To do so it starts only the graphics API quickest to start on its platform (OpenGL on Linux, Direct3D 12 on Windows, Metal on macOS), trying the others only when that one cannot draw its window, and its window's icon (U7) is drawn when it is built rather than each time it starts.
