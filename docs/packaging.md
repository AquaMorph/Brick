# Packaging

```sh
cargo xtask package
```

Builds the installers for the platform it runs on into `dist/` (B5, B6, B7). All of them include Canon DSLR support when the EDSDK is installed.

## Linux

The Linux installers are `brick_<version>_<arch>.deb`, `brick-<version>-1.<arch>.rpm`, `Brick-<version>-<arch>.AppImage`, and `Brick-<version>-<arch>.flatpak`. Building them needs `dpkg-deb` and `dpkg-shlibdeps` (the `dpkg-dev` package), `rpmbuild` (the `rpm` package on Debian and Ubuntu, `rpm-build` on Fedora), `readelf`, [appimagetool](https://github.com/AppImage/appimagetool), and `flatpak` on the `PATH`. appimagetool downloads the latest AppImage runtime unless `BRICK_APPIMAGE_RUNTIME` names a runtime file to use instead, as CI does with a pinned one (B24). Name formats to build only some of them, for example `cargo xtask package deb appimage`.

The Flatpak is put together from the same release build as the other packages rather than built from source, so it needs only the Freedesktop runtime it runs on, not its SDK or flatpak-builder:

```sh
flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak install --user flathub org.freedesktop.Platform//25.08
```

Install the bundle with `flatpak install Brick-<version>-<arch>.flatpak`; Flatpak fetches the runtime from Flathub if it is missing. The packages need a C library at least as new as the one on the machine that built them, so build them on the oldest distribution they should run on. CI builds them on Ubuntu 22.04.

## Windows

The Windows installer is `Brick-<version>-windows-<arch>.msi`. Building it needs the [WiX Toolset](https://wixtoolset.org) 5 and its UI extension, installed with the .NET SDK:

```sh
dotnet tool install --global wix --version 5.0.2
wix extension add --global WixToolset.UI.wixext/5.0.2
```

The installer is not signed, so Windows SmartScreen asks for confirmation before it runs.

## macOS

The macOS installer is `Brick-<version>-macos-<arch>.dmg`. Without `BRICK_CODESIGN_IDENTITY` set to a Developer ID the app is signed ad hoc and not notarized, so macOS refuses to open it from a disk image downloaded in a browser. Each release also holds `install.sh` (B18), which downloads the disk image with curl, so it is never quarantined, and installs the app; the README gives users the command.

## Releasing

Open the Release workflow on GitHub's Actions tab and choose **Run workflow** on the default branch (B17). It sets the next version from the date (B8), commits and tags it, builds and checks every platform, and publishes the release with its notes (B9, B10). The packages bundle the Canon EDSDK, so the `EDSDK_TOKEN` secret must be set (see [edsdk.md](edsdk.md#continuous-integration)).

`cargo xtask release` makes the same commit and tag locally without pushing; push them together with `git push --atomic origin HEAD v<version>` and the tag starts the release. A tag pushed by hand still releases as before, as long as it matches the workspace version.

When the default branch is protected, let GitHub Actions push to it, or the workflow cannot commit the version.
