// The firmware's two entry points, called by the Arduino sketch, by the
// simulator, and by the tests.
#pragma once

namespace firmware {

// Starts the board, the axes, and the step generator, and says so.
void setup();

// One pass of the main loop: a request from the host, the planner, and
// the events of what moved.
void loop();

}  // namespace firmware
