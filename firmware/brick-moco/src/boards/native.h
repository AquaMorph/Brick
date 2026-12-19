// The simulated board (MF17): eight axes wired as the Teensy is, ticking at
// 20 kHz as the Uno and Teensy LC do.
#pragma once

namespace board {

constexpr char kName[] = "native";
constexpr uint8_t kAxes = 8;
constexpr uint32_t kTickHz = 20000;
constexpr uint32_t kBaud = 115200;
constexpr uint8_t kReserved[] = {0, 1};
constexpr AxisPins kPins[kAxes] = {
    {2, 3, kNoPin},   {4, 5, kNoPin},   {6, 7, kNoPin},   {8, 9, kNoPin},
    {14, 15, kNoPin}, {16, 17, kNoPin}, {18, 19, kNoPin}, {20, 21, kNoPin},
};

}  // namespace board
