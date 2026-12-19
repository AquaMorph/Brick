#include "axes.h"

#include "drivers/driver.h"

namespace axes {

namespace {

using drivers::Pin;

constexpr uint8_t kMaxPins = 4;

uint8_t started = 0;
uint8_t powered = 0;

uint8_t bit(uint8_t axis) { return static_cast<uint8_t>(1u << axis); }

const drivers::Type& driverOf(uint8_t axis) {
  return drivers::type(settings::current.axes[axis].driver);
}

uint8_t pinsOf(const settings::Axis& axis, Pin* pins) {
  uint8_t count = drivers::type(axis.driver).pins(axis.data, pins);
  return count > kMaxPins ? kMaxPins : count;
}

bool reserved(uint8_t pin) {
  for (uint8_t r : board::kReserved) {
    if (r == pin) {
      return true;
    }
  }
  return false;
}

// Whether axes `a` and `b` share a pin both may share, so they are powered
// together.
bool tied(uint8_t a, uint8_t b) {
  Pin pinsA[kMaxPins];
  Pin pinsB[kMaxPins];
  uint8_t countA = pinsOf(settings::current.axes[a], pinsA);
  uint8_t countB = pinsOf(settings::current.axes[b], pinsB);
  for (uint8_t i = 0; i < countA; i++) {
    for (uint8_t j = 0; j < countB; j++) {
      if (pinsA[i].pin == pinsB[j].pin && pinsA[i].shared && pinsB[j].shared) {
        return true;
      }
    }
  }
  return false;
}

void power(uint8_t axis, bool on) {
  powered = on ? static_cast<uint8_t>(powered | bit(axis))
               : static_cast<uint8_t>(powered & ~bit(axis));
  if (ready(axis)) {
    driverOf(axis).enable(axis, settings::current.axes[axis].data, on);
  }
}

bool start(uint8_t axis) {
  const settings::Axis& a = settings::current.axes[axis];
  bool ok = drivers::type(a.driver).begin(axis, a.data);
  started = ok ? static_cast<uint8_t>(started | bit(axis))
               : static_cast<uint8_t>(started & ~bit(axis));
  return ok;
}

void stop(uint8_t axis) {
  if (ready(axis)) {
    driverOf(axis).end(axis, settings::current.axes[axis].data);
  }
  started = static_cast<uint8_t>(started & ~bit(axis));
}

// Where `next`, given to `axis`, would clash with the board or the other
// axes.
Problem clash(uint8_t axis, const settings::Axis& next, uint8_t& pin) {
  Pin mine[kMaxPins];
  uint8_t count = pinsOf(next, mine);
  for (uint8_t i = 0; i < count; i++) {
    pin = mine[i].pin;
    if (reserved(pin)) {
      return Problem::kPinReserved;
    }
    for (uint8_t j = 0; j < i; j++) {
      if (mine[j].pin == pin) {
        return Problem::kPinTaken;
      }
    }
    for (uint8_t other = 0; other < board::kAxes; other++) {
      if (other == axis) {
        continue;
      }
      Pin theirs[kMaxPins];
      uint8_t theirCount = pinsOf(settings::current.axes[other], theirs);
      for (uint8_t j = 0; j < theirCount; j++) {
        if (theirs[j].pin == pin && !(theirs[j].shared && mine[i].shared)) {
          return Problem::kPinTaken;
        }
      }
    }
  }
  pin = board::kNoPin;
  return Problem::kNone;
}

}  // namespace

void begin() {
  started = 0;
  powered = 0;
  for (uint8_t axis = 0; axis < board::kAxes; axis++) {
    start(axis);
  }
  for (uint8_t axis = 0; axis < board::kAxes; axis++) {
    power(axis, true);
  }
}

void restart() {
  for (uint8_t axis = 0; axis < board::kAxes; axis++) {
    stop(axis);
  }
  begin();
}

bool configured(uint8_t axis) {
  return axis < board::kAxes && settings::current.axes[axis].driver != drivers::kNone;
}

bool ready(uint8_t axis) {
  return configured(axis) && (started & bit(axis)) != 0;
}

bool enabled(uint8_t axis) { return axis < board::kAxes && (powered & bit(axis)) != 0; }

bool canDisable(uint8_t axis) {
  return ready(axis) && driverOf(axis).canDisable(settings::current.axes[axis].data);
}

void enable(uint8_t axis, bool on) {
  if (axis >= board::kAxes) {
    return;
  }
  for (uint8_t other = 0; other < board::kAxes; other++) {
    if (other == axis || tied(axis, other)) {
      power(other, on);
    }
  }
}

Problem apply(uint8_t axis, const settings::Axis& next, uint8_t& pin) {
  pin = board::kNoPin;
  if (axis >= board::kAxes) {
    return Problem::kDriver;
  }
  Problem problem = clash(axis, next, pin);
  if (problem != Problem::kNone) {
    return problem;
  }
  bool on = enabled(axis);
  settings::Axis previous = settings::current.axes[axis];
  // Every driver is restarted, not only this axis's: one that shared a pin
  // with its old settings would otherwise be left with that pin let go.
  for (uint8_t a = 0; a < board::kAxes; a++) {
    stop(a);
  }
  settings::current.axes[axis] = next;
  if (!start(axis)) {
    settings::current.axes[axis] = previous;
    problem = Problem::kDriver;
    stop(axis);
  }
  for (uint8_t a = 0; a < board::kAxes; a++) {
    if (!ready(a)) {
      start(a);
    }
  }
  for (uint8_t a = 0; a < board::kAxes; a++) {
    power(a, enabled(a));
  }
  enable(axis, on);
  return problem;
}

}  // namespace axes
