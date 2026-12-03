# Development Environment

This guide sets up a machine to build, run, and test Brick on Linux, Windows, or macOS. Brick builds and runs without a camera or the Canon EDSDK, so the only hard requirement is a Rust toolchain.

## Toolchain

Install Rust with [rustup](https://rustup.rs). A distribution's packaged `rustc` can build Brick, but rustup is needed to install the extra toolchain and targets the checks below use.

```sh
rustup toolchain install stable --component rustfmt --component clippy
```

The minimum supported Rust version is the `rust-version` in the workspace `Cargo.toml` (currently 1.95). CI checks it still builds, so install it too:

```sh
rustup toolchain install 1.95
```

Install the standard libraries for the other platforms so `cargo xtask cross` can lint them (B3). Only the libraries are needed, not a linker or SDK, because linting does not link:

```sh
rustup target add x86_64-unknown-linux-gnu x86_64-pc-windows-msvc aarch64-apple-darwin
```

### Platform requirements

**Linux.** A C and C++ toolchain (`gcc` and `g++`, or `clang`) for crates with build scripts; OpenH264, which reads reference videos (AU4), is built from source. The audio of a shot plays through the PulseAudio protocol, which PipeWire also serves, so a sound server must be running to hear it (AU8). The program loads these libraries while it runs, and any desktop already has them: `libxkbcommon`, plus `libwayland-client` on Wayland or `libX11`, `libX11-xcb`, `libXcursor`, `libXi`, `libXrandr`, and `libxkbcommon-x11` on X11. File dialogs go through the XDG desktop portal, so `xdg-desktop-portal` and a backend for your desktop must be running. To use webcams your user needs access to `/dev/video*`, usually by being in the `video` group.

**Windows.** The Visual Studio Build Tools with the "Desktop development with C++" workload, which rustup offers to install. The program links the C runtime statically (B7).

**macOS.** The Xcode Command Line Tools (`xcode-select --install`). The first time Brick opens a webcam, macOS asks for camera permission for the terminal it was started from.

## Getting the Code

```sh
git clone https://github.com/AquaMorph/Brick.git
cd Brick
```

## Building and Running

```sh
cargo run --package brick
```

Starts with the last opened project, or the project picker on first launch (R9, P2). A project folder can be given on the command line; it is opened, or a new project is created there if it does not hold one yet:

```sh
cargo run --package brick -- ~/stop-motion/test-project
```

Debug builds optimize dependencies (see `[profile.dev.package."*"]` in `Cargo.toml`) because decoding camera images is far too slow otherwise, so the first build takes a while.

### Without a Camera

Debug builds include a simulated camera (C9) that shows up in the camera list beside any real cameras, once for each of its scenes: a tabletop, a neon city, and a moon base, drawn in a surrealist style. It draws the scene with something moving in it and captures images. The tabletop and neon city act as a Canon DSLR, with Canon's values and names (JPEG size, shutter speed including Bulb, aperture, and ISO including Auto); the moon base acts as a webcam, with a webcam's resolutions, exposure time, gain, white balance, and focus. The settings change its exposure, color, and sharpness, so every camera path can be developed and tested without hardware. It is compiled out of release builds.

### Canon DSLRs

DSLR support needs the Canon EDSDK, which cannot be part of the repository (R10). Without it Brick builds with webcam support only (R11). To install it, follow [edsdk.md](edsdk.md): put the downloaded archives in the repository root and run `cargo xtask edsdk`. The next build links it. Never commit the SDK or its archives; both are ignored by git.

## Workspace Layout

| Path | Contents |
| --- | --- |
| `crates/brick` | The program: UI, projects, and the camera abstraction (`src/camera/`). No `unsafe` code is allowed here (R4). |
| `crates/brick-v4l2` | Safe wrapper around V4L2 for Linux webcams. |
| `crates/brick-avfoundation` | Safe wrapper around AVFoundation for macOS webcams and reference videos. |
| `crates/brick-mediafoundation` | Safe wrapper around Media Foundation for Windows webcams and reference videos. |
| `crates/brick-edsdk` | Safe wrapper around the Canon EDSDK, built empty when the SDK is not installed. |
| `crates/brick-script` | Reading film scripts (DT10), apart from the program so it can be fuzzed (`fuzz/`, B12). |
| `crates/brick/locales` | Translation files (L2). All user visible text lives here, never in code (L1). |
| `xtask` | Development tasks, run with `cargo xtask <task>` (B1). |
| `docs` | The specification (`specs/`, one file per area), commit conventions, and EDSDK setup. |

The FFI crates are the only place `unsafe` code may live (R4), and every `unsafe` block must document why it is sound (`clippy::undocumented_unsafe_blocks`).

## Development Tasks

Run `cargo xtask` with no arguments to list them.

| Task | Purpose |
| --- | --- |
| `cargo xtask licenses --check` | Fails if a dependency is only available under GPL, LGPL, or AGPL (R6), or if the component list in About Brick is out of date. Run `cargo xtask licenses` to regenerate it after changing dependencies. |
| `cargo xtask cross` | Lints the workspace for the other platforms in debug and release. |
| `cargo xtask edsdk [ZIP...]` | Installs the Canon EDSDK ([edsdk.md](edsdk.md)). |
| `cargo xtask package [FORMAT...]` | Builds the installers for this platform into `dist/`. The tools each platform needs are listed in the [packaging guide](packaging.md). |
| `cargo xtask changelog` | Prints the release notes since the previous version tag (B10). |
| `cargo xtask fuzz [--seconds N] [TARGET...]` | Fuzzes the script importers, a target for each format (B12). See [Fuzzing](#fuzzing). |

## Checks

Run the same checks as CI (`.github/workflows/ci.yml`) before committing. Warnings are errors.

```sh
cargo fmt --all --check
RUSTFLAGS="-D warnings" cargo clippy --workspace --all-targets --locked
RUSTFLAGS="-D warnings" cargo test --workspace --locked
cargo xtask licenses --check
cargo xtask cross
```

If dependencies changed, also check the minimum supported Rust version:

```sh
cargo +1.95 check --workspace --all-targets --locked
```

`cargo xtask cross` matters because platform backends are compiled in or out with `#[cfg(target_os = ...)]`. Code used only from a backend for one platform becomes dead code on the others and fails their build, even though the host checks pass.

New behavior needs tests. Use the simulated camera to test camera paths. Tests that need a real Canon camera are opt in, see [edsdk.md](edsdk.md#building).

## Fuzzing

The script importers (DT10) read files made by other programs, so a malformed file must only fail the import, never panic (B12). Each format has a [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz) target in `crates/brick-script/fuzz/`, which needs a nightly toolchain:

```sh
rustup toolchain install nightly
cargo install cargo-fuzz
cargo xtask fuzz                         # every target, a minute each
cargo xtask fuzz --seconds 600 pdf docx  # longer, on some targets
```

Targets run side by side and log to `crates/brick-script/fuzz/logs/`. Inputs that reach new code are kept in `corpus/<target>/`, so later runs carry on from them, and start from the seed scripts in `seeds/<target>/`. The targets for zip based formats (`docx`, `odt`, `fadein`, `highland`, `celtx`) read the first byte of an input as a flag: even, the rest is the archive; odd, the rest is the file inside one, so the fuzzer reaches the XML as well as the archive. An input a target fails on is saved in `artifacts/<target>/`; reproduce it with `cargo +nightly fuzz run --fuzz-dir crates/brick-script/fuzz <target> <input>`, fix it, and add it as a test in `crates/brick-script/src/tests.rs`.

## Logs and Settings

Logs go to the operating system's standard log directory (B4): `~/Library/Logs/Brick` on macOS, and Brick's state or local data directory on Linux and Windows (for example `~/.local/state/brick/logs`). Help > Open Log Folder opens it. Application settings such as recent projects are kept in the operating system's config directory (P11). Delete them to see first launch again.

## Conventions

- Every feature has a numbered spec in [specs/](specs/README.md), in the file for its area. Write or update the spec with the change, and reference spec numbers in code comments where they explain why code exists.
- Commit messages follow [commits.md](commits.md).
- Do not read GPL, LGPL, or AGPL code for reference (R6).
- Brick is under active development. Remove obsolete settings and formats rather than adding compatibility code for them.
