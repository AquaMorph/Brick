# Development Environment

This guide sets up a machine to build, run, and test Brick on Linux, Windows, or macOS. Brick builds and runs without a camera or the Canon EDSDK, so the only hard requirement is a Rust toolchain.

## Toolchain

Install Rust with [rustup](https://rustup.rs). Brick is built with the Rust release pinned in `rust-toolchain.toml` (B23), which rustup installs, with rustfmt and clippy, the first time cargo runs in the repository. A distribution's packaged `rustc` can build Brick, but rustup is needed to pick up the pinned release and install the extra toolchain and targets the checks below use.

The minimum supported Rust version is the `rust-version` in the workspace `Cargo.toml` (currently 1.95). CI checks it still builds, so install it too:

```sh
rustup toolchain install 1.95
```

Install the standard libraries for the other platforms so `cargo xtask cross` can lint them (B3). Run it in the repository, so they are added to the pinned release. Only the libraries are needed, not a linker or SDK, because linting does not link:

```sh
rustup target add x86_64-unknown-linux-gnu x86_64-pc-windows-msvc aarch64-apple-darwin
```

### Platform requirements

**Linux.** A C and C++ toolchain (`gcc` and `g++`, or `clang`) for crates with build scripts; OpenH264, which reads reference videos (AU4), is built from source. The audio of a shot plays through the PulseAudio protocol, which PipeWire also serves, so a sound server must be running to hear it (AU8). The program loads these libraries while it runs, and any desktop already has them: `libxkbcommon`, plus `libwayland-client` on Wayland or `libX11`, `libX11-xcb`, `libXcursor`, `libXi`, `libXrandr`, and `libxkbcommon-x11` on X11. File dialogs go through the XDG desktop portal, so `xdg-desktop-portal` and a backend for your desktop must be running. To use webcams your user needs access to `/dev/video*`, usually by being in the `video` group.

**Windows.** The Visual Studio Build Tools with the "Desktop development with C++" workload, which rustup offers to install. The program links the C runtime statically (B7).

**macOS.** The Xcode Command Line Tools (`xcode-select --install`). The first time Brick opens a webcam, macOS asks for camera permission for the terminal it was started from.

## Getting the Code

Brick's sound effects (C17) are kept in [Git LFS](https://git-lfs.com) (B19), so install it before cloning, for example with `brew install git-lfs`, `apt install git-lfs`, or `winget install GitHub.GitLFS`, and turn it on once for your user:

```sh
git lfs install
```

A clone made without it holds small pointer files in place of the sounds; `git lfs pull` fetches them.

```sh
git clone https://github.com/AquaMorph/Brick.git
cd Brick
```

## Building and Running

```sh
cargo run --package brick
```

Starts with the last opened project, or the project picker on first launch or when that project was closed with Close Project (R9, P2). A project folder can be given on the command line; it is opened, or a new project is created there if it does not hold one yet:

```sh
cargo run --package brick -- ~/stop-motion/test-project
```

Debug builds optimize the dependencies that decode and encode pictures, sound, and video (see `[profile.dev.package]` in `Cargo.toml`) because they are far too slow otherwise. The rest are left unoptimized so the first build stays short; a dependency added for pixel or sample work goes on that list too.

### Without a Camera

Debug builds include a simulated camera (C9) beside any real cameras, so every camera path can be developed and tested without hardware.

### Without a Motion Control Rig

On Linux and macOS, debug builds can add a virtual rig (MC13), so the MOCO tab can be developed and tested without a controller. Build the firmware's simulator once, and again whenever the firmware changes:

```sh
cargo xtask simulator
```

Then click Add Virtual Rig in the MOCO tab's Controllers dialog, and pick its motors from Add Axis.

### Canon DSLRs

DSLR support needs the Canon EDSDK, which cannot be part of the repository (R10). Without it Brick builds with webcam support only (R11). To install it, follow [edsdk.md](edsdk.md): put the downloaded archives in the repository root and run `cargo xtask edsdk`. The next build links it. Never commit the SDK or its archives; both are ignored by git.

## Crates

The program is the `brick` crate in `crates/brick`: the window and every tab, drawn with egui. The themes and the controls the tabs share are in `brick-ui`, the only other crate that depends on egui. What does not draw lives in crates of its own beside them, which never depend on egui or on `brick`:

- `brick-project`: projects on disk, from the project down to its frames, X-sheets, drawings, lighting, and motion control.
- `brick-camera`: what every camera has in common: settings, captures, finding the ones connected and keeping one open on a worker thread, and reading Canon RAW files.
- `brick-camera-backends`: the cameras themselves: Canon DSLRs, webcams on each platform, and the simulated camera.
- `brick-audio`: decoding, mixing, and playing sound.
- `brick-lighting`: sending looks to DMX fixtures and Home Assistant lights.
- `brick-moco`: the serial protocol of Brick MOCO controllers, planning their moves, and moving the rig to where a shot keys it.
- `brick-pad-link`: the messages between the program and a controller pad with Brick's firmware (CL1), and looking for and talking to one over a cable, 2.4 GHz, and Bluetooth.
- `brick-reference`: reading reference videos into a picture for each frame, and keeping them in the cache.
- `brick-media`: the sounds and reference video of the shot open: importing, reading, mixing, and playing them. Also the sound effects of capturing and removing frames.
- `brick-track`: following a point of the picture from one frame to the next, and drawings through a take and live view.
- `brick-edit`: removing, holding, moving, and replacing a take's frames, where the next capture goes, and undoing all of it.
- `brick-export`: writing frames out as an image sequence, and developing RAW files for it.
- `brick-icon`: the icon, and Buddy animated pose to pose, drawn without a renderer. The build script and `xtask` draw the icon with it too.
- `brick-background`: worker pools, and captures having the cores first (R15).
- `brick-awake`: keeping the computer awake while a project is open, on each platform.
- `brick-folder-icon`: the icon of project folders, drawn on the system's own folder art and set in its file manager (P17).
- `brick-log`: the log, crash reports, and Brick's own folders for them and its settings.
- `brick-i18n`: the text shown to the user, and the `t!` macro that looks it up.
- `brick-image`: capture pictures, made fast enough to be ready in time (R15), what the scopes and the flicker test measure of a picture, and the difference between two.
- `brick-script` and `brick-simulated`: reading film scripts and building the scene list from them, and the simulated camera's pictures.
- `brick-edsdk`, `brick-avfoundation`, `brick-mediafoundation`, and `brick-v4l2`: safe wrappers around system and vendor APIs.

`vendor/egui-winit` is the published crate with one hook added, so the numpad can be told from the number row (K7). Its [BRICK.md](../vendor/egui-winit/BRICK.md) says what changed and how to update it.

A change to a tab recompiles only `brick`, and each crate's tests build without the window.

## Development Tasks

Development tasks run through `cargo xtask` (B1). Run it with no arguments to list them.

## Checks

`cargo xtask check` runs the checks CI runs (B15). CI runs the tests with [cargo-nextest](https://nexte.st) (B29), and so does `cargo xtask check` when it is installed: `cargo install cargo-nextest --locked`, or `brew install cargo-nextest`. It checks the dependencies too when [cargo-deny](https://github.com/EmbarkStudios/cargo-deny) is installed (B25), the workflows when [actionlint](https://github.com/rhysd/actionlint) and [zizmor](https://docs.zizmor.sh) are installed (B24), for example with `brew install cargo-deny actionlint zizmor`, and the MOCO firmware when PlatformIO is (MF17). Tests that need a real Canon camera are opt in, see [edsdk.md](edsdk.md#building).

## MOCO Firmware

The firmware for do-it-yourself motion control rigs is in `firmware/brick-moco` (MF1): C++ for Arduino and Teensy boards, built with [PlatformIO](https://platformio.org) rather than cargo. Its [README](../firmware/brick-moco/README.md) says how to install PlatformIO, build and upload the firmware, and run its tests and a simulator without a board. `cargo xtask firmware` builds it for every board and runs its tests, as its workflow does in CI (MF17).

Firmware that makes a number pad a controller for Brick (K9) is in `firmware/controllers`, a folder for each pad. The [Keychron V0 Ultra 8K's](../firmware/controllers/keychron-v0-ultra/README.md) is a keymap and lights for Keychron's fork of ZMK, which its `build.sh` fetches and builds, in a container or on a Mac with Apple silicon without one. It sends the keys Brick keeps for firmware (K10), which `firmware/keys` names for ZMK and QMK. A new command needs a key in `crates/brick/src/firmware_keys.rs` and in both headers there. The pad and the program talk to each other (CL1): `src/brick_link.c` there is the pad's side and `crates/brick-pad-link` the program's. A change to the keymap needs one to its drawing on the website, in `website/data/pads/`.

## Fuzzing

The script importers (DT10) read files made by other programs, and the program reads its project files, which a crash or a hand edit may leave in any state, Canon RAW files, and its reference video cache, so a malformed file must only fail to read, never panic (B12). Each script format has a [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz) target in `crates/brick-script/fuzz/`, and the program's readers and the X-sheet's edits have theirs in `crates/brick/fuzz/`, which use the crates that hold them rather than the whole program. They need a nightly toolchain:

```sh
rustup toolchain install nightly
cargo install cargo-fuzz
cargo xtask fuzz                         # every target, a minute each
cargo xtask fuzz --seconds 600 pdf docx  # longer, on some targets
cargo xtask fuzz project xsheet          # the program's own
```

CI builds them with the nightly of the latest Monday, such as `nightly-2026-12-14`, so its build cache lasts the week (B12); to fuzz with the same one, install it and name it in `BRICK_FUZZ_TOOLCHAIN`, as in `BRICK_FUZZ_TOOLCHAIN=nightly-2026-12-14 cargo xtask fuzz`.

An input a target fails on is saved in `artifacts/<target>/` beside its fuzz targets; reproduce it with `cargo +nightly fuzz run --fuzz-dir crates/brick-script/fuzz <target> <input>`, or for the program's targets `cargo +nightly fuzz run -a --fuzz-dir crates/brick/fuzz <target> <input>`, fix it, and add it as a test beside the code it found. Words worth trying in text formats, such as the largest numbers and the keys of the project files, go in `dicts/<target>.dict`.

## Benchmarks

The work that must make a capture ready in time (R15) has benchmarks in `crates/brick-image/benches` that count the instructions it takes (B31). They run on Linux under [Valgrind](https://valgrind.org), with the `gungraun-runner` of the same version as the `gungraun` crate in `Cargo.lock`, and each run is compared with the one before:

```sh
cargo install gungraun-runner --version <version> --locked
cargo bench -p brick-image --bench capture
```

CI compares each change with the commit it is made on and fails the performance workflow when a count grows by more than 5%.

## Coverage

```sh
rustup component add llvm-tools
cargo install cargo-llvm-cov --locked
cargo llvm-cov nextest --workspace --open
```

measures which lines the tests run and opens the report (B33). CI puts each crate's share in the coverage workflow's summary for each push to `main`; `gh workflow run coverage.yml --ref <branch>` does it for a branch.

## Screenshots

`cargo xtask screenshots` draws the website's screenshots (B22). For each change to the program, CI draws them from the commit it is made on and from the change, and the screenshots workflow's summary says which changed, with each in its artifact as it was, as it is, and with the changed pixels in red (B32). `cargo xtask screenshots --compare BEFORE AFTER OUT` does the same for two folders drawn on one machine.

## Self-Test

`brick --self-test REPORT` checks, without a window, that the program can start: its libraries load, the EDSDK starts when it was built with it, its sound effects decode, and it can create a project and open it again. It writes a line for each check to REPORT and exits with 0 when all passed (B30). CI runs it in every package it builds, as installed.

## Logs and Settings

Logs go to the operating system's standard log directory (B4): `~/Library/Logs/Brick` on macOS, and Brick's state or local data directory on Linux and Windows (for example `~/.local/state/brick/logs`). Help > Open Log Folder opens it. Application settings such as recent projects are kept in the operating system's config directory (P11). Delete them to see first launch again.

## Conventions

Commit messages follow B11, which the `commit-msg` hook checks.
