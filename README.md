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

See [docs/packaging.md](docs/packaging.md) to build the installers.

## Contributing

Brick is under active development and is not accepting community contributions right now. Pull requests will be closed without review. Bug reports are welcome through [GitHub issues](https://github.com/AquaMorph/Brick/issues). See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

MIT. See [LICENSE](LICENSE).
