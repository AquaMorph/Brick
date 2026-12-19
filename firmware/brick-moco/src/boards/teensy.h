// Teensy LC, 3.2, 3.5, 3.6, 4.0, and 4.1. Each step pin is even and its
// direction pin the next one up, with no enable pins, so one wiring fits
// every Teensy. USB serial ignores the baud rate.
#pragma once

namespace board {

#if defined(ARDUINO_TEENSY41)
constexpr char kName[] = "teensy41";
#elif defined(ARDUINO_TEENSY_MICROMOD)
constexpr char kName[] = "teensymm";
#elif defined(__IMXRT1062__)
constexpr char kName[] = "teensy40";
#elif defined(__MK66FX1M0__)
constexpr char kName[] = "teensy36";
#elif defined(__MK64FX512__)
constexpr char kName[] = "teensy35";
#elif defined(__MK20DX256__)
constexpr char kName[] = "teensy32";
#else
constexpr char kName[] = "teensylc";
#endif

constexpr uint8_t kAxes = 8;

// At its default clock, each Teensy has at least 2400 processor cycles a
// tick: 48 MHz at 20 kHz on the LC, up to 600 MHz at 100 kHz on a 4.x.
// That is several times what the tick takes with eight axes stepping.
// Picking a slower clock in the Arduino IDE's Tools menu shrinks it.
#if defined(__IMXRT1062__)
constexpr uint32_t kTickHz = 100000;
#elif defined(__MK66FX1M0__) || defined(__MK64FX512__)
constexpr uint32_t kTickHz = 50000;
#elif defined(__MK20DX256__)
constexpr uint32_t kTickHz = 40000;
#else
constexpr uint32_t kTickHz = 20000;
#endif

constexpr uint32_t kBaud = 115200;
// USB serial uses no pins.
constexpr uint8_t kReserved[] = {kNoPin};
constexpr AxisPins kPins[kAxes] = {
    {2, 3, kNoPin},   {4, 5, kNoPin},   {6, 7, kNoPin},   {8, 9, kNoPin},
    {14, 15, kNoPin}, {16, 17, kNoPin}, {18, 19, kNoPin}, {20, 21, kNoPin},
};

}  // namespace board
