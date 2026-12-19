#include "motion.h"

#include <math.h>
#include <string.h>

#include "axes.h"
#include "hal/hal.h"
#include "settings.h"

namespace motion {

namespace {

using stepper::Mask;

// A segment's length, in seconds.
constexpr float kSegment = 1.0f / 200.0f;
constexpr int32_t kSegmentSteps = stepper::kSegmentSteps;

enum class Kind : uint8_t { kMove, kJog };

State current = State::kIdle;
Kind kind = Kind::kMove;
// Why the motion will end, if nothing else ends it first.
End reason = End::kDone;
// Whether every segment of the motion is queued.
bool queuedAll = false;
bool endPending = false;
End endReason = End::kDone;
Mask limitHits = 0;
Mask atLimit = 0;

// Where each axis is once the queued segments have run.
int32_t positions[board::kAxes];

// A move follows one curve, s, from 0 at its start to 1 at its end; each
// axis is at start + s * distance. The curve speeds up at `accel` for
// `ramp` seconds, cruises at `cruise`, and slows down for the last `ramp`.
struct Move {
  Mask axes;
  int32_t start[board::kAxes];
  int32_t target[board::kAxes];
  float distance[board::kAxes];
  float accel;
  float cruise;
  float ramp;
  float rampLength;
  float total;
  // Segments planned so far.
  uint32_t segments;
  // Once stopped: when, where, and how fast the curve was going, and where
  // it comes to rest.
  bool stopping;
  float stopTime;
  float stopFrom;
  float stopSpeed;
  float stopAt;
};

Move move_;

// Each jogging axis's speed now, the speed it was asked for, and the part
// of a step it has gone beyond its whole steps, all signed.
float jogSpeed[board::kAxes];
float jogWant[board::kAxes];
float jogCarry[board::kAxes];
uint32_t jogRenewed = 0;

Mask bit(uint8_t axis) { return static_cast<Mask>(1u << axis); }

int32_t roundToInt(float value) {
  return value >= 0 ? static_cast<int32_t>(value + 0.5f) : -static_cast<int32_t>(-value + 0.5f);
}

int32_t clamp(int32_t value, int32_t low, int32_t high) {
  return value < low ? low : (value > high ? high : value);
}

float approach(float from, float to, float by) {
  if (from < to) {
    return from + by < to ? from + by : to;
  }
  return from - by > to ? from - by : to;
}

uint32_t topSpeed(uint8_t axis) {
  uint32_t speed = settings::current.axes[axis].speed;
  return speed > stepper::kMaxRate ? stepper::kMaxRate : speed;
}

void syncPositions() {
  for (uint8_t axis = 0; axis < board::kAxes; axis++) {
    positions[axis] = stepper::position(axis);
  }
}

void finish(End why) {
  current = State::kIdle;
  endPending = true;
  endReason = why;
  for (uint8_t axis = 0; axis < board::kAxes; axis++) {
    jogSpeed[axis] = 0;
    jogWant[axis] = 0;
    jogCarry[axis] = 0;
  }
  syncPositions();
}

float curvePosition(const Move& m, float t) {
  if (t <= 0) {
    return 0;
  }
  if (t >= m.total) {
    return 1;
  }
  if (t < m.ramp) {
    return 0.5f * m.accel * t * t;
  }
  float tail = m.total - t;
  if (tail < m.ramp) {
    return 1 - 0.5f * m.accel * tail * tail;
  }
  return m.rampLength + m.cruise * (t - m.ramp);
}

float curveSpeed(const Move& m, float t) {
  if (t <= 0 || t >= m.total) {
    return 0;
  }
  if (t < m.ramp) {
    return m.accel * t;
  }
  float tail = m.total - t;
  return tail < m.ramp ? m.accel * tail : m.cruise;
}

// Shapes the curve: as fast as `cruise` and `accel` allow, or slower, to
// take `least` seconds.
void shape(Move& m, float cruise, float accel, float least) {
  m.accel = accel;
  float ramp = cruise / accel;
  if (cruise * ramp >= 1) {
    // Too short to reach the top speed: speed up halfway, slow down after.
    ramp = sqrtf(1 / accel);
    cruise = accel * ramp;
    m.total = 2 * ramp;
  } else {
    m.total = ramp + 1 / cruise;
  }
  if (m.total < least) {
    // The cruise that takes `least`: cruise / accel + 1 / cruise = least.
    float at = accel * least;
    cruise = 0.5f * (at - sqrtf(at * at - 4 * accel));
    ramp = cruise / accel;
    m.total = least;
  }
  m.cruise = cruise;
  m.ramp = ramp;
  m.rampLength = 0.5f * accel * ramp * ramp;
}

void planMove() {
  Move& m = move_;
  while (!queuedAll && stepper::room() > 0) {
    m.segments++;
    float t = static_cast<float>(m.segments) * kSegment;
    float s;
    bool last = false;
    if (m.stopping) {
      float since = t - m.stopTime;
      if (since >= m.stopSpeed / m.accel) {
        s = m.stopAt;
        last = true;
      } else {
        s = m.stopFrom + m.stopSpeed * since - 0.5f * m.accel * since * since;
      }
    } else if (t >= m.total) {
      s = 1;
      last = true;
    } else {
      s = curvePosition(m, t);
    }
    stepper::Segment segment;
    memset(&segment, 0, sizeof segment);
    bool behind = false;
    for (uint8_t axis = 0; axis < board::kAxes; axis++) {
      if ((m.axes & bit(axis)) == 0) {
        continue;
      }
      int32_t want = last && !m.stopping ? m.target[axis]
                                         : m.start[axis] + roundToInt(m.distance[axis] * s);
      // Never backward, and never more than a segment holds: rounding
      // could ask for either. What is left over goes in the next segment.
      int32_t steps = want - positions[axis];
      steps = m.distance[axis] > 0 ? clamp(steps, 0, kSegmentSteps)
                                   : clamp(steps, -kSegmentSteps, 0);
      positions[axis] += steps;
      if (steps < 0) {
        segment.negative |= bit(axis);
        segment.steps[axis] = static_cast<uint16_t>(-steps);
      } else {
        segment.steps[axis] = static_cast<uint16_t>(steps);
      }
      if (positions[axis] != want) {
        behind = true;
      }
    }
    stepper::push(segment);
    if (last && !behind) {
      queuedAll = true;
    }
  }
}

void planJog() {
  while (!queuedAll && stepper::room() > 0) {
    stepper::Segment segment;
    memset(&segment, 0, sizeof segment);
    bool going = false;
    for (uint8_t axis = 0; axis < board::kAxes; axis++) {
      if (!axes::ready(axis)) {
        continue;
      }
      const settings::Axis& a = settings::current.axes[axis];
      float accel = static_cast<float>(a.accel);
      float speed = jogSpeed[axis];
      float want = jogWant[axis];
      // Slow in time to stop at a soft limit: no faster than stopping in
      // the room left after this segment allows.
      float travel = fabsf(speed) * kSegment;
      if (want > 0) {
        float room = static_cast<float>(a.max - positions[axis]) - jogCarry[axis] - travel;
        float cap = room > 0 ? sqrtf(2 * accel * room) : 0;
        want = want > cap ? cap : want;
      } else if (want < 0) {
        float room = static_cast<float>(positions[axis] - a.min) + jogCarry[axis] - travel;
        float cap = room > 0 ? sqrtf(2 * accel * room) : 0;
        want = -want > cap ? -cap : want;
      }
      float next = approach(speed, want, accel * kSegment);
      jogCarry[axis] += 0.5f * (speed + next) * kSegment;
      int32_t steps = clamp(static_cast<int32_t>(jogCarry[axis]), -kSegmentSteps, kSegmentSteps);
      int32_t to = positions[axis] + steps;
      if (to > a.max || to < a.min) {
        // A last resort that the slowing above leaves only for limits
        // changed while moving.
        to = to > a.max ? a.max : a.min;
        steps = to - positions[axis];
        next = 0;
        jogCarry[axis] = 0;
      } else {
        jogCarry[axis] -= static_cast<float>(steps);
      }
      positions[axis] = to;
      jogSpeed[axis] = next;
      bool held = (jogWant[axis] > 0 && to == a.max) || (jogWant[axis] < 0 && to == a.min);
      if (held && next == 0) {
        if ((atLimit & bit(axis)) == 0) {
          limitHits |= bit(axis);
        }
        atLimit |= bit(axis);
      } else if (!held) {
        atLimit = static_cast<Mask>(atLimit & ~bit(axis));
      }
      if (steps < 0) {
        segment.negative |= bit(axis);
        segment.steps[axis] = static_cast<uint16_t>(-steps);
      } else {
        segment.steps[axis] = static_cast<uint16_t>(steps);
      }
      if (next != 0 || jogWant[axis] != 0) {
        going = true;
      }
    }
    stepper::push(segment);
    if (!going) {
      queuedAll = true;
    }
  }
}

}  // namespace

void begin() {
  current = State::kIdle;
  kind = Kind::kMove;
  reason = End::kDone;
  queuedAll = false;
  endPending = false;
  limitHits = 0;
  atLimit = 0;
  memset(&move_, 0, sizeof move_);
  for (uint8_t axis = 0; axis < board::kAxes; axis++) {
    jogSpeed[axis] = 0;
    jogWant[axis] = 0;
    jogCarry[axis] = 0;
  }
  syncPositions();
}

void resync() { syncPositions(); }

State state() { return current; }

bool jogging() { return current != State::kIdle && kind == Kind::kJog; }

uint32_t move(Mask mask, const int32_t* targets, uint32_t minMs) {
  if (current != State::kIdle) {
    return 0;
  }
  syncPositions();
  Move& m = move_;
  memset(&m, 0, sizeof m);
  // The curve's speed and acceleration are the most every axis allows
  // over its distance.
  float cruise = 0;
  float accel = 0;
  for (uint8_t axis = 0; axis < board::kAxes; axis++) {
    if ((mask & bit(axis)) == 0 || targets[axis] == positions[axis]) {
      continue;
    }
    m.axes |= bit(axis);
    m.start[axis] = positions[axis];
    m.target[axis] = targets[axis];
    m.distance[axis] = static_cast<float>(targets[axis] - positions[axis]);
    float distance = fabsf(m.distance[axis]);
    float axisCruise = static_cast<float>(topSpeed(axis)) / distance;
    float axisAccel = static_cast<float>(settings::current.axes[axis].accel) / distance;
    cruise = cruise == 0 || axisCruise < cruise ? axisCruise : cruise;
    accel = accel == 0 || axisAccel < accel ? axisAccel : accel;
  }
  kind = Kind::kMove;
  reason = End::kDone;
  if (m.axes == 0) {
    finish(End::kDone);
    return 0;
  }
  shape(m, cruise, accel, static_cast<float>(minMs) / 1000.0f);
  current = State::kMoving;
  queuedAll = false;
  planMove();
  return static_cast<uint32_t>(ceilf(m.total * 1000.0f));
}

void jog(Mask mask, const int32_t* speeds) {
  if (current == State::kIdle) {
    syncPositions();
    for (uint8_t axis = 0; axis < board::kAxes; axis++) {
      jogSpeed[axis] = 0;
      jogWant[axis] = 0;
      jogCarry[axis] = 0;
    }
    atLimit = 0;
  } else if (kind != Kind::kJog) {
    return;
  }
  for (uint8_t axis = 0; axis < board::kAxes; axis++) {
    if ((mask & bit(axis)) != 0) {
      jogWant[axis] = static_cast<float>(speeds[axis]);
    }
  }
  kind = Kind::kJog;
  current = State::kJogging;
  reason = End::kStop;
  queuedAll = false;
  jogRenewed = hal::millis();
  planJog();
}

void stop() {
  if (current == State::kIdle) {
    return;
  }
  if (kind == Kind::kJog) {
    for (uint8_t axis = 0; axis < board::kAxes; axis++) {
      jogWant[axis] = 0;
    }
    current = State::kStopping;
    reason = End::kStop;
    queuedAll = false;
    return;
  }
  Move& m = move_;
  if (m.stopping || queuedAll) {
    // Stopping already, or every segment to the targets is queued.
    return;
  }
  float t = static_cast<float>(m.segments) * kSegment;
  m.stopping = true;
  m.stopTime = t;
  m.stopFrom = curvePosition(m, t);
  m.stopSpeed = curveSpeed(m, t);
  float at = m.stopFrom + m.stopSpeed * m.stopSpeed / (2 * m.accel);
  m.stopAt = at > 1 ? 1 : at;
  current = State::kStopping;
  reason = End::kStop;
}

void halt() {
  stepper::halt();
  if (current != State::kIdle) {
    finish(End::kHalt);
  }
}

uint32_t remaining() {
  if (current == State::kIdle || kind == Kind::kJog) {
    return 0;
  }
  const Move& m = move_;
  float end = m.stopping ? m.stopTime + m.stopSpeed / m.accel : m.total;
  float left = end - static_cast<float>(m.segments) * kSegment;
  if (left < 0) {
    left = 0;
  }
  left += static_cast<float>(stepper::queued()) * kSegment;
  return static_cast<uint32_t>(ceilf(left * 1000.0f));
}

int32_t planned(uint8_t axis) { return axis < board::kAxes ? positions[axis] : 0; }

void poll() {
  if (current == State::kIdle) {
    return;
  }
  if (current == State::kJogging &&
      hal::millis() - jogRenewed > settings::current.controller.jogTimeout) {
    for (uint8_t axis = 0; axis < board::kAxes; axis++) {
      jogWant[axis] = 0;
    }
    current = State::kStopping;
    reason = End::kTimeout;
    queuedAll = false;
  }
  if (kind == Kind::kMove) {
    planMove();
  } else {
    planJog();
  }
  if (queuedAll && !stepper::busy()) {
    finish(reason);
  }
}

bool ended(End& why) {
  if (!endPending) {
    return false;
  }
  endPending = false;
  why = endReason;
  return true;
}

Mask limited() {
  Mask hits = limitHits;
  limitHits = 0;
  return hits;
}

}  // namespace motion
