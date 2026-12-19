// The list of drivers. A new driver is written in a file of its own beside
// this one, declared below, and added to the end of kTypes, so the drivers
// before it keep their indexes (MF16).
#include "driver.h"

namespace drivers {

// stepdir.cpp
extern const Type kStepDirType;

namespace {

void noDefaults(uint8_t, uint8_t*) {}
uint8_t noPins(const uint8_t*, Pin*) { return 0; }
bool noBegin(uint8_t, const uint8_t*, bool) { return true; }
void noEnd(uint8_t, const uint8_t*) {}
void noEnable(uint8_t, const uint8_t*, bool) {}
bool noDisable(const uint8_t*) { return false; }
Setting noSettings(uint8_t*, const char*, const char*) { return Setting::kUnknown; }
void noPrint(const uint8_t*) {}

const char kNoneName[] TEXT_STORED = "none";

// An axis nothing is wired to.
const Type kNoneType = {
    text::stored(kNoneName), noDefaults, noPins, noBegin, noEnd,
    noEnable, noDisable, noSettings, noPrint,
};

}  // namespace

const Type* const kTypes[] = {
    &kNoneType,     // kNone
    &kStepDirType,  // kStepDir
};

const uint8_t kTypeCount = sizeof kTypes / sizeof kTypes[0];

const Type& type(uint8_t index) { return index < kTypeCount ? *kTypes[index] : kNoneType; }

int8_t find(const char* name) {
  for (uint8_t i = 0; i < kTypeCount; i++) {
    if (text::same(name, kTypes[i]->name)) {
      return static_cast<int8_t>(i);
    }
  }
  return -1;
}

}  // namespace drivers
