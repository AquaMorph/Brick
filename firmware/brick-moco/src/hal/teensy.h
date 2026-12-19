// The hardware layer of the Teensy LC, 3.x, and 4.x boards.
#pragma once

#include <stdint.h>

namespace hal {

#if defined(__IMXRT1062__)
// Teensy 4: a set and a clear register for each 32-bit GPIO port.
using PinRegister = volatile uint32_t;
using PinMask = uint32_t;
#else
// Teensy 3: a bit-band byte for each pin, written with 1. Teensy LC: the
// port's set and clear registers, written a byte at a time.
using PinRegister = volatile uint8_t;
using PinMask = uint8_t;
#endif

class OutputPin {
 public:
  // Claims `pin` as an output at `level`, set before the pin starts
  // driving, so it never shows another level first. False when the board
  // has no such pin.
  bool attach(uint8_t pin, bool level);
  // Gives the pin back as an input at the next hal::releasePins(), still
  // driving it until then, so a pin let go and taken again, as when a
  // driver restarts with the same pins, never floats.
  void detach();
  // Lets the pin go without changing it, for a pin another OutputPin
  // still drives.
  void forget();
  bool attached() const { return pin_ != kNone; }
  uint8_t pin() const { return pin_; }

  // The set and clear registers change only this pin, so these are safe
  // from the interrupt and the main loop alike.
  __attribute__((always_inline)) void high() { *set_ = mask_; }
  __attribute__((always_inline)) void low() { *clear_ = mask_; }
  void write(bool level) {
    if (level) {
      high();
    } else {
      low();
    }
  }

 private:
  static constexpr uint8_t kNone = 0xFF;
  // A detached pin writes here, so the interrupt never needs to check.
  static PinRegister sink_;
  PinRegister* set_ = &sink_;
  PinRegister* clear_ = &sink_;
  PinMask mask_ = 0;
  uint8_t pin_ = kNone;
};

}  // namespace hal
