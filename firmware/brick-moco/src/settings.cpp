#include "settings.h"
#include "stepper.h"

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
constexpr uint16_t kLayout = 5;

struct Header {
  uint32_t magic;
  uint16_t layout;
  uint16_t size;
  uint8_t axes;
  uint8_t reserved;
  uint16_t crc;
};

// CRC-16/CCITT-FALSE.
uint16_t crc16(const void* data, size_t length, uint16_t crc = 0xFFFF) {
  const uint8_t* bytes = static_cast<const uint8_t*>(data);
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

// One axis's settings with no driver.
void clearAxis(Axis& axis) {
  memset(&axis, 0, sizeof axis);
  memset(axis.data, kNoPin, sizeof axis.data);
  axis.speed = 2000;
  axis.accel = 4000;
  axis.min = -kTravel;
  axis.max = kTravel;
  axis.scale = 1.0f;
}

constexpr size_t kPrefix = offsetof(Settings, references);
size_t savedBytes;
uint16_t savedCrc;

void defaultAxis(uint8_t axis, Axis& a) {
  clearAxis(a);
  if (board::kPins[axis].step != kNoPin) {
    a.driver = drivers::kStepDir;
    drivers::type(a.driver).defaults(axis, a.data);
  }
}
}  // namespace

void defaults(Settings& settings) {
  // Zeroed first, so the padding between fields is the same every time and
  // the CRC of two equal settings is equal.
  memset(&settings, 0, sizeof settings);
  settings.controller.jogTimeout = 1000;
  for (uint8_t axis = 0; axis < board::kAxes; axis++) {
    Axis& a = settings.axes[axis];
    defaultAxis(axis, a);
  }
}

bool load(Settings& settings) {
  savedBytes = 0;
  Header header;
  if (hal::storageSize() < sizeof header + sizeof settings) {
    defaults(settings);
    return false;
  }
  hal::storageRead(0, &header, sizeof header);
  bool legacy = header.layout == 1 && header.size == offsetof(Settings, settleMs);
  legacy |= header.layout == 2 && header.size == offsetof(Settings, backlash);
  legacy |= header.layout == 3 && header.size == offsetof(Settings, steps);
  // Layout 4 had the references where the steps are now.
  bool moved = header.layout == 4 && header.size == offsetof(Settings, steps) + sizeof(References);
  bool valid = header.layout == kLayout && header.size == sizeof settings;
  if (header.magic != kMagic || (!legacy && !moved && !valid) ||
      header.axes != board::kAxes) {
    defaults(settings);
    return false;
  }
  // Read in place: an Uno has no room for a second copy.
  memset(&settings.references, 0, sizeof settings.references);
  memset(settings.steps, 0, sizeof settings.steps);
  memset(settings.backlash, 0, sizeof settings.backlash);
  memset(settings.settleMs, 0, sizeof settings.settleMs);
  size_t first = moved ? offsetof(Settings, steps) : header.size;
  hal::storageRead(sizeof header, &settings, first);
  uint16_t crc = crc16(&settings, first);
  if (moved) {
    hal::storageRead(sizeof header + first, &settings.references, sizeof settings.references);
    crc = crc16(&settings.references, sizeof settings.references, crc);
  }
  if (crc != header.crc) {
    defaults(settings);
    return false;
  }
  savedBytes = first;
  savedCrc = crc16(&settings, kPrefix);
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

// Both save paths use the same layout. Cache the CRC of the saved prefix
// so a point change never commits unrelated edits in RAM.
static void writeReferences(const References& refs) {
  Header header = {kMagic, kLayout, sizeof(Settings), board::kAxes, 0,
                   crc16(&refs, sizeof refs, savedCrc)};
  hal::storageWrite(sizeof header + kPrefix, &refs, sizeof refs);
  hal::storageWrite(0, &header, sizeof header);
  savedBytes = sizeof(Settings);
}

bool save(const Settings& settings) {
  if (!hasPoints()) return false;
  hal::storageWrite(sizeof(Header), &settings, kPrefix);
  savedCrc = crc16(&settings, kPrefix);
  writeReferences(settings.references);
  return true;
}

void saveReferences() {
  if (!hasPoints()) return;
  // Build a factory prefix one axis at a time on a blank board. An Uno
  // cannot hold a second Settings. Older layouts only need zero extension.
  if (!savedBytes) {
    Controller controller;
    memset(&controller, 0, sizeof controller);
    controller.jogTimeout = 1000;
    hal::storageWrite(sizeof(Header), &controller, sizeof controller);
    savedBytes = sizeof controller;
    for (uint8_t i = 0; i < board::kAxes; ++i) {
      Axis axis;
      defaultAxis(i, axis);
      hal::storageWrite(sizeof(Header) + offsetof(Settings, axes) + i * sizeof axis,
                        &axis, sizeof axis);
    }
    const uint8_t zero = 0;
    while (savedBytes < offsetof(Settings, axes)) {
      hal::storageWrite(sizeof(Header) + savedBytes++, &zero, 1);
    }
    savedBytes = offsetof(Settings, settleMs);
  }
  if (savedBytes < kPrefix) {
    const uint8_t zero = 0;
    while (savedBytes < kPrefix) {
      hal::storageWrite(sizeof(Header) + savedBytes++, &zero, 1);
    }
    savedCrc = 0xffff;
    for (size_t i = 0; i < kPrefix; ++i) {
      uint8_t byte;
      hal::storageRead(sizeof(Header) + i, &byte, 1);
      savedCrc = crc16(&byte, 1, savedCrc);
    }
  }
  writeReferences(current.references);
}

bool hasPoints() {
  return hal::storageSize() >= sizeof(Header) + sizeof(Settings);
}

bool home(uint8_t axis, int32_t& value) {
  const References& refs = current.references;
  value = static_cast<int32_t>(refs.home[axis] - refs.zero[axis]);
  return (refs.mask & (1u << axis)) != 0;
}

void setHome(uint8_t axis, int32_t position) {
  References& refs = current.references;
  refs.home[axis] = refs.zero[axis] + static_cast<uint32_t>(position);
  refs.mask |= 1u << axis;
}

void rebase(uint8_t axis, int32_t position) {
  current.references.zero[axis] += static_cast<uint32_t>(stepper::position(axis)) - position;
  stepper::setPosition(axis, position);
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
