# Brick

Brick is an open source stop motion program for Linux, Windows, and macOS. It supports Canon DSLRs through the EDSDK and webcams.

## Building

Requires Rust 1.95 or newer.

```sh
cargo run --package brick -- <project folder>
```

The project folder is opened, or a new project is created there if it does not hold one yet.

Brick builds without the EDSDK; DSLR support is compiled out and only webcams are available. To build with Canon DSLR support, install the EDSDK as described in [docs/edsdk.md](docs/edsdk.md).

## Packaging

```sh
cargo xtask package
```

Builds the installer for the platform it runs on into `dist/` (B5). On macOS this is `Brick-<version>-macos-<arch>.dmg`. It includes Canon DSLR support when the EDSDK is installed. Without `BRICK_CODESIGN_IDENTITY` set to a Developer ID the app is signed ad hoc, so macOS asks for confirmation the first time it is opened on another Mac (right click, Open). Only macOS is packaged so far.

## Contributing

Brick is under active development and is not accepting community contributions right now. Pull requests will be closed without review. Bug reports are welcome through [GitHub issues](https://github.com/AquaMorph/Brick/issues). See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

MIT. See [LICENSE](LICENSE).
