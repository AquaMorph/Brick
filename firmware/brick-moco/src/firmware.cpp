#include "firmware.h"

#include "axes.h"
#include "hal/hal.h"
#include "motion.h"
#include "protocol.h"
#include "settings.h"
#include "stepper.h"

namespace firmware {

void setup() {
  hal::begin(board::kBaud);
  bool loaded = settings::load(settings::current);
  // The step generator first: it lets go of every pin, and the drivers
  // then take theirs.
  stepper::begin();
  axes::begin();
  motion::begin();
  protocol::begin(loaded);
}

void loop() {
  protocol::poll();
  motion::poll();
  protocol::events();
}

}  // namespace firmware
