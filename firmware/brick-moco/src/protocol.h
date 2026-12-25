// The MOCO protocol (MF3 to MF12, and MF19): lines of text from the host, a reply to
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

// Reads what the host sent into the line buffer, up to the end of one
// request, so the serial port's small buffer never fills while the request
// waits for the motion queue (MF15). Cheap: called on every pass.
void receive();

// Answers the request read, if a whole one is.
void answer();

// Whether the request read is a `halt` or `stop`, which is answered at
// once, even while the motion queue is low (MF9).
bool urgent();

// Sends one event of motion that ended or met a limit, if one waits, so
// the planner runs between them. True if it sent one.
bool event();

// Sends every event waiting.
void events();

// Whether the event that ends a motion waits to be sent, which must go
// before a request that could start another.
bool ending();

// Whether a request read waits for its answer, or an event to be sent.
bool waiting();

// Whether the request read has waited for the motion queue as long as it
// may.
bool overdue();

// Whether a halt or stop has come in behind the request read, which is
// then answered at once so the halt or stop can be.
bool urgentBehind();

}  // namespace protocol
