---
title: Download Brick
description: Brick is free for Linux, macOS, and Windows. Every download supports Canon DSLRs and webcams.
---

The installers on this page come from Brick's [latest release on GitHub](https://github.com/AquaMorph/Brick/releases/latest). Each release also has a `SHA256SUMS` file to check them against.

## macOS {#macos}

The quickest way to install Brick on a Mac is this command in Terminal. It downloads the disk image for your Mac, checks it, and copies Brick into your Applications folder, replacing an older version:

{{< copy >}}
```sh
curl -fsSL https://github.com/AquaMorph/Brick/releases/latest/download/install.sh | sh
```
{{< /copy >}}

Run it again whenever you want to update.

To install from the disk image instead, open it and drag **Brick** into **Applications**. Brick isn't notarized by Apple, so macOS blocks it the first time it opens:

1. Open Brick, and choose **Done** when macOS says it can't check it.
2. Open **System Settings → Privacy & Security**.
3. Choose **Open Anyway** beside the message about Brick.

The first time Brick opens a webcam, macOS asks whether it may use the camera.

## Windows {#windows}

Run the `.msi` installer. It installs Brick for everyone on the computer in `Program Files\Brick`, with a Start menu shortcut, and replaces an older version. The installer isn't signed, so Windows SmartScreen asks before it runs: choose **More info**, then **Run anyway**.

Uninstalling Brick removes only the files it installed. Your projects are never touched.

## Linux {#linux}

Pick the package for your distribution:

| Package | Install it with |
|---|---|
| Debian, Ubuntu, and Linux Mint | `sudo apt install ./brick_*.deb` |
| Fedora and openSUSE | `sudo dnf install ./brick-*.rpm` |
| Any distribution, with Flatpak | `flatpak install Brick-*.flatpak` |
| Any distribution, without installing | `chmod +x Brick-*.AppImage`, then run it |

The Flatpak runs on the Freedesktop runtime, which Flatpak fetches from Flathub if you don't have it yet.

To use a webcam, your user needs access to `/dev/video*`, usually by being in the `video` group:

{{< copy >}}
```sh
sudo usermod -aG video "$USER"
```
{{< /copy >}}

Log out and back in for it to take effect. A shot's audio plays through PulseAudio or PipeWire, which every desktop runs.

## Canon DSLRs

Every download includes Canon DSLR support, through Canon's EDSDK. Connect the camera with USB, turn it on, and pick it from the camera list. See [Cameras](../docs/cameras/) for the cameras Brick controls and how.

## Building from source

Brick is written in Rust and builds with `cargo`. The [development guide](https://github.com/AquaMorph/Brick/blob/rust/docs/development.md) sets up a machine to build and run it.
