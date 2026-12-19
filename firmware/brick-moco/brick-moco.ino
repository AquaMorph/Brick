// Brick MOCO firmware: drives the stepper motors of a motion control rig
// for Brick. Open this file in the Arduino IDE, pick the board in the
// Tools menu, and upload it. The firmware itself is in src/; see README.md.
#include "src/firmware.h"

void setup() { firmware::setup(); }

void loop() { firmware::loop(); }
