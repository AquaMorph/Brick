// Picks the board profile from what the compiler was asked to build for, so
// the Arduino IDE needs only the board picked in its Tools menu (MF2).
//
// A profile sets, in namespace board:
//   kName       the board's name in `info`, lower case, no spaces
//   kAxes       how many axes it drives, 1 to 8
//   kTickHz     how often the step generator's interrupt runs (MF15)
//   kBaud       the serial port's speed, where it has one
//   kReserved   pins no axis may use, such as the serial port's
//   kPins       each axis's default step, direction, and enable pins
#pragma once

#include <stdint.h>

namespace board {

// No pin, as an axis without an enable pin has.
constexpr uint8_t kNoPin = 0xFF;

// An axis's pins before the user changes them. An axis whose step pin is
// kNoPin starts without a driver.
struct AxisPins {
  uint8_t step;
  uint8_t dir;
  uint8_t enable;
};

}  // namespace board

#if defined(BRICK_MOCO_NATIVE)
#include "native.h"
#elif defined(__AVR_ATmega328P__)
#include "uno.h"
#elif defined(__AVR_ATmega2560__)
#include "mega2560.h"
#elif defined(TEENSYDUINO) && (defined(__IMXRT1062__) || defined(__MK20DX256__) || \
                               defined(__MK64FX512__) || defined(__MK66FX1M0__) || \
                               defined(__MKL26Z64__))
#include "teensy.h"
#else
#error "Brick MOCO has no profile for this board. See Adding a Board in the README."
#endif

static_assert(board::kAxes >= 1 && board::kAxes <= 8, "a board drives 1 to 8 axes");
static_assert(sizeof(board::kPins) / sizeof(board::kPins[0]) == board::kAxes,
              "a board gives pins for each axis");
static_assert(board::kTickHz >= 8000 && board::kTickHz <= 200000,
              "the tick rate is 8 to 200 kHz");
static_assert(board::kTickHz % 200 == 0, "a 5 ms segment is a whole number of ticks");
