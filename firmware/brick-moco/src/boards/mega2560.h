// Arduino Mega 2560, wired as a RAMPS 1.4 board is for its five drivers.
// Axes 6 to 8 start without a driver; give them pins with `config`.
#pragma once

namespace board {

constexpr char kName[] = "mega2560";
constexpr uint8_t kAxes = 8;
// Counted from the compiled code, a tick takes about 110 processor cycles,
// plus about 40 for each moving axis and 25 for each pulse edge, and the
// tick that starts a segment about 50 more and 35 for each axis turning.
// The worst tick, starting a segment that turns all eight axes while their
// pulses end, takes about 1100 cycles, so the Mega ticks at 12 kHz, with
// 1333 cycles a tick, and eight axes at top speed (5800 steps a second)
// leave the main loop the time it needs to plan them.
constexpr uint32_t kTickHz = 12000;
constexpr uint32_t kBaud = 115200;
// The serial port.
constexpr uint8_t kReserved[] = {0, 1};
constexpr AxisPins kPins[kAxes] = {
    {54, 55, 38},  // X: A0, A1, D38
    {60, 61, 56},  // Y: A6, A7, A2
    {46, 48, 62},  // Z: D46, D48, A8
    {26, 28, 24},  // E0
    {36, 34, 30},  // E1
    {kNoPin, kNoPin, kNoPin},
    {kNoPin, kNoPin, kNoPin},
    {kNoPin, kNoPin, kNoPin},
};

}  // namespace board
