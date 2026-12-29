#!/usr/bin/env bash
# Builds the pad's firmware into out/: in a container, or on a Mac with Apple
# silicon without one. With --stock, builds Keychron's own firmware from the
# same sources, to go back to.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# zmk-build-arm:3.5, by its digest, so it is always the same one (B24).
image="docker.io/zmkfirmware/zmk-build-arm@sha256:0979a8de325e3d822e48bd8d1d9efaee2984ad3750253119f920a342f0ce5cde"
shield="keychron_v0_ultra_ansi"
native=false
[ "$(uname -sm)" = "Darwin arm64" ] && native=true
if ! $native; then
    engine="$(command -v podman || command -v docker)" || {
        echo "build.sh needs Podman or Docker" >&2
        exit 1
    }
fi
case "${1:-}" in
    "") name=brick-pad ;;
    --stock) name=keychron-stock ;;
    *)
        echo "usage: build.sh [--stock]" >&2
        exit 2
        ;;
esac

work="$here/.workspace"
mkdir -p "$work/config" "$here/out"
cp "$here/config/west.yml" "$work/config/"

# Fetches a part of Zephyr's SDK and unpacks it into the current folder.
fetch() {
    curl -fL --retry 3 -o "$1" \
        "https://github.com/zephyrproject-rtos/sdk-ng/releases/download/v$sdk/$1"
    echo "$2  $1" | shasum -a 256 -c -
    tar xf "$1"
    rm "$1"
}

if $native; then
    # What the container has, kept in the workspace.
    sdk=0.16.3
    tools="$work/macos"
    mkdir -p "$tools"
    if [ ! -d "$tools/zephyr-sdk-$sdk" ]; then
        rm -rf "$tools/partial"
        mkdir "$tools/partial"
        (
            cd "$tools/partial"
            fetch "zephyr-sdk-${sdk}_macos-aarch64_minimal.tar.xz" \
                d54ed2fd2388dd9120b4dee341e8608a4ab00d7a6b616365b846aca87a7bcdad
            cd "zephyr-sdk-$sdk"
            fetch toolchain_macos-aarch64_arm-zephyr-eabi.tar.xz \
                bfd1ad9203871358fd9cf2cf4f289fc901f5fc06f2844e74b6788f8133c838af
        )
        # Only once it is whole.
        mv "$tools/partial/zephyr-sdk-$sdk" "$tools/"
        rmdir "$tools/partial"
    fi
    [ -x "$tools/python/bin/python" ] || python3 -m venv "$tools/python"
    "$tools/python/bin/python" -m pip install -q --disable-pip-version-check \
        west==1.5.0 cmake==3.31.10 ninja==1.13.2 pyelftools==0.33 \
        pyyaml==6.0.5 pykwalify==1.8.0 packaging==26.4

    run() {
        (
            cd "$work"
            # The build says when it was made in UTC, as in the container.
            export TZ=UTC
            export PATH="$tools/python/bin:$PATH" ZEPHYR_BASE="$work/zephyr" \
                ZEPHYR_TOOLCHAIN_VARIANT=zephyr \
                ZEPHYR_SDK_INSTALL_DIR="$tools/zephyr-sdk-$sdk"
            bash -euc "$1"
        )
    }
else
    # Podman without root already runs as the user outside; Docker does not.
    user=()
    [[ "$engine" == *docker ]] && user=(--user "$(id -u):$(id -g)")

    # The folder is another user's to Git in the container.
    run() {
        "$engine" run --rm "${user[@]}" --security-opt label=disable -e HOME=/tmp \
            -v "$work:/work" -w /work "$image" \
            bash -euc "git config --global --add safe.directory '*'; $1"
    }
fi

# Brick's version (B8), with the commit when there is one to name, and a *
# when what the firmware is built from has changed since it.
brick_version() {
    local root="$here/../../.." version commit changes
    version="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/Cargo.toml" | head -n 1)"
    [ -n "$version" ] || {
        echo "build.sh found no version in Brick's Cargo.toml" >&2
        return 1
    }
    if commit="$(git -C "$root" rev-parse HEAD 2> /dev/null)"; then
        changes="$(git -C "$here" status --porcelain -- \
            build.sh config dts patches src ../../keys)"
        version+="+${commit:0:7}${changes:+*}"
    fi
    echo "$version"
}
# Before the build, so it names what is built, and a failure stops here.
version="$(brick_version)"

run '
    [ -d .west ] || west init -l config
    if [ -d zmk ]; then
        git -C zmk checkout -q --force .
        git -C zmk clean -qfd -e /app/build
    fi
    west update --narrow
'

if [ "$name" = brick-pad ]; then
    patch -d "$work/zmk" -p1 --no-backup-if-mismatch < "$here/patches/brick-pad.patch"
    cp "$here/src/brick_pad.c" "$work/zmk/app/src/rgb/"
    cp "$here/src/brick_link.c" "$here/src/brick_link.h" "$here/src/brick_tabs.h" \
        "$here/src/brick_knob_key.h" "$work/zmk/app/src/"
    cp "$here/src/behavior_tab_wheel.c" "$here/src/behavior_knob_key.c" \
        "$here/src/behavior_knob_press.c" "$work/zmk/app/src/behaviors/"
    cp "$here/dts/"*.yaml "$work/zmk/app/dts/bindings/behaviors/"
    cp "$here/src/brick_version.c" "$work/zmk/app/src/dfu/"
    printf '#define BRICK_VERSION "%s"\n' "$version" \
        > "$work/zmk/app/src/dfu/brick_version.h"
    cp "$here/config/$shield.keymap" "$here/../../keys/brick_zmk.h" \
        "$work/zmk/app/boards/shields/$shield/"
fi

if $native; then
    # Keychron's build takes the Mac for Linux, as it asks about the pad's chip
    # rather than the computer.
    sed -i '' 's|prepend_header/linux-x86_64/|prepend_header/darwin-arm64/|' \
        "$work/zmk/app/CMakeLists.txt"
    chmod +x "$work/zmk/app/tools/prepend_header/darwin-arm64/prepend_header"
fi

# Keychron's last step, which adds the header the pad checks, only finds the
# image in app/build.
run "
    zephyr=\"\$PWD/zephyr/share/zephyr-package/cmake\"
    cd zmk/app
    west build -p always -b keychron -d build -- -DSHIELD=$shield -DZephyr_DIR=\"\$zephyr\"
"

cp "$work/zmk/app/build/zephyr/zmk.bin" "$here/out/$name.bin"

# The licenses of what is in the image, to go wherever it is published (B45).
{
    echo "What Brick's firmware for the Keychron V0 Ultra 8K is built from."
    for source in \
        "Brick, https://github.com/AquaMorph/Brick|$here/../../../LICENSE" \
        "ZMK, https://github.com/Keychron/zmk|$work/zmk/LICENSE" \
        "Zephyr, https://github.com/Keychron/zephyr|$work/zephyr/LICENSE" \
        "Realtek HAL, https://github.com/Keychron/hal_realtek|$work/modules/hal/realtek/LICENSE" \
        "CMSIS, https://github.com/zephyrproject-rtos/cmsis|$work/modules/hal/cmsis/LICENSE.txt" \
        "Mbed TLS, https://github.com/zephyrproject-rtos/mbedtls|$work/modules/crypto/mbedtls/LICENSE" \
        "TinyCrypt, https://github.com/zephyrproject-rtos/tinycrypt|$work/modules/crypto/tinycrypt/README.zephyr" \
        "littlefs, https://github.com/zephyrproject-rtos/littlefs|$work/modules/fs/littlefs/LICENSE.md"; do
        printf '\n==== %s ====\n\n' "${source%%|*}"
        cat "${source#*|}"
    done
} > "$here/out/licenses.txt"

python3 "$here/flash.py" check "$here/out/$name.bin"
