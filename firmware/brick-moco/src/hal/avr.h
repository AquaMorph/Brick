// The hardware layer of the AVR boards: the Arduino Uno and Mega 2560.
#pragma once

#include <stdint.h>

namespace hal {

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

  // From the tick interrupt, or under an InterruptLock: a port is shared by
  // eight pins, and setting one is a read, a change, and a write. Always
  // inlined, as a call from the interrupt costs more than the write.
  __attribute__((always_inline)) void high() { *port_ |= mask_; }
  __attribute__((always_inline)) void low() { *port_ &= static_cast<uint8_t>(~mask_); }

  // From the main loop.
  void write(bool level);

 private:
  static constexpr uint8_t kNone = 0xFF;
  // A detached pin writes here, so the interrupt never needs to check.
  static volatile uint8_t sink_;
  volatile uint8_t* port_ = &sink_;
  uint8_t mask_ = 0;
  uint8_t pin_ = kNone;
};

}  // namespace hal
