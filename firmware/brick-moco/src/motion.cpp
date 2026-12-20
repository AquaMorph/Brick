#include "motion.h"

#include <math.h>
#include <string.h>

#include "axes.h"
#include "hal/hal.h"
#include "settings.h"

namespace motion {

namespace {

using stepper::Mask;

// A segment's length, in seconds and milliseconds.
constexpr float kSegment = 1.0f / 200.0f;
constexpr uint32_t kSegmentMs = 5;
// The longest a move may take, in seconds (MF7).
constexpr float kLongestMove = 3600.0f;
constexpr uint32_t kLongestSegments = 3600000 / 5;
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

// Where each axis is once the queued segments have run.
int32_t positions[board::kAxes];

// A move follows one curve, s, from 0 at its start to 1 at its end; each
// axis is at start + s * distance. The curve speeds up at `accel` for
// `ramp` seconds, cruises at `cruise`, and slows down for the last `ramp`.
struct Move {
  uint16_t settleMs;
  bool settling;
  uint32_t settledFrom;
  Mask axes;
  int32_t start[board::kAxes];
  int32_t target[board::kAxes];
  float distance[board::kAxes];
  float accel;
  float cruise;
  float ramp;
  float rampLength;
  float total;
  // Segments planned so far, and the last, which ends at or past `total`.
  uint32_t segments;
  uint32_t lastSegment;
  // Once stopped: when, where, and how fast the curve was going, and where
  // it comes to rest.
  bool stopping;
  float stopTime;
  float stopFrom;
  float stopSpeed;
  float stopAt;
};

Move move_;

// Reversing axes take up play together before the coordinated curve.
// A triangular velocity profile lasts two equal ramps of "half" segments.
struct Takeup {
  uint32_t half, elapsed, end;
  int16_t distance[board::kAxes];
  int16_t sent[board::kAxes];
};
Takeup takeup;
stepper::Play jogPlay[board::kAxes];

void planTakeup() {
  Takeup& p = takeup;
  ++p.elapsed;
  uint32_t peak = p.end / 2;
  uint32_t left = p.end - p.elapsed;
  float x = static_cast<float>(p.elapsed <= peak ? p.elapsed : left) / p.half;
  float fraction = 0.5f * x * x;
  if (p.elapsed > peak) {
    float height = static_cast<float>(peak) / p.half;
    fraction = height * height - fraction;
  }
  stepper::Segment segment = {};
  for (uint8_t axis = 0; axis < board::kAxes; ++axis) {
    int16_t target = static_cast<int16_t>(lroundf(p.distance[axis] * fraction));
    int16_t delta = target - p.sent[axis];
    p.sent[axis] = target;
    if (delta < 0) {
      segment.negative |= static_cast<Mask>(1u << axis);
    }
    segment.steps[axis] = static_cast<uint16_t>(delta < 0 ? -delta : delta);
  }
  stepper::push(segment);
  queuedAll = move_.stopping && p.elapsed == p.end;
}

// Each jogging axis's speed now, the speed it was asked for, and the part
// of a step it has gone beyond its whole steps, all signed.
// Counted in whole numbers, so a long jog's speed and travel gain no error
// a segment at a time: speeds in 200ths of a step a second, which an
// acceleration in steps a second squared changes by exactly itself each
// segment, and travel in 80000ths of a step, which a segment at speeds v
// and w, in those units, adds exactly v + w of.
constexpr int32_t kSpeedUnits = 200;
constexpr int32_t kCarryUnits = 80000;
// Their sizes in steps a second and steps, to multiply by, as a division
// is slow on an AVR board.
constexpr float kSpeedStep = 1.0f / kSpeedUnits;
constexpr float kCarryStep = 1.0f / kCarryUnits;
int32_t jogSpeed[board::kAxes];
int32_t jogWant[board::kAxes];
int32_t jogCarry[board::kAxes];
uint32_t jogRenewed = 0;

Mask bit(uint8_t axis) { return static_cast<Mask>(1u << axis); }

// Rounds to the nearest whole number. Adding a half and truncating would
// round a whole number up once floats are a step apart.
int32_t roundToInt(float value) { return static_cast<int32_t>(lroundf(value)); }

int32_t clamp(int32_t value, int32_t low, int32_t high) {
  return value < low ? low : (value > high ? high : value);
}

int32_t approach(int32_t from, int32_t to, int32_t by) {
  if (from < to) {
    return from + by < to ? from + by : to;
  }
  return from - by > to ? from - by : to;
}

uint32_t topSpeed(uint8_t axis) {
  uint32_t speed = settings::current.axes[axis].speed;
  return speed > stepper::kMaxRate ? stepper::kMaxRate : speed;
}

void syncPositions() { stepper::positions(positions); }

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
// take `least` seconds. True when stretched to take `least`.
bool shape(Move& m, float cruise, float accel, float least) {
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
  bool stretched = m.total < least;
  if (stretched) {
    // The cruise that takes `least`: cruise / accel + 1 / cruise = least,
    // the smaller root of cruise^2 - accel * least * cruise + accel = 0,
    // written so a long `least` loses nothing to cancellation.
    cruise = 2 / (least + sqrtf(least * least - 4 / accel));
    ramp = cruise / accel;
    m.total = least;
  }
  m.cruise = cruise;
  m.ramp = ramp;
  m.rampLength = 0.5f * accel * ramp * ramp;
  return stretched;
}

// Segments planned in one pass of the main loop at most, so the serial
// port is read between them, before its buffer can fill, and a halt or a
// jog's timeout is never kept waiting behind a full queue's.
constexpr uint8_t kSegmentsAPass = 1;

void planMove() {
  Move& m = move_;
  for (uint8_t n = 0; n < kSegmentsAPass && !queuedAll && stepper::room() > 0; n++) {
    hal::keepInput();
    if (takeup.elapsed < takeup.end) {
      planTakeup();
      continue;
    }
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
    } else if (m.segments >= m.lastSegment) {
      s = 1;
      last = true;
    } else {
      s = curvePosition(m, t);
    }
    // Over the second half, where each axis is is counted back from its
    // target by what is left, which the curve, the same backward, gives
    // from the time left, counted in whole segments. So the error a float
    // makes shrinks with the distance left, and the axes come to their
    // targets on time on the longest move, as the reply said.
    bool fromEnd = !m.stopping && !last && 2 * m.segments > m.lastSegment;
    float left = 0;
    if (fromEnd) {
      float tail = static_cast<float>(m.lastSegment - m.segments) * kSegment +
                   (m.total - static_cast<float>(m.lastSegment) * kSegment);
      left = curvePosition(m, tail);
    }
    stepper::Segment segment;
    memset(&segment, 0, sizeof segment);
    bool behind = false;
    for (uint8_t axis = 0; axis < board::kAxes; axis++) {
      if ((m.axes & bit(axis)) == 0) {
        continue;
      }
      int32_t want = last       ? m.target[axis]
                     : fromEnd  ? m.target[axis] - roundToInt(m.distance[axis] * left)
                                : m.start[axis] + roundToInt(m.distance[axis] * s);
      // Never past either end, which float rounding could ask for on a
      // long move.
      if (m.distance[axis] > 0) {
        want = clamp(want, m.start[axis], m.target[axis]);
      } else {
        want = clamp(want, m.target[axis], m.start[axis]);
      }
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
  for (uint8_t n = 0; n < kSegmentsAPass && !queuedAll && stepper::room() > 0; n++) {
    hal::keepInput();
    stepper::Segment segment;
    memset(&segment, 0, sizeof segment);
    bool going = false;
    for (uint8_t axis = 0; axis < board::kAxes; axis++) {
      if (!axes::ready(axis) || (jogSpeed[axis] == 0 && jogWant[axis] == 0)) {
        // At rest and asked to stay: nothing moves it, wherever it is.
        continue;
      }
      const settings::Axis& a = settings::current.axes[axis];
      float accel = static_cast<float>(a.accel);
      int32_t speed = jogSpeed[axis];
      int32_t want = jogWant[axis] * kSpeedUnits;
      // Slow in time to stop at a soft limit: no faster than stopping in
      // the room left after this segment allows, which slowing from v at
      // the axis's acceleration takes v^2 / (2 accel) of. Near the limit
      // the axis speeds up or holds its speed while that fits and slows at
      // its acceleration when it does not, so it rides the curve down to rest
      // on the limit. Only multiplications: on an AVR board, with eight
      // axes slowing at once, a square root or a division for each would
      // leave the planner behind the step generator.
      if (want != 0) {
        int32_t held = speed < 0 ? -speed : speed;
        float carry = static_cast<float>(jogCarry[axis]) * kCarryStep;
        float room = want > 0 ? static_cast<float>(a.max - positions[axis]) - carry
                              : static_cast<float>(positions[axis] - a.min) + carry;
        room -= static_cast<float>(held) * kSpeedStep * kSegment;
        float most = static_cast<float>(want < 0 ? -want : want) * kSpeedStep;
        float fits = 2 * accel * room;
        if (room <= 0) {
          want = 0;
        } else if (most * most > fits) {
          float now = static_cast<float>(held) * kSpeedStep;
          float faster = now + accel * kSegment;
          if (faster * faster > fits) {
            // Hold what fits, or slow by as much as the acceleration
            // allows; speeding up, as from rest, when even that fits. At
            // rest with less than a step's speeding up left, it creeps,
            // at the speed that covers the room left in one segment, onto
            // the limit, never stopping short of it.
            int32_t capped = now * now <= fits ? held : 0;
            if (held == 0) {
              int32_t creep = static_cast<int32_t>(room * kCarryUnits) + 1;
              capped = creep < static_cast<int32_t>(a.accel) ? creep : static_cast<int32_t>(a.accel);
            }
            want = want > 0 ? capped : -capped;
          }
        }
      }
      // An acceleration of up to 10000000 changes a speed by that many
      // 200ths a segment, which a 32 bit speed holds.
      int32_t next = approach(speed, want, static_cast<int32_t>(a.accel));
      jogCarry[axis] += speed + next;
      int32_t steps = clamp(jogCarry[axis] / kCarryUnits, -kSegmentSteps, kSegmentSteps);
      int32_t from = positions[axis];
      stepper::Play play = jogPlay[axis];
      int32_t travel = play.advance(axis, steps);
      int32_t to = from + travel;
      if ((steps > 0 && to > a.max) || (steps < 0 && to < a.min)) {
        // A last resort that the slowing above leaves only for limits
        // changed while moving: stop at the limit, or where the axis is
        // if it is already past it, and never move toward it.
        to = steps > 0 ? (from > a.max ? from : a.max) : (from < a.min ? from : a.min);
        steps -= travel - (to - from);
        jogPlay[axis].advance(axis, steps);
        next = 0;
        jogCarry[axis] = 0;
      } else {
        jogPlay[axis] = play;
        jogCarry[axis] -= steps * kCarryUnits;
      }
      positions[axis] = to;
      jogSpeed[axis] = next;
      // An axis arrives at a limit on the step that takes it there, however
      // the jog is slowing, and only by moving toward it, so one resting on
      // a limit, or turned back without yet leaving it, does not arrive
      // again. Nothing moves it past, so it rests there. The event waits
      // for this segment to run (MF8).
      if ((to > from && to >= a.max) || (to < from && to <= a.min)) {
        segment.limits |= bit(axis);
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
    if (!going) {
      queuedAll = true;
      bool empty = segment.limits == 0;
      for (uint8_t axis = 0; axis < board::kAxes; axis++) {
        if (segment.steps[axis] != 0) {
          empty = false;
        }
      }
      if (empty) {
        // Every axis is at rest and asked to stay: nothing to wait for, so
        // a stop or jog 0 repeated never keeps the jog from ending.
        break;
      }
    }
    stepper::push(segment);
  }
}

}  // namespace

void begin() {
  current = State::kIdle;
  kind = Kind::kMove;
  reason = End::kDone;
  queuedAll = false;
  endPending = false;
  stepper::reachedLimits();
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

// The segments a curve of `total` seconds takes: the first whose end is
// at or past it is the last. A total a hair past a segment's end, as float
// rounding leaves one that should be on it, ends with that segment: by a
// thousandth of a segment, and by about a float's precision on a long one,
// a few parts in ten million. The last segment's few steps, if any, take
// the axes to their targets.
uint32_t segmentsFor(float total) {
  float segments = total / kSegment;
  uint32_t n = static_cast<uint32_t>(ceilf(segments - 0.001f - segments * 5e-7f));
  return n < 1 ? 1 : n;
}

bool move(Mask mask, const int32_t* targets, uint32_t minMs, uint32_t& ms) {
  ms = 0;
  if (current != State::kIdle) {
    return false;
  }
  syncPositions();
  Move& m = move_;
  memset(&m, 0, sizeof m);
  takeup = {};
  // The curve's speed and acceleration are the most every axis allows
  // over its distance.
  float cruise = 0;
  float accel = 0;
  float longest = 0;
  for (uint8_t axis = 0; axis < board::kAxes; axis++) {
    if ((mask & bit(axis)) == 0 || targets[axis] == positions[axis]) {
      continue;
    }
    if (settings::current.settleMs[axis] > m.settleMs) {
      m.settleMs = settings::current.settleMs[axis];
    }
    int32_t gap = stepper::play(axis).gap(axis, targets[axis] < positions[axis]);
    if (gap) {
      takeup.distance[axis] = static_cast<int16_t>(gap);
      float d = fabsf(static_cast<float>(gap));
      float ramp = fmaxf(d / topSpeed(axis), sqrtf(d / settings::current.axes[axis].accel));
      if (ramp > kLongestMove / 2) {
        return false;
      }
      uint32_t half = static_cast<uint32_t>(ceilf(ramp / kSegment));
      if (half > takeup.half) {
        takeup.half = half;
        takeup.end = 2 * half;
      }
    }
    m.axes |= bit(axis);
    m.start[axis] = positions[axis];
    m.target[axis] = targets[axis];
    m.distance[axis] = static_cast<float>(targets[axis] - positions[axis]);
    float distance = fabsf(m.distance[axis]);
    longest = distance > longest ? distance : longest;
    float axisCruise = static_cast<float>(topSpeed(axis)) / distance;
    float axisAccel = static_cast<float>(settings::current.axes[axis].accel) / distance;
    cruise = cruise == 0 || axisCruise < cruise ? axisCruise : cruise;
    accel = accel == 0 || axisAccel < accel ? axisAccel : accel;
  }
  if (m.axes == 0) {
    kind = Kind::kMove;
    reason = End::kDone;
    finish(End::kDone);
    return true;
  }
  // A least time is a whole number of segments, counted in integers, so the
  // move ends on the segment the reply names.
  uint32_t leastSegments = (minMs + kSegmentMs - 1) / kSegmentMs;
  leastSegments = leastSegments > takeup.end ? leastSegments - takeup.end : 0;
  bool stretched = shape(m, cruise, accel, static_cast<float>(leastSegments) * kSegment);
  // Motion runs in whole segments, so the move takes them all, counted once
  // for the planner, the reply, and the hour, and a stretched move takes
  // just the segments it was given.
  if (!(m.total <= 2 * kLongestMove)) {
    return false;
  }
  m.lastSegment = stretched ? leastSegments : segmentsFor(m.total);
  if (!stretched) {
    // A float holds a time of an hour only to about a quarter of a
    // millisecond, so where the curve might end past the last segment, by
    // what the float can tell, and the axis going furthest would still have
    // half a step to go, the move takes one more. The curve is the same
    // backward, so what is left after `tail` is what is done by `tail`.
    float tail = m.total - static_cast<float>(m.lastSegment) * kSegment + m.total * 5e-7f;
    if (tail > 0 && longest * curvePosition(m, tail) >= 0.5f) {
      m.lastSegment++;
    }
  }
  if (m.lastSegment + takeup.end > kLongestSegments) {
    return false;
  }
  kind = Kind::kMove;
  reason = End::kDone;
  current = State::kMoving;
  queuedAll = false;
  planMove();
  ms = (m.lastSegment + takeup.end) * kSegmentMs + m.settleMs;
  return true;
}

void jog(Mask mask, const int32_t* speeds) {
  if (current == State::kIdle) {
    syncPositions();
    for (uint8_t axis = 0; axis < board::kAxes; axis++) {
      jogPlay[axis] = stepper::play(axis);
      jogSpeed[axis] = 0;
      jogWant[axis] = 0;
      jogCarry[axis] = 0;
    }
  } else if (kind != Kind::kJog) {
    return;
  }
  bool going = false;
  for (uint8_t axis = 0; axis < board::kAxes; axis++) {
    if ((mask & bit(axis)) != 0) {
      jogWant[axis] = speeds[axis];
    }
    if (jogWant[axis] != 0) {
      going = true;
    }
  }
  kind = Kind::kJog;
  // A jog given 0 on every axis is a stop, which needs no renewing (MF8).
  current = going ? State::kJogging : State::kStopping;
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
  // Already queued pulses must drain, but a stop cancels the wait afterward.
  if (!m.stopping && m.settleMs) {
    m.settleMs = 0;
    reason = End::kStop;
    if (m.settling) {
      finish(reason);
      return;
    }
  }
  if (m.stopping || queuedAll) {
    // Stopping already, or every segment to the targets is queued.
    return;
  }
  if (takeup.elapsed < takeup.end) {
    // Mirror the acceleration already queued, or finish decelerating.
    if (takeup.elapsed < takeup.half) {
      takeup.end = 2 * takeup.elapsed;
    }
    queuedAll = takeup.elapsed == takeup.end;
    m.stopping = true;
    current = State::kStopping;
    reason = End::kStop;
    return;
  }
  bool there = true;
  for (uint8_t axis = 0; axis < board::kAxes; axis++) {
    if ((m.axes & bit(axis)) != 0 && positions[axis] != m.target[axis]) {
      there = false;
    }
  }
  if (there) {
    // Every step is planned, and what is left is waiting: the move is done
    // (MF9).
    return;
  }
  float t = static_cast<float>(m.segments) * kSegment;
  m.stopping = true;
  m.stopTime = t;
  m.stopFrom = curvePosition(m, t);
  m.stopSpeed = curveSpeed(m, t);
  float at = m.stopFrom + m.stopSpeed * m.stopSpeed / (2 * m.accel);
  m.stopAt = at > 1 ? 1 : at;
  // Each axis now ends where the stop brings it, rounded once, so the
  // segments before the last never pass it and the last lands on it.
  for (uint8_t axis = 0; axis < board::kAxes; axis++) {
    if ((m.axes & bit(axis)) == 0) {
      continue;
    }
    int32_t end = m.start[axis] + roundToInt(m.distance[axis] * m.stopAt);
    m.target[axis] = m.distance[axis] > 0 ? clamp(end, positions[axis], m.target[axis])
                                          : clamp(end, m.target[axis], positions[axis]);
  }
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
  if (m.settling) {
    uint32_t elapsed = hal::millis() - m.settledFrom;
    return elapsed < m.settleMs ? m.settleMs - elapsed : 0;
  }
  float end = m.stopping ? m.stopTime + m.stopSpeed / m.accel : m.total;
  float left = end - static_cast<float>(m.segments) * kSegment;
  if (left < 0) {
    left = 0;
  }
  left += static_cast<float>(takeup.end - takeup.elapsed) * kSegment;
  left += static_cast<float>(stepper::queued()) * kSegment;
  return static_cast<uint32_t>(ceilf(left * 1000.0f)) + (m.stopping ? 0 : m.settleMs);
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
    // Start the delay only once the last queued pulse has been sent.
    if (kind == Kind::kMove && reason == End::kDone && move_.settleMs) {
      if (!move_.settling) {
        move_.settling = true;
        move_.settledFrom = hal::millis();
      }
      if (remaining() > 0) {
        return;
      }
    }
    finish(reason);
  }
}

void refill() {
  if (current == State::kIdle || queuedAll) {
    return;
  }
  if (kind == Kind::kMove) {
    planMove();
  } else {
    planJog();
  }
}

bool hungry() {
  // All but one segment's room filled: 30 ms queued.
  return current != State::kIdle && !queuedAll && stepper::room() > 1;
}

bool ended(End& why) {
  if (!endPending) {
    return false;
  }
  endPending = false;
  why = endReason;
  return true;
}

Mask limited() { return stepper::reachedLimits(); }

int32_t limitPosition(uint8_t axis) { return stepper::limitPosition(axis); }

}  // namespace motion
