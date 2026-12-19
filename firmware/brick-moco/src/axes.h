// The axes' drivers: starting them from the settings, powering them, and
// changing an axis's settings without two axes ever claiming one pin.
#pragma once

#include <stdint.h>

#include "settings.h"

namespace axes {

// Why new settings could not be used.
enum class Problem : uint8_t {
  kNone,
  // A pin another axis uses, and does not share.
  kPinTaken,
  // A pin the board keeps for itself, such as its serial port's.
  kPinReserved,
  // The driver could not start, such as without a step pin, or with a pin
  // the board lacks.
  kDriver,
};

// Starts every axis's driver from the current settings, powered.
void begin();

// Ends every driver and starts them again, as after the settings are put
// back to their defaults.
void restart();

// Whether the axis has a driver, and whether it started.
bool configured(uint8_t axis);
bool ready(uint8_t axis);

// Whether the axis's motor is powered, and whether it can be unpowered.
bool enabled(uint8_t axis);
bool canDisable(uint8_t axis);

// Powers an axis's motor or lets it turn freely. Axes that share its
// enable pin follow it.
void enable(uint8_t axis, bool on);

// Gives an axis new settings, restarting its driver. On a problem the old
// settings are kept, and `pin` is the pin at fault, if any.
Problem apply(uint8_t axis, const settings::Axis& next, uint8_t& pin);

}  // namespace axes
