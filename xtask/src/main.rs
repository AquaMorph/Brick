//! Development tasks for Brick (B1). Run with `cargo xtask <task>`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "development tasks report a broken setup by panicking"
)]

mod cameras;
mod changelog;
mod check;
mod commit_msg;
mod cross;
mod edsdk;
mod firmware;
mod fuzz;
mod labels;
mod licenses;
mod media;
mod package;
mod pr_limits;
mod release;
mod sbom;
mod screenshot_diff;
mod screenshots;
mod specs;
mod spelling;
#[cfg(test)]
mod workflows;

use std::process::ExitCode;

const USAGE: &str = "\
usage: cargo xtask <task>

tasks:
  cameras [ZIP]        Generate the website camera list from a Canon EDSDK
                       download (defaults to EDSDK*.zip in the workspace
                       root). Requires pdftotext.
  changelog            Print the release notes (B10): the features, fixes, and
                       performance changes since the previous version tag,
                       read from the conventional commit messages.
  check                Run every check CI runs (B15): formatting, clippy and
                       the tests with warnings as errors, licenses, the lints
                       for the other platforms, the minimum supported Rust
                       version when its toolchain is installed, and the
                       MOCO firmware when PlatformIO is installed.
  commit-msg FILE      Check the commit message in FILE against
                       the commit rules (B11). Run by the commit-msg hook.
  commit-msg --range REVS
                       Check the message of every commit in REVS, such as
                       main..HEAD, merges aside (B11). Run by CI.
  cross                Lint the workspace for the other supported platforms,
                       as CI does (B3). Needs each target's standard library:
                       rustup target add x86_64-unknown-linux-gnu
                       x86_64-pc-windows-msvc aarch64-apple-darwin
  edsdk [ZIP...]       Install the Canon EDSDK from its download archives into
                       edsdk/ (R10, B2). Without arguments, every EDSDK*.zip in
                       the workspace root is used. See docs/edsdk.md.
  firmware             Build the MOCO firmware for every board it runs on and
                       run its tests on the simulated board (MF17). Needs
                       PlatformIO's pio on the PATH, installed as
                       firmware/brick-moco/README.md says.
  fuzz [--seconds N] [--jobs N] [--minimize] [TARGET|SUITE...]
                       Fuzz the script importers (DT10), one target for each
                       format, and the program's project, RAW, and reference
                       cache readers and X-sheet edits (B12), side by side
                       for N seconds each (60 by default), all at once or
                       --jobs at a time. A suite, named by its folder such as
                       crates/brick/fuzz, stands for all its targets. With --minimize, cut each corpus
                       down afterward to a smaller one that reaches the same
                       code, as CI does nightly. Needs a nightly
                       toolchain, or the one BRICK_FUZZ_TOOLCHAIN names,
                       and cargo-fuzz:
                       rustup toolchain install nightly
                       cargo install cargo-fuzz
  hooks                Turn on the git hooks in .githooks/ for this clone, so
                       commit messages (B11), the spelling of what is
                       committed (B13), and where images go (B40) are
                       checked.
  labels               Fail on a button or menu item that does something and
                       is not named in title case (B44, U14).
  licenses [--check]   List dependency licenses and write the list of bundled
                       components shown in About Brick (F16). With --check,
                       fail if any dependency can only be used under GPL, LGPL,
                       or AGPL (R6), or if the bundled list is out of date.
  media [--staged]     Fail on images or videos committed outside the folders
                       that hold them (B40): the website, docs/branding,
                       the Linux app icon, and test and fuzz data. A
                       screenshot of a change goes in its pull request,
                       uploaded to GitHub. Also fail on a file that
                       .gitattributes keeps in Git LFS committed without it
                       (B41), and on any file over 1 MB that is not in Git
                       LFS (B42). With --staged, read only the files staged
                       for the next commit. Run by the pre-commit hook.
  package [FORMAT...]  Build the installers for this platform into dist/
                       (R1, B5). On Linux these are a deb, an rpm, an
                       AppImage, and a Flatpak; name deb, rpm, appimage, or
                       flatpak to build only those. On Windows this is an MSI, built with the WiX
                       Toolset. On macOS this is a DMG holding Brick.app,
                       signed with BRICK_CODESIGN_IDENTITY or ad hoc. The
                       program is built with cargo-auditable (B27).
  pr-limits sweep|open [--dry-run]
                       Apply the pull request rules of CONTRIBUTING.md
                       (B37) through gh: sweep asks conflicting pull requests
                       to rebase and closes those left quiet, and open closes
                       the pull request of GITHUB_EVENT_PATH when its author
                       has too many open. With --dry-run, only say what would
                       be done. Run by the PR limits workflow.
  release              Ready a release (B17): set the next version (B8) from
                       today's date and this month's version tags, commit
                       it, and tag the commit. Pushing the tag publishes the
                       release (B9).
  sbom                 Write a CycloneDX software bill of materials for each
                       platform Brick is released for into dist/ (B27).
                       Needs cargo-cyclonedx:
                       cargo install cargo-cyclonedx --locked
  screenshots          Draw the website's screenshots (B22) into
                       website/assets/screenshots: a film is staged with the
                       simulated camera and the program is shown on each tab
                       and dialog, drawn off screen. Needs a graphics card.
                       The program's icons are drawn into website/assets/icons
                       as SVG files too, and the film's frames and tune are
                       copied into website/assets/film for the home page.
  screenshots --compare BEFORE AFTER OUT
                       Say which screenshots changed between two folders of
                       them, drawn on one machine, writing each that changed,
                       before, after, and with its change in red, and a
                       summary.md into OUT (B32).
  simulator            Build the MOCO firmware's simulator (MF17) with the
                       computer's C++ compiler, for the tests that drive it.
  specs                Check that every spec is defined once, in the file of
                       its prefix, and that every spec number cited resolves
                       (B14).
  spelling [--staged]  Fail on British spellings in the files git tracks
                       (B13), apart from translation files and third party
                       files. With --staged, read only the files staged for
                       the next commit. Run by the pre-commit hook.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();

    let result = match args.as_slice() {
        ["cameras"] => cameras::run(None),
        ["cameras", path] => cameras::run(Some(path)),
        ["changelog"] => changelog::run(),
        ["check"] => check::run(),
        ["commit-msg", "--range", range] => commit_msg::run_range(range),
        ["commit-msg", path] => commit_msg::run(path),
        ["cross"] => cross::run(),
        ["edsdk", archives @ ..] => edsdk::run(archives),
        ["firmware"] => firmware::run(),
        ["fuzz", args @ ..] => fuzz::run(args),
        ["hooks"] => commit_msg::install(),
        ["labels"] => labels::run(),
        ["licenses"] => licenses::run(false),
        ["licenses", "--check"] => licenses::run(true),
        ["media"] => media::run(false),
        ["media", "--staged"] => media::run(true),
        ["package", formats @ ..] => package::run(formats),
        ["pr-limits", args @ ..] => pr_limits::run(args),
        ["release"] => release::run(),
        ["sbom"] => sbom::run(),
        ["screenshots"] => screenshots::run(),
        ["screenshots", "--compare", before, after, out] => {
            screenshot_diff::run(before.as_ref(), after.as_ref(), out.as_ref())
        }
        ["simulator"] => firmware::simulator(),
        ["specs"] => specs::run(),
        ["spelling"] => spelling::run(false),
        ["spelling", "--staged"] => spelling::run(true),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::FAILURE;
        }
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}
