// The controller's settings: its own, and each axis's driver, speed,
// acceleration, and soft limits (MF11). They are kept in EEPROM, so a rig
// describes itself to any host that opens it, and fall back to the board
// profile's when none were saved (MF12).
#pragma once

#include <stdint.h>

#include "boards/board.h"

namespace settings {

using board::kNoPin;

// Bytes each driver may keep of its own for an axis, such as its pins.
constexpr uint8_t kDriverData = 8;
// Longest names, without their terminating zero.
constexpr uint8_t kNameLength = 15;
constexpr uint8_t kUnitLength = 7;
// The furthest position an axis can be given, either way, in steps, so
// the distance between any two fits in 32 bits.
constexpr int32_t kTravel = 1000000000;
// A jog's longest time without being renewed.
constexpr uint16_t kJogTimeoutMax = 60000;
constexpr uint16_t kJogTimeoutMin = 100;
// The fastest acceleration offered, in steps a second squared.
constexpr uint32_t kAccelMax = 10000000;

struct Axis {
  // Its driver, as an index of drivers::kTypes; 0 is none.
  uint8_t driver;
  // The driver's own settings, as it lays them out.
  uint8_t data[kDriverData];
  // Top speed, in steps a second.
  uint32_t speed;
  // Acceleration and deceleration, in steps a second squared.
  uint32_t accel;
  // Soft limits: no move or jog takes the axis past them.
  int32_t min;
  int32_t max;
  // Steps to a unit, and the unit's name, for hosts to show positions in;
  // the firmware works only in steps.
  float scale;
  char unit[kUnitLength + 1];
  char name[kNameLength + 1];
};

struct Controller {
  // Tells two controllers on one computer apart.
  char name[kNameLength + 1];
  // How long a jog lasts without being renewed, in milliseconds (MF8).
  uint16_t jogTimeout;
};

struct References {
  // Absolute step counters wrap modulo 2^32. Only differences are signed.
  uint32_t zero[board::kAxes];
  uint32_t home[board::kAxes];
  uint8_t mask;
};

struct Settings {
  Controller controller;
  Axis axes[board::kAxes];
  // Appended so layout 1 can be loaded in place.
  uint16_t settleMs[board::kAxes];
  uint16_t backlash[board::kAxes];
  // How far a host's small and large buttons move the axis, in its unit; 0
  // leaves it to the host.
  float steps[board::kAxes][2];
  References references;
};

// The settings the firmware runs with.
extern Settings current;

// The board profile's settings.
void defaults(Settings& settings);

// Reads the saved settings. False when none were saved, or by a firmware
// laid out differently, or they are damaged; `settings` then holds the
// defaults.
bool load(Settings& settings);

// Saves the settings. False when the board's storage is too small.
bool save(const Settings& settings);

// Home and Zero are saved with the controller settings.
bool hasPoints();
void saveReferences();
bool home(uint8_t axis, int32_t& value);
void setHome(uint8_t axis, int32_t position);
void rebase(uint8_t axis, int32_t position);

// Copies a name that is valid: 0 to `length` letters, digits, '.', '_',
// or '-'. A lone '-' is the empty name. False, leaving `to` alone, for any
// other text.
bool copyName(char* to, const char* from, uint8_t length);

}  // namespace settings
