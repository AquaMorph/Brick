#include "settings.h"

#include <stddef.h>
#include <string.h>

#include "drivers/driver.h"
#include "hal/hal.h"

namespace settings {

Settings current;

namespace {

// "BMOC", read as a little-endian number.
constexpr uint32_t kMagic = 0x434F4D42;
// Raised whenever Settings is laid out differently, so a firmware never
// reads another's settings as its own (MF12).
constexpr uint16_t kLayout = 3;

struct Header {
  uint32_t magic;
  uint16_t layout;
  uint16_t size;
  uint8_t axes;
  uint8_t reserved;
  uint16_t crc;
};

// CRC-16/CCITT-FALSE.
uint16_t crc16(const void* data, size_t length) {
  const uint8_t* bytes = static_cast<const uint8_t*>(data);
  uint16_t crc = 0xFFFF;
  for (size_t i = 0; i < length; i++) {
    crc ^= static_cast<uint16_t>(bytes[i]) << 8;
    for (uint8_t bit = 0; bit < 8; bit++) {
      crc = (crc & 0x8000) != 0 ? static_cast<uint16_t>((crc << 1) ^ 0x1021)
                                : static_cast<uint16_t>(crc << 1);
    }
  }
  return crc;
}

bool nameCharacter(char c) {
  return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9') ||
         c == '.' || c == '_' || c == '-';
}

}  // namespace

void clearAxis(Axis& axis) {
  memset(&axis, 0, sizeof axis);
  axis.driver = 0;
  memset(axis.data, kNoPin, sizeof axis.data);
  axis.speed = 2000;
  axis.accel = 4000;
  axis.min = -kTravel;
  axis.max = kTravel;
  axis.scale = 1.0f;
}

void defaults(Settings& settings) {
  // Zeroed first, so the padding between fields is the same every time and
  // the CRC of two equal settings is equal.
  memset(&settings, 0, sizeof settings);
  settings.controller.jogTimeout = 1000;
  for (uint8_t axis = 0; axis < board::kAxes; axis++) {
    Axis& a = settings.axes[axis];
    clearAxis(a);
    if (board::kPins[axis].step != kNoPin) {
      a.driver = drivers::kStepDir;
      drivers::type(a.driver).defaults(axis, a.data);
    }
  }
}

bool load(Settings& settings) {
  Header header;
  if (hal::storageSize() < sizeof header + sizeof settings) {
    defaults(settings);
    return false;
  }
  hal::storageRead(0, &header, sizeof header);
  bool legacy = header.layout == 1 && header.size == offsetof(Settings, settleMs);
  legacy |= header.layout == 2 && header.size == offsetof(Settings, backlash);
  bool valid = header.layout == kLayout && header.size == sizeof settings;
  if (header.magic != kMagic || (!legacy && !valid) ||
      header.axes != board::kAxes) {
    defaults(settings);
    return false;
  }
  // Read in place: an Uno has no room for a second copy.
  memset(settings.backlash, 0, sizeof settings.backlash);
  memset(settings.settleMs, 0, sizeof settings.settleMs);
  hal::storageRead(sizeof header, &settings, header.size);
  if (crc16(&settings, header.size) != header.crc) {
    defaults(settings);
    return false;
  }
  // Text from storage is ended, whatever it holds.
  settings.controller.name[kNameLength] = '\0';
  for (uint8_t axis = 0; axis < board::kAxes; axis++) {
    settings.axes[axis].name[kNameLength] = '\0';
    settings.axes[axis].unit[kUnitLength] = '\0';
    if (settings.axes[axis].driver >= drivers::kTypeCount) {
      clearAxis(settings.axes[axis]);
    }
  }
  return true;
}

bool save(const Settings& settings) {
  Header header;
  if (hal::storageSize() < sizeof header + sizeof settings) {
    return false;
  }
  header.magic = kMagic;
  header.layout = kLayout;
  header.size = sizeof settings;
  header.axes = board::kAxes;
  header.reserved = 0;
  header.crc = crc16(&settings, sizeof settings);
  hal::storageWrite(sizeof header, &settings, sizeof settings);
  hal::storageWrite(0, &header, sizeof header);
  return true;
}

bool copyName(char* to, const char* from, uint8_t length) {
  if (strcmp(from, "-") == 0) {
    to[0] = '\0';
    return true;
  }
  size_t size = strlen(from);
  // Nothing is a missing value, not none, which is `-` (MF6).
  if (size == 0 || size > length) {
    return false;
  }
  for (size_t i = 0; i < size; i++) {
    if (!nameCharacter(from[i])) {
      return false;
    }
  }
  memcpy(to, from, size + 1);
  return true;
}

}  // namespace settings
