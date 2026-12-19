// The MOCO protocol (MF3 to MF12): lines of text from the host, a reply to
// each, and events when motion ends.
#pragma once

#include <stdint.h>

namespace protocol {

// Raised only when a change would break a host written for the one before
// (MF14).
constexpr uint8_t kVersion = 1;

// The longest request taken, without its line ending.
constexpr uint8_t kLineLength = 120;

// Starts with no request half read, and sends the event that says the
// controller started and whether it found saved settings.
void begin(bool loaded);

// Reads what the host sent, answering a request once its line ends. Takes
// at most one request a call, so the motion planner runs between them.
void poll();

// Sends the events of motion that ended or met a limit.
void events();

}  // namespace protocol
