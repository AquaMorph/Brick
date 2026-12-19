// What drives an axis's motor (MF16). A driver is a table of functions,
// listed once in kTypes, and keeps its settings for an axis in the axis's
// eight bytes of driver data, laid out as it likes. The rest of the
// firmware moves axes in steps and never knows which driver an axis has.
//
// The drivers so far take a step pulse for each step and a direction
// level, as stepper drivers such as the TMC2209 do on their STEP and DIR
// pins, and attach their pins to the step generator in begin(). A driver
// that is told positions instead, such as a hobby servo's, would take the
// end of each 5 ms segment from the step generator (MF16).
#pragma once

#include <stdint.h>

#include "../text.h"

namespace drivers {

// A driver's answer to a setting it was given.
enum class Setting : uint8_t {
  // Taken.
  kSet,
  // Not one of its settings.
  kUnknown,
  // One of its settings, with a value it cannot take.
  kInvalid,
};

// A pin a driver uses, for the check that no two axes use one pin.
struct Pin {
  uint8_t pin;
  // Whether axes may share it, as a board's one enable pin is shared by its
  // drivers. Axes that share a pin are enabled and disabled together.
  bool shared;
  // For a shared pin, the level it is driven to while the motor is
  // powered: axes may share it only if they agree.
  bool activeHigh;
};

struct Type {
  // Its name in `config`, as in driver=stepdir.
  text::Text name;
  // Its settings for `axis` when an axis is given this driver: the board
  // profile's pins for it, or none.
  void (*defaults)(uint8_t axis, uint8_t* data);
  // The pins its settings use, at most 4. Returns how many. A pin it needs
  // but has none for is listed as board::kNoPin, so the change is refused
  // before anything is let go.
  uint8_t (*pins)(const uint8_t* data, Pin* pins);
  // Takes its pins and readies the motor, powered or not as `on` says,
  // with each pin at its level from the start. False when the settings
  // cannot work, such as with a pin missing.
  bool (*begin)(uint8_t axis, const uint8_t* data, bool on);
  // Lets the pins go, leaving alone a shared pin another axis still uses.
  void (*end)(uint8_t axis, const uint8_t* data);
  // Powers the motor, or lets it turn freely.
  void (*enable)(uint8_t axis, const uint8_t* data, bool on);
  // Whether it can let the motor turn freely, as with an enable pin.
  bool (*canDisable)(const uint8_t* data);
  // Takes one of its settings from `config`.
  Setting (*set)(uint8_t* data, const char* key, const char* value);
  // Writes its settings in the reply to `config`, as key=value fields.
  void (*print)(const uint8_t* data);
};

// The drivers, by the index an axis's settings keep.
extern const Type* const kTypes[];
extern const uint8_t kTypeCount;

// Their indexes. Each stays the same once released, since saved settings
// name drivers by it.
constexpr uint8_t kNone = 0;
constexpr uint8_t kStepDir = 1;

// The driver at `index`, or none past the end.
const Type& type(uint8_t index);

// The index of the driver named `name`, or -1.
int8_t find(const char* name);

}  // namespace drivers
