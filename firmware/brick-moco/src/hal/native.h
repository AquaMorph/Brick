// A simulated board, built for the computer the firmware is developed on,
// so the tests and the simulator run the same firmware as a real board
// (MF17). Time passes only when the test or simulator advances it, and the
// tick interrupt runs then, between passes of the main loop.
#pragma once

#include <stdint.h>

#include <string>

namespace hal {

class OutputPin {
 public:
  bool attach(uint8_t pin, bool level);
  void detach();
  void forget();
  bool attached() const { return pin_ != kNone; }
  uint8_t pin() const { return pin_; }
  void high();
  void low();
  void write(bool level) {
    if (level) {
      high();
    } else {
      low();
    }
  }

 private:
  static constexpr uint8_t kNone = 0xFF;
  uint8_t pin_ = kNone;
};

// What tests and the simulator can see and do to the simulated board.
namespace native {

// The simulated board's pins: 0 to kPins - 1.
constexpr uint8_t kPins = 64;

// Runs the tick interrupt `ticks` times, as often as it was started, with
// the clock following. Without a ticker, moves the clock by the time the
// ticks would take at 20 kHz.
void advanceTicks(uint32_t ticks);

// Ticks the interrupt has run since the board started.
uint64_t ticks();

// Bytes as though the host sent them.
void feed(const std::string& text);

// Whether bytes fed are still waiting to be read.
bool inputWaiting();

// Everything the firmware sent since the last call.
std::string takeOutput();

// A pin's level, and whether it is an output.
bool level(uint8_t pin);
bool output(uint8_t pin);
// How many times a pin has stopped being an output since power on, so a
// test sees a pin let go even for a moment.
uint32_t releases(uint8_t pin);

// Called on every change of an output's level, with the tick it changed
// on; null to stop.
using EdgeHook = void (*)(uint8_t pin, bool level, uint64_t tick);
void onEdge(EdgeHook hook);

// Turns the board off and on again: pins, serial, clock, and ticker are
// cleared. Storage is kept, as EEPROM is, unless it is erased too.
void powerCycle(bool eraseStorage);

// The simulated EEPROM, for tests that corrupt it.
uint8_t* storage();

}  // namespace native

}  // namespace hal
