# Canon EDSDK

Brick talks to Canon DSLRs through Canon's EOS Digital SDK (EDSDK) (R10, C3). The SDK belongs to Canon and is not part of this repository. Brick builds and runs without it; DSLR support is compiled out and only webcams are available (R11). Released packages are built with it (B9), from a private repository that CI uses (see [Continuous integration](#continuous-integration)).

## Download

1. Register with the Canon developer program for your region (for example the Canon USA Developer Community at <https://developercommunity.usa.canon.com>) and request access to the EDSDK.
2. Download the EDSDK archive for each platform you build for. Each platform is a separate zip:
   - `EDSDK_v<version>_Linux.zip`
   - `EDSDK_v<version>_Windows.zip`
   - `EDSDK_v<version>_Macintosh.zip`

### EDSDK for RAW Develop

Canon also offers the EDSDK for RAW Develop for Windows and macOS (`EDSDK_v<version>_Raw_Win.zip` and `EDSDK_v<version>_Raw_Mac.zip`). It controls cameras exactly as the EDSDK does, and it can also develop RAW files with Canon's own RAW engine. Brick uses that when exporting RAW frames as JPEG or PNG, so they come out as the camera would make them (EX10). Without it, those frames are written from the full size JPEG inside each RAW file, which is more compressed than the camera's own JPEGs. There is no Linux version.

Install it like the EDSDK. When the downloads of both are in the repository root, the RAW Develop one is installed. It is much larger: about 280 MB on macOS, because it carries the RAW engine, and it is bundled into packages built with it (B5, B7). Developing a 30 megapixel RAW file takes about three seconds.

## Install

Put the archives in the root of the repository and run:

```sh
cargo xtask edsdk
```

Archives somewhere else can be passed directly:

```sh
cargo xtask edsdk ~/Downloads/EDSDK_v13.20.21_Linux.zip
```

The task detects which platform each archive is for and unpacks only the headers and libraries into `edsdk/`. Running it again replaces the installed SDK for that platform, which is how to upgrade. The archives themselves are left alone.

After installing, the next `cargo build` finds the SDK and builds with Canon DSLR support.

Unpacking the macOS SDK needs `hdiutil` on macOS, or [7-Zip](https://www.7-zip.org) (`7z` on the `PATH`) on Linux and Windows, because Canon ships it as a disk image.

Both `edsdk/` and the `EDSDK*.zip` downloads are ignored by git (B2). Never commit them.

## Updating the website

After upgrading, install Poppler for its `pdftotext` command (for example, `brew install poppler` or `sudo apt install poppler-utils`). With the downloads in the repository root, run:

```sh
cargo xtask cameras
```

The task reads section 1.3 of `EDSDK_API_EN.pdf` directly from the downloads. If the references differ or the archive is elsewhere, select one with `cargo xtask cameras ~/Downloads/EDSDK_v13.20.21_Linux.zip`. Review and commit `website/data/cameras.json`, which includes the reference version, date, model aliases, remote capture exceptions, and firmware requirements. Building the website from that file requires neither Poppler nor the SDK.

## Layout

Directory names match Cargo's `target_os` and `target_arch` values, so a build script finds the SDK for the target it builds at `edsdk/<target_os>/`, with libraries under `<target_arch>/`:

```
edsdk/
├── readme.txt                 Canon's notice, see Distribution
├── linux/
│   ├── VERSION
│   ├── include/               EDSDK.h, EDSDKErrors.h, EDSDKTypes.h
│   ├── x86_64/libEDSDK.so
│   ├── aarch64/libEDSDK.so
│   └── arm/libEDSDK.so
├── windows/
│   ├── VERSION
│   ├── include/
│   ├── x86_64/                EDSDK.dll, EdsImage.dll, EDSDK.lib, and the
│   │                          RAW engine's folders for RAW Develop
│   └── x86/                   EDSDK.dll, EdsImage.dll, EDSDK.lib
└── macos/
    ├── VERSION
    ├── include/
    └── EDSDK.framework/       universal (x86_64 and arm64)
```

Headers are kept per platform because Canon's copies differ slightly between platforms.

## Building

`crates/brick-edsdk/build.rs` looks for the SDK for the target it builds in `edsdk/<target_os>/`. When the SDK is there it is linked and Canon cameras show up in the camera list; when it is not, Brick builds without DSLR support (R11). To build somewhere else's copy, set `BRICK_EDSDK_DIR` to a directory laid out like `edsdk/<target_os>/`. Pointing it at a directory that does not exist builds without the SDK, which is how to check that build on a machine that has it.

A build made without the SDK only looks for it again once `crates/brick-edsdk/build.rs` changes, which `cargo xtask edsdk` sees to after installing it. A build can also be left without it by another checkout of the repository sharing the target directory, whose build script looked for the SDK where it was not installed. `cargo test -p brick-edsdk` fails when the SDK is installed but the build was made without it; `touch crates/brick-edsdk/build.rs` makes the next build look for it again.

Development builds find the SDK where it was installed: on macOS and Linux the program's library search path (rpath) points at `edsdk/<target_os>/`, and on Windows the SDK's DLLs are copied next to the program in `target/<profile>/` and to a folder Cargo puts on the `PATH` of the tests and programs it runs. Packages must ship the SDK libraries beside the program instead. `cargo xtask package` does this on macOS by copying `EDSDK.framework` into the app bundle and pointing the program at it (B5), and on Linux by installing `libEDSDK.so` in `usr/lib/brick/` and building the program with the rpath `$ORIGIN/../lib/brick`, which `BRICK_EDSDK_RPATH` sets (B6). On Windows the installer puts the SDK's DLLs beside `brick.exe` (B7).

All SDK calls are made on one thread started by `brick-edsdk`, because the SDK is not safe to call from several threads and only delivers camera events to the thread that asks for them.

To check the SDK against a real camera, plug in a Canon camera, turn it on, and run:

```sh
BRICK_EDSDK_CAMERA_TEST=1 cargo test -p brick-edsdk --test camera
```

It reads the camera's settings, streams live view, and takes a picture, and fails on a build made without the SDK. Set `BRICK_EDSDK_TEST_OUT` to a directory to keep the captured files. cargo-nextest lists it as an ignored test (B29), so with nextest run it as one: `BRICK_EDSDK_CAMERA_TEST=1 cargo nextest run -p brick-edsdk --test camera --run-ignored only`.

## Continuous integration

CI (B3) installs the SDK from the private repository `AquaMorph/Brick-Restricted`, which holds Canon's downloads in Git LFS. The `.github/actions/canon-sdk` action checks it out with the read only token in the `EDSDK_TOKEN` secret, picks the download for the runner's platform (`EDSDK_v*_Linux.zip`, `EDSDK_v*_Raw_Win.zip`, or `EDSDK_v*_Raw_Mac.zip`), and runs `cargo xtask edsdk` on it. The download is cached under its Git LFS object id, so Git LFS bandwidth is only spent when it changes.

Each platform is tested with the SDK; the tests without it are off unless the repository variable `TEST_WITHOUT_EDSDK` is `true`. The packages are built with it on pushes and releases, which fail without it, and without it in pull requests from forks, where secrets are not available.

To set up the token:

1. On GitHub, open Settings → Developer settings → Personal access tokens → Fine-grained tokens and generate a new token. Give it the resource owner `AquaMorph`, access to only the `AquaMorph/Brick-Restricted` repository, and the repository permission Contents: Read-only. Nothing else is needed.
2. In `AquaMorph/Brick`, add the token as the Actions secret `EDSDK_TOKEN`, and as a Dependabot secret of the same name so Dependabot's pull requests build with it too.
3. Before the token expires, generate a new one and replace both secrets. Pushes and releases fail once it has expired.

To upgrade the SDK, replace the download in `AquaMorph/Brick-Restricted` with the new one, keeping one download per platform. The next CI run picks it up.

## Distribution

The EDSDK includes code from the Independent JPEG Group. Packages that ship the EDSDK libraries must state that "this software is based in part on the work of the Independent JPEG Group", as described in `edsdk/readme.txt`.
