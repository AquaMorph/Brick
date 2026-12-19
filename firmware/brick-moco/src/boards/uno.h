// Arduino Uno, wired as the Arduino CNC Shield V3 is, so StepStick drivers
// such as the TMC2209, A4988, and DRV8825 plug straight in. The shield's
// enable pin, 8, is shared by its four drivers.
#pragma once

namespace board {

constexpr char kName[] = "uno";
constexpr uint8_t kAxes = 4;
// Counted from the compiled code, a tick takes about 140 processor cycles,
// plus about 40 for each moving axis and 25 for each pulse edge. Four axes
// at top speed take about 55% of the 16 MHz processor, and the main loop
// has the rest.
constexpr uint32_t kTickHz = 20000;
constexpr uint32_t kBaud = 115200;
// The serial port.
constexpr uint8_t kReserved[] = {0, 1};
constexpr AxisPins kPins[kAxes] = {
    {2, 5, 8},    // X
    {3, 6, 8},    // Y
    {4, 7, 8},    // Z
    {12, 13, 8},  // A, with the shield's jumpers set to clone it to D12/D13
};

}  // namespace board
