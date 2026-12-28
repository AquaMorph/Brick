#!/usr/bin/env bash
# Builds the pad's firmware in a container, into out/. With --stock, builds
# Keychron's own firmware from the same sources, to go back to.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
image="docker.io/zmkfirmware/zmk-build-arm:3.5"
shield="keychron_v0_ultra_ansi"
engine="$(command -v podman || command -v docker)" || {
    echo "build.sh needs Podman or Docker" >&2
    exit 1
}
case "${1:-}" in
    "") name=brick-pad ;;
    --stock) name=keychron-stock ;;
    *)
        echo "usage: build.sh [--stock]" >&2
        exit 2
        ;;
esac

# Podman without root already runs as the user outside; Docker does not.
user=()
[[ "$engine" == *docker ]] && user=(--user "$(id -u):$(id -g)")

work="$here/.workspace"
mkdir -p "$work/config" "$here/out"
cp "$here/config/west.yml" "$work/config/"

run() {
    "$engine" run --rm "${user[@]}" --security-opt label=disable -e HOME=/tmp \
        -v "$work:/work" -w /work "$image" bash -euc "$1"
}

run '
    git config --global --add safe.directory "*"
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
        "$work/zmk/app/src/"
    cp "$here/src/behavior_tab_wheel.c" "$work/zmk/app/src/behaviors/"
    cp "$here/dts/brick,behavior-tab-wheel.yaml" "$work/zmk/app/dts/bindings/behaviors/"
    cp "$here/config/$shield.keymap" "$here/../../keys/brick_zmk.h" \
        "$work/zmk/app/boards/shields/$shield/"
fi

# Keychron's last step, which adds the header the pad checks, only finds the
# image in app/build.
run "
    git config --global --add safe.directory '*'
    west zephyr-export > /dev/null
    cd zmk/app
    west build -p always -b keychron -d build -- -DSHIELD=$shield
"

cp "$work/zmk/app/build/zephyr/zmk.bin" "$here/out/$name.bin"
python3 "$here/flash.py" check "$here/out/$name.bin"
