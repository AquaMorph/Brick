#include "harness.h"

#include <map>

#include "../../src/boards/board.h"
#include "../../src/firmware.h"
#include "../../src/hal/hal.h"

namespace harness {

namespace {

constexpr uint32_t kTicksAMs = board::kTickHz / 1000;

std::string pending;
std::vector<std::string> eventLines;
// The first event waitFor has not returned or passed over.
size_t unread = 0;
std::vector<std::string> replies;
PinLog logs[hal::native::kPins];
std::vector<std::string> problems;
// Each watched direction pin's step pin.
std::map<uint8_t, uint8_t> stepOf;
std::map<uint8_t, uint8_t> dirOf;

void edge(uint8_t pin, bool level, uint64_t tick) {
  PinLog& log = logs[pin];
  if (level) {
    log.rises++;
    log.lastRise = tick;
    // The first two million, which the tests that look at them stay within,
    // so hour long moves keep memory in bounds.
    if (log.riseTicks.size() < 2000000) {
      log.riseTicks.push_back(tick);
    }
  } else {
    log.lastFall = tick;
  }
  log.high = level;
  auto step = dirOf.find(pin);
  if (step != dirOf.end()) {
    // A step pin: high for a tick, low for at least one, and its DIR set at
    // least a tick before it rises.
    const PinLog& dir = logs[step->second];
    if (level) {
      if (log.lastFall != 0 && tick - log.lastFall < 1) {
        problems.push_back("pin " + std::to_string(pin) + " low for under a tick");
      }
      if (dir.lastChange != 0 && tick - dir.lastChange < 1) {
        problems.push_back("pin " + std::to_string(pin) + " rose as its DIR changed");
      }
    } else if (tick - log.lastRise < 1) {
      problems.push_back("pin " + std::to_string(pin) + " high for under a tick");
    }
  }
  auto dirStep = stepOf.find(pin);
  if (dirStep != stepOf.end()) {
    const PinLog& stepLog = logs[dirStep->second];
    if (stepLog.high || (stepLog.rises > 0 && tick - stepLog.lastRise < 1)) {
      problems.push_back("DIR pin " + std::to_string(pin) + " changed during a pulse");
    }
  }
  log.lastChange = tick;
}

void collect() {
  pending += hal::native::takeOutput();
  size_t end;
  while ((end = pending.find("\r\n")) != std::string::npos) {
    std::string line = pending.substr(0, end);
    pending.erase(0, end + 2);
    if (!line.empty() && line[0] == '!') {
      eventLines.push_back(line);
    } else {
      replies.push_back(line);
    }
  }
}

// One millisecond of the board, then a pass of the main loop.
void step() {
  hal::native::advanceTicks(kTicksAMs);
  firmware::loop();
  collect();
}

}  // namespace

std::string boot(bool keepStorage) {
  hal::native::powerCycle(!keepStorage);
  pending.clear();
  eventLines.clear();
  replies.clear();
  problems.clear();
  stepOf.clear();
  dirOf.clear();
  for (PinLog& log : logs) {
    log = PinLog();
  }
  hal::native::onEdge(edge);
  firmware::setup();
  collect();
  unread = eventLines.size();
  return eventLines.empty() ? "" : eventLines.back();
}

std::string request(const std::string& line) {
  replies.clear();
  hal::native::feed(line + "\n");
  for (int i = 0; i < 1000 && replies.empty(); i++) {
    firmware::loop();
    collect();
    if (replies.empty()) {
      step();
    }
  }
  return replies.empty() ? "" : replies.front();
}

void run(uint32_t ms) {
  for (uint32_t i = 0; i < ms; i++) {
    step();
  }
}

std::string waitFor(const std::string& prefix, uint32_t ms) {
  for (uint32_t i = 0; i <= ms; i++) {
    for (; unread < eventLines.size(); unread++) {
      if (eventLines[unread].compare(0, prefix.size(), prefix) == 0) {
        return eventLines[unread++];
      }
    }
    if (i < ms) {
      step();
    }
  }
  return "";
}

const std::vector<std::string>& events() { return eventLines; }

const PinLog& pin(uint8_t pin) { return logs[pin]; }

const std::vector<std::string>& timingProblems() { return problems; }

void watchAxis(uint8_t step, uint8_t dir) {
  stepOf[dir] = step;
  dirOf[step] = dir;
}

std::string field(const std::string& line, const std::string& key) {
  std::string needle = " " + key + "=";
  size_t at = line.find(needle);
  if (at == std::string::npos) {
    return "";
  }
  size_t start = at + needle.size();
  size_t end = line.find(' ', start);
  return line.substr(start, end == std::string::npos ? std::string::npos : end - start);
}

}  // namespace harness
