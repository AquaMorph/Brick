#!/bin/sh
# Installs Brick on macOS from its GitHub release (B18):
#
#   curl -fsSL https://github.com/AquaMorph/Brick/releases/latest/download/install.sh | sh
#
# The release workflow writes the version below when it attaches this script
# to a release (B9). The app is signed ad hoc, not notarized, so a disk image
# a browser downloads is quarantined and Gatekeeper will not open the app.
# curl quarantines nothing, so the app installed here opens like any other.
# Running the script again replaces the installed app with this release.
set -eu

version="@VERSION@"
release="${BRICK_RELEASE_URL:-https://github.com/AquaMorph/Brick/releases/download/v$version}"

fail() {
    echo "brick: $*" >&2
    exit 1
}

[ "$(uname -s)" = Darwin ] || fail "this installer is for macOS; see https://github.com/AquaMorph/Brick/releases"
arch=$(uname -m)
[ "$arch" = arm64 ] || fail "Brick for macOS needs a Mac with Apple silicon"

if pgrep -xq brick; then
    fail "Brick is running; quit it and run the installer again"
fi

dmg="Brick-$version-macos-$arch.dmg"
work=$(mktemp -d)
mount="$work/mount"
cleanup() {
    if [ -d "$mount/Brick.app" ]; then
        hdiutil detach "$mount" -quiet || true
    fi
    rm -rf "$work"
}
trap cleanup EXIT
trap 'exit 1' INT TERM

echo "Downloading Brick $version"
curl -fL --progress-bar -o "$work/$dmg" "$release/$dmg"
curl -fsSL -o "$work/SHA256SUMS" "$release/SHA256SUMS"
(cd "$work" && grep " $dmg\$" SHA256SUMS | shasum -a 256 -c -s) ||
    fail "the download does not match the release's checksum"

# With the GitHub CLI signed in to GitHub, the disk image's signed build
# provenance is checked too (B27): that Brick's release workflow built it.
# Whether it is signed in is read from its own settings, without asking
# GitHub, so a GitHub that cannot be reached fails the check rather than
# skipping it.
if command -v gh >/dev/null 2>&1 && gh auth token --hostname github.com >/dev/null 2>&1; then
    echo "Checking where Brick $version was built"
    gh attestation verify "$work/$dmg" --hostname github.com --repo AquaMorph/Brick \
        --signer-workflow AquaMorph/Brick/.github/workflows/release.yml \
        --deny-self-hosted-runners >/dev/null ||
        fail "the download's build provenance cannot be verified"
fi

# /Applications needs an administrator; anyone else gets ~/Applications.
target=/Applications
if [ ! -w "$target" ]; then
    target="$HOME/Applications"
    mkdir -p "$target"
fi

hdiutil attach "$work/$dmg" -readonly -nobrowse -quiet -mountpoint "$mount"
rm -rf "$target/Brick.app"
ditto "$mount/Brick.app" "$target/Brick.app"
# A copy that was ever downloaded in a browser may carry the flag already.
xattr -dr com.apple.quarantine "$target/Brick.app" 2>/dev/null || true

echo "Installed Brick $version in $target"
