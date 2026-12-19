// Runs the firmware on the simulated board for the tests: requests in,
// replies and events out, and every edge of every pin watched.
#pragma once

#include <stdint.h>

#include <string>
#include <vector>

namespace harness {

// Turns the board off and on and starts the firmware, with its EEPROM
// erased unless `keepStorage`. Returns the ready event.
std::string boot(bool keepStorage = false);

// Sends `line` and runs the board until the reply to it comes. Returns the
// reply, without its line ending.
std::string request(const std::string& line);

// Runs the board for `ms`.
void run(uint32_t ms);

// The next event starting with `prefix` that this has not yet returned,
// running the board for up to `ms` until it comes. Events before it are
// passed over. Returns "" if none came.
std::string waitFor(const std::string& prefix, uint32_t ms = 120000);

// Events sent since boot, in order.
const std::vector<std::string>& events();

// Each pin's rising edges, and the problems seen in the pulse timing of
// the axes' step and direction pins since boot (MF15).
// Rises are counted without end; the ticks of only the first two million kept.
struct PinLog {
  std::vector<uint64_t> riseTicks;
  uint64_t rises = 0;
  uint64_t lastRise = 0;
  uint64_t lastFall = 0;
  uint64_t lastChange = 0;
  bool high = false;
};
const PinLog& pin(uint8_t pin);
const std::vector<std::string>& timingProblems();

// Watches `step` and `dir` as an axis's pins, for the timing checks.
void watchAxis(uint8_t step, uint8_t dir);

// The value of `key` in a line of key=value words, or "" without it.
std::string field(const std::string& line, const std::string& key);

}  // namespace harness
