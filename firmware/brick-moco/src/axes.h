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
  // A shared pin the axes sharing it would drive to different levels, such
  // as an enable pin that is high to enable for one and low for another.
  kPinLevel,
  // A shared enable pin whose axes are powered differently, so sharing it
  // would change one of them unasked.
  kPower,
};

// Starts every axis's driver from the current settings, powered.
void begin();

// Ends every driver, letting its pins go, before the settings are
// replaced, as by `defaults`, and begin() starts them from the new ones.
void end();

// Whether two axes share an enable pin, and so are powered together.
bool shareEnable(uint8_t a, uint8_t b);

// Whether the axis has a driver, and whether it started.
bool configured(uint8_t axis);
bool ready(uint8_t axis);

// Whether the axis's motor is powered, and whether it can be unpowered.
bool enabled(uint8_t axis);
bool canDisable(uint8_t axis);

// Powers an axis's motor or lets it turn freely. Axes that share its
// enable pin follow it.
void enable(uint8_t axis, bool on);

// Gives an axis new settings, restarting its driver only if its pins or
// driver changed, so other settings never touch the pins. On a problem the
// old settings are kept, and `pin` is the pin at fault, if any.
Problem apply(uint8_t axis, const settings::Axis& next, uint8_t& pin);

}  // namespace axes
