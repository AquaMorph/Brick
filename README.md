<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/branding/lockup-horizontal-two-color-on-dark.svg">
    <img src="docs/branding/lockup-horizontal-two-color.svg" alt="Brick" width="360">
  </picture>
</h1>

<p align="center">An opinionated stop motion program</p>

Brick supports Canon DSLRs through the EDSDK and webcams on Linux, Windows, and macOS.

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
