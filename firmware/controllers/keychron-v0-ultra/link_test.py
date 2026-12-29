#!/usr/bin/env python3
"""Checks that the pad answers Brick's Bluetooth link (src/brick_link.c).

Linux only, with PyGObject. Set the pad's switch to Bluetooth, connect it, and
close Brick first, as only one program can use the link. It needs no root and
changes nothing on the pad.
"""

import sys
import time

from gi.repository import Gio, GLib

NAME = "Keychron V0 Ultra 8K"
TO_PAD = "73445e21-f475-47b7-a344-f757c673e848"
FROM_PAD = "73445e22-f475-47b7-a344-f757c673e848"
DEVICE = "org.bluez.Device1"
CHARACTERISTIC = "org.bluez.GattCharacteristic1"
# The program's hello, and the pad's (CL2).
HELLO = bytes([0x01, 1])
PAD_HELLO = 0x81
COUNT = 20
WAIT = 2.0
RESOLVE = 20.0

bus = Gio.bus_get_sync(Gio.BusType.SYSTEM)


def call(path, interface, method, arguments=None):
    return bus.call_sync(
        "org.bluez", path, interface, method, arguments, None, Gio.DBusCallFlags.NONE, 5000, None
    )


def objects_and_pads():
    objects = call("/", "org.freedesktop.DBus.ObjectManager", "GetManagedObjects").unpack()[0]
    pads = [
        path
        for path, interfaces in objects.items()
        if interfaces.get(DEVICE, {}).get("Name") == NAME and interfaces[DEVICE]["Connected"]
    ]
    return objects, pads


def find():
    """The paths of the characteristics that write to and hear from the pad."""
    until = time.monotonic() + RESOLVE
    while True:
        objects, pads = objects_and_pads()
        if not pads:
            sys.exit("The pad is not connected over Bluetooth.")
        # Its services can be used only once the computer has read them all.
        if objects[pads[0]][DEVICE]["ServicesResolved"]:
            break
        if time.monotonic() > until:
            sys.exit("The computer could not read the pad's services.")
        time.sleep(0.1)
    found = {
        interfaces[CHARACTERISTIC]["UUID"]: path
        for path, interfaces in objects.items()
        if CHARACTERISTIC in interfaces and path.startswith(pads[0] + "/")
    }
    if TO_PAD not in found or FROM_PAD not in found:
        sys.exit("The pad has no Brick link: its firmware is older, or the computer kept its old "
                 "list of services. Turn the pad off and on, then try again.")
    return found[TO_PAD], found[FROM_PAD]


def main():
    to_pad, from_pad = find()
    heard = []

    def changed(_bus, _sender, _path, _interface, _signal, arguments):
        value = arguments.unpack()[1].get("Value")
        if value is not None:
            heard.append(bytes(value))

    bus.signal_subscribe(
        "org.bluez",
        "org.freedesktop.DBus.Properties",
        "PropertiesChanged",
        from_pad,
        None,
        Gio.DBusSignalFlags.NONE,
        changed,
    )
    call(from_pad, CHARACTERISTIC, "StartNotify")
    times = []
    try:
        for number in range(COUNT):
            heard.clear()
            start = time.monotonic()
            call(to_pad, CHARACTERISTIC, "WriteValue", GLib.Variant("(aya{sv})", (HELLO, {})))
            while not any(message[0] == PAD_HELLO for message in heard):
                if time.monotonic() - start > WAIT:
                    sys.exit(f"The pad did not answer message {number + 1} of {COUNT}.")
                GLib.MainContext.default().iteration(False)
                time.sleep(0.0005)
            times.append((time.monotonic() - start) * 1000)
    finally:
        call(from_pad, CHARACTERISTIC, "StopNotify")
    times.sort()
    hello = next(message for message in heard if message[0] == PAD_HELLO)
    version = hello[1]
    print(f"The pad speaks version {version}. It answered all {COUNT} messages, in "
          f"{times[COUNT // 2]:.0f} ms typically and {times[-1]:.0f} ms at most.")
    if len(hello) >= 4 and hello[2]:
        print(f"Its battery is at {hello[2] - 1}%{', plugged in' if hello[3] & 1 else ''}.")


if __name__ == "__main__":
    try:
        main()
    except GLib.Error as error:
        sys.exit(f"Bluetooth failed: {error.message}")
