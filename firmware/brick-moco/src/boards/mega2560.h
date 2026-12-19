// Arduino Mega 2560, wired as a RAMPS 1.4 board is for its five drivers.
// Axes 6 to 8 start without a driver; give them pins with `config`.
#pragma once

namespace board {

constexpr char kName[] = "mega2560";
constexpr uint8_t kAxes = 8;
// Counted from the compiled code, a tick takes about 140 processor cycles,
// plus about 40 for each moving axis and 25 for each pulse edge. At 16 kHz,
// eight axes at top speed (7800 steps a second) take about 70% of the
// 16 MHz processor. At the Uno's 20 kHz they would take 85%, too much to
// be sure the main loop keeps the queue full.
constexpr uint32_t kTickHz = 16000;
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
