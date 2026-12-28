#!/usr/bin/env python3
"""Flashes a firmware image to a Keychron V0 Ultra 8K on a USB cable (Linux).

    flash.py check IMAGE    check an image without a pad
    flash.py info           say what firmware the pad runs; changes nothing
    flash.py flash IMAGE    check the image, send it, and start it

The pad must be plugged in, with its switch set to the cable. Reading and
writing it needs root, or a udev rule for /dev/hidraw.

The protocol is in app/src/dfu/tdfu.c of Keychron's ZMK. The pad keeps an
image aside until it has checked it, so one that is cut off or damaged is
never started. An image that is whole but does not start USB cannot be
replaced over USB, so flash only what build.sh made.
"""

import glob
import os
import select
import sys
import time
import zlib

VENDOR, PRODUCT = 0x3434, 0x0C00
MODEL = b"KCZKV08K"
MODEL_AT = 0x208  # In the image's header
LARGEST = 0x59000  # The part of flash an image is kept aside in
TO_PAD, FROM_PAD = 0xB2, 0xB1  # HID report ids
REPORT = 32
PIECE = 16
MODEL_INFO, BUILT, START, SEND, VERIFY, SWITCH = 0x60, 0x6F, 0x63, 0x64, 0x65, 0x66


def crc(data, value=0):
    """The pad's CRC-32, which is the usual one without the last inversion."""
    return zlib.crc32(data, value) ^ 0xFFFFFFFF


def read_image(path):
    with open(path, "rb") as file:
        data = file.read()
    if data[MODEL_AT : MODEL_AT + len(MODEL)] != MODEL:
        sys.exit(f"{path} is not firmware for the V0 Ultra 8K")
    if len(data) > LARGEST:
        sys.exit(f"{path} is {len(data)} bytes, and the pad takes at most {LARGEST}")
    print(f"{path}: V0 Ultra 8K firmware, {len(data)} of {LARGEST} bytes")
    return data


def find_pad():
    for path in glob.glob("/sys/class/hidraw/hidraw*"):
        with open(f"{path}/device/uevent") as file:
            if f"HID_ID=0003:{VENDOR:08X}:{PRODUCT:08X}" not in file.read():
                continue
        with open(f"{path}/device/report_descriptor", "rb") as file:
            if file.read(2) == b"\x05\x8c":  # The update interface's usage page
                return f"/dev/{os.path.basename(path)}"
    sys.exit("No V0 Ultra 8K found. Plug it in and set its switch to the cable.")


class Pad:
    def __init__(self):
        path = find_pad()
        try:
            self.file = os.open(path, os.O_RDWR)
        except PermissionError:
            sys.exit(f"Cannot open {path}. Run this with sudo.")
        self.number = 0

    def send(self, command, data=b""):
        self.number = self.number % 255 + 1
        body = bytes([command]) + data
        length = len(body) + 2
        packet = bytes([0xAA, 0x56, length, length ^ 0xFF, self.number])
        packet += body + (sum(body) & 0xFFFF).to_bytes(2, "little")
        self.packet = bytes([TO_PAD]) + packet.ljust(REPORT, b"\0")
        os.write(self.file, self.packet)

    def ask(self, command, data=b"", wait=1.0):
        """Sends a command and returns what the pad replies."""
        self.send(command, data)
        for attempt in range(4):
            if attempt:
                # The pad knows a packet it has had by its number.
                os.write(self.file, self.packet)
            until = time.monotonic() + wait
            while (left := until - time.monotonic()) > 0:
                if not select.select([self.file], [], [], left)[0]:
                    break
                reply = os.read(self.file, REPORT + 1)
                if reply[0] != FROM_PAD or reply[7:9] != bytes([self.number, command]):
                    continue
                if reply[9]:
                    sys.exit(f"The pad refused command {command:#x} ({reply[9]})")
                return reply[10:]
        sys.exit(f"The pad did not answer command {command:#x}. It still runs what it ran.")


def info(pad):
    reply = pad.ask(MODEL_INFO)
    model, version = reply[:10].rstrip(b"\0"), reply[12:22].rstrip(b"\0")
    built = pad.ask(BUILT).split(b"\0")[0]
    print(f"Pad: {model.decode()}, firmware {version.decode()}, built {built.decode()}")
    if model != MODEL:
        sys.exit("This is not a V0 Ultra 8K")


def flash(pad, data):
    info(pad)
    pad.ask(START, b"\0")
    running = 0
    for at in range(0, len(data), PIECE):
        piece = data[at : at + PIECE]
        running = zlib.crc32(piece, running)
        reply = pad.ask(SEND, piece)
        if int.from_bytes(reply[1:5], "little") != running ^ 0xFFFFFFFF:
            sys.exit("\nThe pad received something else. It still runs what it ran.")
        if at % 4096 == 0 or at + PIECE >= len(data):
            done = min(at + PIECE, len(data))
            print(f"\rSent {done * 100 // len(data)}%", end="", flush=True)
    print()
    if pad.ask(VERIFY, crc(data).to_bytes(4, "little") * 2, wait=5.0)[0]:
        sys.exit("The pad found the image damaged. It still runs what it ran.")
    print("The pad checked the image. Starting it: leave the cable in until the lights return.")
    pad.send(SWITCH)


def main(arguments):
    match arguments:
        case ["check", path]:
            read_image(path)
        case ["info"]:
            info(Pad())
        case ["flash", path]:
            data = read_image(path)
            flash(Pad(), data)
        case _:
            sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
