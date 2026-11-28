# Brick

Brick is an open source stop motion program for Linux, Windows, and macOS. It supports Canon DSLRs through the EDSDK and webcams.

## Building

Requires Rust 1.95 or newer. See [docs/development.md](docs/development.md) to set up a development environment.

```sh
cargo run --package brick -- <project folder>
```

The project folder is opened, or a new project is created there if it does not hold one yet.

Brick builds without the EDSDK; DSLR support is compiled out and only webcams are available. To build with Canon DSLR support, install the EDSDK as described in [docs/edsdk.md](docs/edsdk.md).

## Packaging

```sh
cargo xtask package
```

Builds the installers for the platform it runs on into `dist/` (B5, B6, B7). All of them include Canon DSLR support when the EDSDK is installed.

On Linux this is `brick_<version>_<arch>.deb`, `brick-<version>-1.<arch>.rpm`, and `Brick-<version>-<arch>.AppImage`. Building them needs `dpkg-deb` and `dpkg-shlibdeps` (the `dpkg-dev` package), `rpmbuild` (the `rpm` package on Debian and Ubuntu, `rpm-build` on Fedora), `readelf`, and [appimagetool](https://github.com/AppImage/appimagetool) on the `PATH`. Name formats to build only some of them, for example `cargo xtask package deb appimage`. The packages need a C library at least as new as the one on the machine that built them, so build them on the oldest distribution they should run on. CI builds them on Ubuntu 22.04.

On Windows this is `Brick-<version>-windows-<arch>.msi`. Building it needs the [WiX Toolset](https://wixtoolset.org) 5 and its UI extension, installed with the .NET SDK:

```sh
dotnet tool install --global wix --version 5.0.2
wix extension add --global WixToolset.UI.wixext/5.0.2
```

The installer is not signed, so Windows SmartScreen asks for confirmation before it runs.

On macOS this is `Brick-<version>-macos-<arch>.dmg`. Without `BRICK_CODESIGN_IDENTITY` set to a Developer ID the app is signed ad hoc, so macOS asks for confirmation the first time it is opened on another Mac (right click, Open).

## Contributing

Brick is under active development and is not accepting community contributions right now. Pull requests will be closed without review. Bug reports are welcome through [GitHub issues](https://github.com/AquaMorph/Brick/issues). See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

MIT. See [LICENSE](LICENSE).
