# Security Policy

## Reporting a Vulnerability

Please do not report security vulnerabilities through public GitHub issues, discussions, or Help > Report a Bug in the program.

Report them privately through GitHub instead:

1. Go to the [Security tab](https://github.com/AquaMorph/Brick/security) of the repository.
2. Choose **Report a vulnerability**.
3. Fill in the form.

Include as much of the following as you can:

- The version of Brick (shown in Help > About) and your operating system.
- The kind of issue, such as a crash or memory corruption from a crafted file, a path that escapes the project folder, or a leaked credential.
- Steps to reproduce it, and any file that sets it off (a project, a script, an image, or a sound).
- What an attacker could do with it.

You should hear back within a week. Once the report is confirmed, a fix is worked on privately and released as soon as it is ready. You will be credited in the advisory unless you would rather not be.

## Supported Versions

Brick is released continuously with calendar versions such as `2026.11.0`. Only the [latest release](https://github.com/AquaMorph/Brick/releases/latest) gets security fixes. Please update before reporting, and check whether the issue is still on the `main` branch if you can.

## Scope

Brick runs on the user's own computer and opens files and talks to devices on their behalf. These are the places where it handles input it cannot trust, and reports about them are most welcome:

- **Project folders.** Opening a project someone else made, including its frames, exposure sheet, and caches.
- **Imported files.** Film scripts (Fountain, Final Draft, Fade In, PDF, Word, OpenDocument, RTF, HTML, and others), camera RAW and JPEG images, and audio.
- **Home Assistant.** The connection to the server set up in Settings, and the handling of its access token and its responses.
- **Lighting hardware.** DMX devices reached over a serial port.
- **Installing.** The release packages, the `SHA256SUMS` file, and the macOS `install.sh` script.
- **The build and release workflows** in `.github/`.

The following are out of scope:

- **Canon's EDSDK.** It is closed source and bundled as Canon ships it. Report flaws in it to Canon. Flaws in how Brick calls it are in scope.
- **Third-party dependencies.** Report these upstream. If Brick uses a dependency in a way that makes a known flaw reachable, that is in scope.
- **Anyone with access to the user's account.** Settings, including the Home Assistant token, are stored in the user's own configuration folder. Someone who can already read or write that folder is not crossing a security boundary.
- **Gatekeeper warnings on macOS.** Brick is signed ad hoc and not notarized, as the README explains.
- **The website.** Unless the issue lets someone change what visitors download.

## Hardening

For context on what Brick already does:

- The program, the image and script readers, and the simulated camera forbid `unsafe` code. Only the crates that wrap system and vendor APIs use it: the camera backends (AVFoundation, Media Foundation, V4L2, and the EDSDK), `brick-awake`, and `brick-folder-icon`. Each `unsafe` block there must document why it is sound.
- Every script importer and the readers for projects, RAW images, and caches are fuzzed in CI.
- Release packages are built in GitHub Actions from a tagged commit and published with SHA-256 checksums, which `install.sh` checks before installing. Every file of a release has signed build provenance, which `gh attestation verify` checks, and `install.sh` too when the GitHub CLI is signed in. Releases are immutable once published.
- Each release has a CycloneDX bill of materials for each platform, and the program embeds the list of crates it was built from, so `cargo audit bin` can check an installed copy.
- The workflows pin every action to a commit and every downloaded tool to a checksum, keep tokens out of the build, and are checked with actionlint, zizmor, and OpenSSF Scorecard.
- Dependabot watches dependencies, and secret scanning with push protection is turned on for the repository.
