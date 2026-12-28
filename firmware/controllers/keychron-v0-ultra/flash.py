#!/usr/bin/env python3
"""Flashes a firmware image to a Keychron V0 Ultra 8K on a USB cable.

    flash.py check IMAGE    check an image without a pad
    flash.py info           say what firmware the pad runs; changes nothing
    flash.py flash IMAGE    check the image, send it, and start it

The pad must be plugged in, with its switch set to the cable. On Linux,
reading and writing it needs root, or a udev rule for /dev/hidraw. It needs
Python 3.10 or later and nothing else.

The protocol is in app/src/dfu/tdfu.c of Keychron's ZMK. The pad keeps an
image aside until it has checked it, so one that is cut off or damaged is
never started. An image that is whole but does not start USB cannot be
replaced over USB, so flash only what build.sh made.
"""

import ctypes
import glob
import os
import select
import sys
import time
import zlib

VENDOR, PRODUCT = 0x3434, 0x0C00
USAGE_PAGE = 0x8C  # The update interface's
MODEL = b"KCZKV08K"
MODEL_AT = 0x208  # In the image's header
LARGEST = 0x59000  # The part of flash an image is kept aside in
TO_PAD, FROM_PAD = 0xB2, 0xB1  # HID report ids
REPORT = 32  # After its id
PIECE = 16
NOT_FOUND = "No V0 Ultra 8K found. Plug it in and set its switch to the cable."
MODEL_INFO, BUILT, START, SEND, VERIFY, SWITCH = 0x60, 0x6F, 0x63, 0x64, 0x65, 0x66
BRICK_VERSION = 0xB0  # Brick's own, which other firmware does not answer
BRICK_MARK = b"Brick firmware "  # Before the version in an image


def crc(data, value=0):
    """The pad's CRC-32, which is the usual one without the last inversion."""
    return zlib.crc32(data, value) ^ 0xFFFFFFFF


def describe(version):
    """What the version build.sh gives Brick's firmware says."""
    if not version:
        return "no Brick version (Keychron's own, or Brick's from before it had one)"
    changed = ", with uncommitted changes" if version.endswith(b"*") else ""
    return f"Brick {version.rstrip(b'*').decode()}{changed}"


def read_image(path):
    with open(path, "rb") as file:
        data = file.read()
    if data[MODEL_AT : MODEL_AT + len(MODEL)] != MODEL:
        sys.exit(f"{path} is not firmware for the V0 Ultra 8K")
    if len(data) > LARGEST:
        sys.exit(f"{path} is {len(data)} bytes, and the pad takes at most {LARGEST}")
    print(f"{path}: V0 Ultra 8K firmware, {len(data)} of {LARGEST} bytes")
    _, _, marked = data.partition(BRICK_MARK)
    print(f"Image: {describe(marked.split(bytes(1))[0])}")
    return data


class Linux:
    """The update interface through hidraw."""

    def __init__(self):
        path = self.find()
        try:
            self.file = os.open(path, os.O_RDWR)
        except PermissionError:
            sys.exit(f"Cannot open {path}. Run this with sudo.")

    @staticmethod
    def find():
        for path in glob.glob("/sys/class/hidraw/hidraw*"):
            with open(f"{path}/device/uevent") as file:
                if f"HID_ID=0003:{VENDOR:08X}:{PRODUCT:08X}" not in file.read():
                    continue
            with open(f"{path}/device/report_descriptor", "rb") as file:
                if file.read(2) == bytes([0x05, USAGE_PAGE]):
                    return f"/dev/{os.path.basename(path)}"
        sys.exit(NOT_FOUND)

    def write(self, report):
        os.write(self.file, report)

    def read(self, wait):
        """The next report, or None if none comes in `wait` seconds."""
        if select.select([self.file], [], [], wait)[0]:
            return os.read(self.file, REPORT + 1)
        return None


class Mac:
    """The update interface through IOKit."""

    UTF8 = 0x08000100
    INT32 = 3  # kCFNumberSInt32Type
    OUTPUT = 1  # kIOHIDReportTypeOutput
    NOT_PERMITTED = 0xE00002E2

    def __init__(self):
        from ctypes import (
            CFUNCTYPE,
            POINTER,
            c_double,
            c_int32,
            c_long,
            c_uint8,
            c_uint32,
            c_void_p,
        )

        frameworks = "/System/Library/Frameworks"
        self.cf = ctypes.CDLL(f"{frameworks}/CoreFoundation.framework/CoreFoundation")
        self.io = ctypes.CDLL(f"{frameworks}/IOKit.framework/IOKit")
        callback = CFUNCTYPE(
            None, c_void_p, c_int32, c_void_p, c_int32, c_uint32, POINTER(c_uint8), c_long
        )

        def declare(library, name, result, *arguments):
            function = getattr(library, name)
            function.restype, function.argtypes = result, arguments

        declare(self.cf, "CFStringCreateWithCString", c_void_p, c_void_p, ctypes.c_char_p, c_uint32)
        declare(self.cf, "CFNumberGetValue", c_uint8, c_void_p, c_long, c_void_p)
        declare(self.cf, "CFSetGetCount", c_long, c_void_p)
        declare(self.cf, "CFSetGetValues", None, c_void_p, c_void_p)
        declare(self.cf, "CFRunLoopGetCurrent", c_void_p)
        declare(self.cf, "CFRunLoopRunInMode", c_int32, c_void_p, c_double, c_uint8)
        declare(self.io, "IOHIDManagerCreate", c_void_p, c_void_p, c_uint32)
        declare(self.io, "IOHIDManagerSetDeviceMatching", None, c_void_p, c_void_p)
        declare(self.io, "IOHIDManagerCopyDevices", c_void_p, c_void_p)
        declare(self.io, "IOHIDDeviceGetProperty", c_void_p, c_void_p, c_void_p)
        declare(self.io, "IOHIDDeviceOpen", c_uint32, c_void_p, c_uint32)
        declare(
            self.io, "IOHIDDeviceSetReport", c_uint32, c_void_p, c_int32, c_long, c_void_p, c_long
        )
        declare(self.io, "IOHIDDeviceScheduleWithRunLoop", None, c_void_p, c_void_p, c_void_p)
        declare(
            self.io,
            "IOHIDDeviceRegisterInputReportCallback",
            None,
            c_void_p,
            c_void_p,
            c_long,
            callback,
            c_void_p,
        )

        self.device = self.find()
        error = self.io.IOHIDDeviceOpen(self.device, 0)
        if error == self.NOT_PERMITTED:
            sys.exit(
                "macOS did not let this open the pad. Allow the terminal under System Settings > "
                "Privacy & Security > Input Monitoring, and open it again."
            )
        if error:
            sys.exit(f"Cannot open the pad ({error:#x}). Close the Keychron Launcher.")

        # Kept here for as long as the system may write to or call them.
        self.reports = []
        self.buffer = (c_uint8 * (REPORT + 1))()
        self.callback = callback(
            lambda context, result, sender, kind, number, report, length: self.reports.append(
                bytes(report[:length])
            )
        )
        self.mode = c_void_p.in_dll(self.cf, "kCFRunLoopDefaultMode")
        self.io.IOHIDDeviceRegisterInputReportCallback(
            self.device, self.buffer, len(self.buffer), self.callback, None
        )
        self.io.IOHIDDeviceScheduleWithRunLoop(
            self.device, self.cf.CFRunLoopGetCurrent(), self.mode
        )

    def find(self):
        # The devices last as long as their manager.
        self.manager = self.io.IOHIDManagerCreate(None, 0)
        self.io.IOHIDManagerSetDeviceMatching(self.manager, None)
        devices = self.io.IOHIDManagerCopyDevices(self.manager)
        count = self.cf.CFSetGetCount(devices) if devices else 0
        found = (ctypes.c_void_p * count)()
        if count:
            self.cf.CFSetGetValues(devices, found)
        for device in found:
            if (
                self.number_of(device, b"VendorID") == VENDOR
                and self.number_of(device, b"ProductID") == PRODUCT
                and self.number_of(device, b"PrimaryUsagePage") == USAGE_PAGE
            ):
                return device
        sys.exit(NOT_FOUND)

    def number_of(self, device, name):
        key = self.cf.CFStringCreateWithCString(None, name, self.UTF8)
        number = self.io.IOHIDDeviceGetProperty(device, key)
        value = ctypes.c_int32()
        if number:
            self.cf.CFNumberGetValue(number, self.INT32, ctypes.byref(value))
        return value.value

    def write(self, report):
        error = self.io.IOHIDDeviceSetReport(
            self.device, self.OUTPUT, report[0], report, len(report)
        )
        if error:
            raise OSError(f"the pad did not take a report ({error:#x})")

    def read(self, wait):
        until = time.monotonic() + wait
        while not self.reports and (left := until - time.monotonic()) > 0:
            self.cf.CFRunLoopRunInMode(self.mode, left, True)
        return self.reports.pop(0) if self.reports else None


class Windows:
    """The update interface through the HID class driver."""

    PRESENT_INTERFACES = 0x12  # DIGCF_PRESENT | DIGCF_DEVICEINTERFACE
    READ_WRITE = 0xC0000000
    SHARED = 3
    OPEN_EXISTING = 3
    OVERLAPPED = 0x40000000
    PENDING = 997  # ERROR_IO_PENDING
    ACCESS_DENIED = 5
    TIMED_OUT = 0x102  # WAIT_TIMEOUT
    WRITE_WAIT = 5000
    PARSED = 0x00110000  # HIDP_STATUS_SUCCESS

    def __init__(self):
        from ctypes import (
            POINTER,
            Structure,
            c_int32,
            c_ubyte,
            c_uint16,
            c_uint32,
            c_void_p,
            c_wchar_p,
        )

        class Guid(Structure):
            _fields_ = [("a", c_uint32), ("b", c_uint16), ("c", c_uint16), ("d", c_ubyte * 8)]

        class Interface(Structure):
            _fields_ = [("size", c_uint32), ("guid", Guid), ("flags", c_uint32), ("kept", c_void_p)]

        class Attributes(Structure):
            _fields_ = [
                ("size", c_uint32),
                ("vendor", c_uint16),
                ("product", c_uint16),
                ("version", c_uint16),
            ]

        class Capabilities(Structure):
            _fields_ = [("usage", c_uint16), ("usage_page", c_uint16), ("rest", c_uint16 * 30)]

        class Overlapped(Structure):
            _fields_ = [
                ("internal", c_void_p),
                ("internal_high", c_void_p),
                ("offset", c_uint32),
                ("offset_high", c_uint32),
                ("event", c_void_p),
            ]

        self.Guid, self.Interface, self.Attributes = Guid, Interface, Attributes
        self.Capabilities, self.Overlapped = Capabilities, Overlapped
        self.kernel = ctypes.WinDLL("kernel32", use_last_error=True)
        self.hid = ctypes.WinDLL("hid")
        self.setup = ctypes.WinDLL("setupapi", use_last_error=True)

        def declare(library, name, result, *arguments):
            function = getattr(library, name)
            function.restype, function.argtypes = result, arguments

        size = POINTER(c_uint32)
        declare(
            self.kernel,
            "CreateFileW",
            c_void_p,
            c_wchar_p,
            c_uint32,
            c_uint32,
            c_void_p,
            c_uint32,
            c_uint32,
            c_void_p,
        )
        declare(self.kernel, "CreateEventW", c_void_p, c_void_p, c_int32, c_int32, c_wchar_p)
        declare(self.kernel, "CloseHandle", c_int32, c_void_p)
        declare(
            self.kernel,
            "ReadFile",
            c_int32,
            c_void_p,
            c_void_p,
            c_uint32,
            c_void_p,
            POINTER(Overlapped),
        )
        declare(
            self.kernel,
            "WriteFile",
            c_int32,
            c_void_p,
            c_void_p,
            c_uint32,
            c_void_p,
            POINTER(Overlapped),
        )
        declare(self.kernel, "WaitForSingleObject", c_uint32, c_void_p, c_uint32)
        declare(
            self.kernel,
            "GetOverlappedResult",
            c_int32,
            c_void_p,
            POINTER(Overlapped),
            size,
            c_int32,
        )
        declare(self.hid, "HidD_GetHidGuid", None, POINTER(Guid))
        declare(self.hid, "HidD_GetAttributes", c_ubyte, c_void_p, POINTER(Attributes))
        declare(self.hid, "HidD_GetPreparsedData", c_ubyte, c_void_p, POINTER(c_void_p))
        declare(self.hid, "HidD_FreePreparsedData", c_ubyte, c_void_p)
        declare(self.hid, "HidP_GetCaps", c_uint32, c_void_p, POINTER(Capabilities))
        declare(
            self.setup,
            "SetupDiGetClassDevsW",
            c_void_p,
            POINTER(Guid),
            c_wchar_p,
            c_void_p,
            c_uint32,
        )
        declare(
            self.setup,
            "SetupDiEnumDeviceInterfaces",
            c_int32,
            c_void_p,
            c_void_p,
            POINTER(Guid),
            c_uint32,
            POINTER(Interface),
        )
        declare(
            self.setup,
            "SetupDiGetDeviceInterfaceDetailW",
            c_int32,
            c_void_p,
            POINTER(Interface),
            c_void_p,
            c_uint32,
            size,
            c_void_p,
        )
        declare(self.setup, "SetupDiDestroyDeviceInfoList", c_int32, c_void_p)

        self.none = c_void_p(-1).value  # INVALID_HANDLE_VALUE
        path = next(filter(self.is_pad, self.paths()), None)
        if path is None:
            sys.exit(NOT_FOUND)
        self.file = self.open(path, self.READ_WRITE)
        if self.file == self.none:
            error = ctypes.get_last_error()
            if error == self.ACCESS_DENIED:
                sys.exit("Windows did not let this open the pad. Close the Keychron Launcher.")
            raise ctypes.WinError(error)
        self.buffer = (c_ubyte * (REPORT + 1))()
        self.reading = None

    def paths(self):
        """The path of every HID interface that is plugged in."""
        guid = self.Guid()
        self.hid.HidD_GetHidGuid(guid)
        devices = self.setup.SetupDiGetClassDevsW(guid, None, None, self.PRESENT_INTERFACES)
        if devices == self.none:
            raise ctypes.WinError(ctypes.get_last_error())
        found = []
        interface = self.Interface(size=ctypes.sizeof(self.Interface))
        while self.setup.SetupDiEnumDeviceInterfaces(devices, None, guid, len(found), interface):
            size = ctypes.c_uint32()
            self.setup.SetupDiGetDeviceInterfaceDetailW(devices, interface, None, 0, size, None)
            # A size, which counts the structure as C lays it out, then the path.
            detail = ctypes.create_string_buffer(max(size.value, 8))
            ctypes.c_uint32.from_buffer(detail).value = (
                8 if ctypes.sizeof(ctypes.c_void_p) == 8 else 6
            )
            got = self.setup.SetupDiGetDeviceInterfaceDetailW(
                devices, interface, detail, size, None, None
            )
            found.append(ctypes.wstring_at(ctypes.addressof(detail) + 4) if got else "")
        self.setup.SetupDiDestroyDeviceInfoList(devices)
        return found

    def open(self, path, access):
        return self.kernel.CreateFileW(
            path, access, self.SHARED, None, self.OPEN_EXISTING, self.OVERLAPPED, None
        )

    def is_pad(self, path):
        # Asking for no access works even for the keyboard Windows itself holds.
        file = self.open(path, 0)
        if file == self.none:
            return False
        attributes = self.Attributes(size=ctypes.sizeof(self.Attributes))
        parsed = ctypes.c_void_p()
        capabilities = self.Capabilities()
        try:
            if not self.hid.HidD_GetAttributes(file, attributes):
                return False
            if (attributes.vendor, attributes.product) != (VENDOR, PRODUCT):
                return False
            if not self.hid.HidD_GetPreparsedData(file, parsed):
                return False
            status = self.hid.HidP_GetCaps(parsed, capabilities)
            self.hid.HidD_FreePreparsedData(parsed)
            return status == self.PARSED and capabilities.usage_page == USAGE_PAGE
        finally:
            self.kernel.CloseHandle(file)

    def start(self, function, buffer):
        """Starts a read or a write, which goes on by itself."""
        event = self.kernel.CreateEventW(None, True, False, None)
        operation = self.Overlapped(event=event)
        if not function(self.file, buffer, len(buffer), None, operation):
            error = ctypes.get_last_error()
            if error != self.PENDING:
                self.kernel.CloseHandle(event)
                raise ctypes.WinError(error)
        return operation

    def finish(self, operation, wait):
        """How many bytes went, or None if it is still going after `wait` ms."""
        if self.kernel.WaitForSingleObject(operation.event, wait) == self.TIMED_OUT:
            return None
        count = ctypes.c_uint32()
        done = self.kernel.GetOverlappedResult(self.file, operation, count, False)
        error = ctypes.get_last_error()
        self.kernel.CloseHandle(operation.event)
        if not done:
            raise ctypes.WinError(error)
        return count.value

    def write(self, report):
        # Kept if it never ends, as Windows still uses them.
        self.written = ctypes.create_string_buffer(report, len(report))
        self.writing = self.start(self.kernel.WriteFile, self.written)
        if self.finish(self.writing, self.WRITE_WAIT) is None:
            raise TimeoutError("the pad did not take a report")

    def read(self, wait):
        # One that has not ended is left for the next call, so no report is lost.
        if self.reading is None:
            self.reading = self.start(self.kernel.ReadFile, self.buffer)
        count = self.finish(self.reading, int(wait * 1000))
        if count is None:
            return None
        self.reading = None
        return bytes(self.buffer[:count])


SYSTEMS = {"linux": Linux, "darwin": Mac, "win32": Windows}


class Pad:
    def __init__(self):
        if sys.platform not in SYSTEMS:
            sys.exit("This runs on Linux, macOS, and Windows")
        self.hid = SYSTEMS[sys.platform]()
        self.number = 0

    def send(self, command, data=b""):
        self.number = self.number % 255 + 1
        body = bytes([command]) + data
        length = len(body) + 2
        packet = bytes([0xAA, 0x56, length, length ^ 0xFF, self.number])
        packet += body + (sum(body) & 0xFFFF).to_bytes(2, "little")
        self.packet = bytes([TO_PAD]) + packet.ljust(REPORT, b"\0")
        self.hid.write(self.packet)

    def ask(self, command, data=b"", wait=1.0, optional=False):
        """Sends a command and returns what the pad replies, or None when it
        does not answer one that is optional."""
        self.send(command, data)
        for attempt in range(4):
            if attempt:
                # The pad knows a packet it has had by its number.
                self.hid.write(self.packet)
            until = time.monotonic() + wait
            while (left := until - time.monotonic()) > 0:
                if (reply := self.hid.read(left)) is None:
                    break
                if reply[0] != FROM_PAD or reply[7:9] != bytes([self.number, command]):
                    continue
                if reply[9]:
                    sys.exit(f"The pad refused command {command:#x} ({reply[9]})")
                self.length = reply[3] - 6  # Without the reply's header and sum
                return reply[10:]
        if optional:
            return None
        sys.exit(f"The pad did not answer command {command:#x}. It still runs what it ran.")


def info(pad):
    reply = pad.ask(MODEL_INFO)
    model, version = reply[:10].rstrip(b"\0"), reply[12:22].rstrip(b"\0")
    built = pad.ask(BUILT).split(b"\0")[0]
    if model != MODEL:
        sys.exit(f"This is a {model.decode()}, not a V0 Ultra 8K")
    # Older firmware ignores the command, so it is not waited for as long.
    brick = pad.ask(BRICK_VERSION, wait=0.3, optional=True)
    print(f"Pad: {model.decode()}, {describe(brick and brick[: pad.length])}")
    # build.sh says when it built in UTC.
    zone = " UTC" if brick else ""
    print(f"Built {built.decode()}{zone} on Keychron's {version.decode()}")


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
    try:
        pad.send(SWITCH)
    except OSError:
        # It may restart before the computer hears that it was told to.
        print("The pad left as it was told to start. Check it with: flash.py info")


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
    try:
        main(sys.argv[1:])
    except OSError as error:
        sys.exit(f"\n{error}")
