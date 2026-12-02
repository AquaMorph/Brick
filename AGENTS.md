# Brick

Brick is an open source stop motion program. It runs on Linux, Windows, and MacOS. The supported package types for Linux are deb, rpm, AppImage, and Flatpak. The program is primarily designed to support DSLRs, specifically those made by Canon. But webcams are supported as well.

## Features

All features must have a spec written for it with a spec number. The specs are split by area in `docs/specs/`, one file per spec prefix, indexed in @docs/specs/README.md. Read the files for the area a task touches, and follow spec numbers it refers to into their files.

## Commits

Follow @docs/commits.md for writing git commits.

## Validation

Run `cargo xtask hooks` once in a new clone. Brick does not build until the `commit-msg` and `pre-commit` hooks are on (B11, B13), and the hooks must never be skipped with `--no-verify`.

Before committing, run the same checks CI runs (`.github/workflows/ci.yml`) and make sure they all pass:

```sh
cargo fmt --all --check
RUSTFLAGS="-D warnings" cargo clippy --workspace --all-targets --locked
RUSTFLAGS="-D warnings" cargo test --workspace --locked
cargo xtask licenses --check   # R6
cargo xtask cross              # lint for the other platforms (B3)
```

- Warnings are errors in CI, so fix every compiler and clippy warning.
- These checks only cover the host platform. CI also builds Windows and macOS, where platform backends such as V4L2 are compiled out. Code that is only used from `#[cfg(target_os = ...)]` code becomes dead code on the other platforms and fails the build, so check every item a platform gated module uses. `cargo xtask cross` lints the workspace for the other platforms without needing their toolchains.
- If dependencies change, also confirm the minimum supported Rust version (`rust-version` in `Cargo.toml`) still builds: `cargo +<rust-version> check --workspace --all-targets --locked`.
- New behavior needs tests. Use the simulated camera (C9) to test camera paths without hardware.
- Code in `crates/brick-v4l2` must document every `unsafe` block (`clippy::undocumented_unsafe_blocks`, R4).

## Common Pitfalls

- Brick is under active development. Do not add backward-compatibility code for obsolete settings, persisted data, or behavior unless a task explicitly requires it. Prefer removing obsolete paths and updating the current format.
