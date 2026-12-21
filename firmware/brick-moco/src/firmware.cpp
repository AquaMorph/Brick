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
  // Assume the rig was parked at Home. No movement on startup.
  for (uint8_t axis = 0; axis < board::kAxes; ++axis) {
    int32_t home;
    if (settings::home(axis, home) && home >= -settings::kTravel && home <= settings::kTravel) {
      stepper::setPosition(axis, home);
    }
  }
  motion::begin();
  motion::resync();
  protocol::begin(loaded);
  hal::onWait(motion::refill);
}

void loop() {
  motion::poll();
  protocol::receive();
  // Events and replies wait while the motion queue is low, so the time
  // taken sending them never lets the motion run dry: the queue is
  // refilled first, a segment a pass, reading the serial port between them
  // (MF15). Events go a line a pass, with a segment planned between.
  // A halt or stop is answered first, before waiting events, so it acts at
  // once: a halt or stop starts nothing, so no event it passes needs to
  // come before it.
  if (protocol::urgent()) {
    protocol::answer();
    return;
  }
  // A request with a halt or stop behind it is answered at once, ahead of
  // the limit events waiting, so the halt or stop is next.
  bool behind = protocol::urgentBehind();
  bool hungry = motion::hungry();
  if (!behind && !hungry && protocol::event()) {
    return;
  }
  // A request is answered once the queue is full, or at once when a halt
  // or stop has come in behind it, or when it has waited as long as it may.
  if (!hungry || behind || protocol::overdue()) {
    // The motion that ended says so before a request can start another.
    // Other events go a line a pass, never holding up a halt or stop.
    if (protocol::ending()) {
      protocol::events();
    }
    protocol::answer();
  }
}

}  // namespace firmware
