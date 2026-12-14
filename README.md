<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/branding/lockup-horizontal-two-color-on-dark.svg">
    <img src="docs/branding/lockup-horizontal-two-color.svg" alt="Brick" width="360">
  </picture>
</h1>

<p align="center">An opinionated stop motion program</p>

<p align="center"><a href="https://scorecard.dev/viewer/?uri=github.com/AquaMorph/Brick"><img src="https://api.scorecard.dev/projects/github.com/AquaMorph/Brick/badge" alt="OpenSSF Scorecard"></a></p>

Brick supports Canon DSLRs through the EDSDK and webcams on Linux, Windows, and macOS.

## Installing

Download the installer for your platform from the [latest release](https://github.com/AquaMorph/Brick/releases/latest).

On macOS, install with this command in Terminal:

```sh
curl -fsSL https://github.com/AquaMorph/Brick/releases/latest/download/install.sh | sh
```

Every file of a release has signed build provenance, which the [GitHub CLI](https://cli.github.com) checks was made by Brick's release workflow on GitHub's own runners:

```sh
gh attestation verify Brick-<version>-macos-arm64.dmg --repo AquaMorph/Brick \
  --signer-workflow AquaMorph/Brick/.github/workflows/release.yml --deny-self-hosted-runners
```

Each release also holds a CycloneDX bill of materials for each platform, listing every crate the program is built from.

Brick is not notarized by Apple, so the disk image downloaded in a browser is blocked when the app is first opened. To use it anyway, open Brick, choose **Done**, then open **System Settings → Privacy & Security** and choose **Open Anyway** beside the message about Brick.

## Building

Requires Rust 1.95 or newer. See [docs/development.md](docs/development.md) to set up a development environment.

```sh
cargo run --package brick -- <project folder>
```

The project folder is opened, or a new project is created there if it does not hold one yet.

Brick builds without the EDSDK; DSLR support is compiled out and only webcams are available. To build with Canon DSLR support, install the EDSDK as described in [docs/edsdk.md](docs/edsdk.md).

## Packaging

See [docs/packaging.md](docs/packaging.md) to build the installers.

## Website

The website, with the documentation and the blog, Frame by Frame, is built with Hugo from `website/`. See [docs/website.md](docs/website.md) to preview it, write a post, or draw its screenshots again with `cargo xtask screenshots`.

## Contributing

Brick is under active development and is not accepting community contributions right now. Pull requests will be closed without review. Bug reports and feature requests are welcome through [GitHub issues](https://github.com/AquaMorph/Brick/issues). See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

MIT. See [LICENSE](LICENSE).

The MIT license does not cover the Brick name, Buddy, or the logos, which are trademarks. See [TRADEMARKS.md](TRADEMARKS.md) for how they can be used.
