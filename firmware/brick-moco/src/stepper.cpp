#include "stepper.h"

#include "hal/hal.h"
#include "settings.h"

namespace stepper {

static_assert(board::kAxes <= 8, "a Mask holds eight axes");
static_assert((kQueue & (kQueue - 1)) == 0, "the queue wraps with a mask");
static_assert(kSegmentTicks % 2 == 0, "a segment is an even number of ticks");

namespace {

hal::OutputPin stepPins[board::kAxes];
hal::OutputPin dirPins[board::kAxes];
// Axes whose pulses are low, and whose DIR levels are swapped.
Mask stepLows = 0;
Mask reversed = 0;

// The queue. Segments run where they are queued, so starting one copies
// nothing. Places from `freed` to `head` hold segments that have run, for
// the main loop to count and free; `head` is the running segment, or the
// next to run; up to `tail` they wait. The main loop moves `tail` and
// `freed`, and only the tick moves `head`. One place is always left empty
// to tell full from empty.
Segment queue[kQueue];
volatile uint8_t head = 0;
volatile uint8_t tail = 0;
uint8_t freed = 0;

// The tick's own state.
volatile bool active = false;
volatile uint16_t left = 0;
// Each axis's Bresenham accumulator. It starts at half a segment and, as
// a segment adds T * n and takes off T for each of its n steps, comes back
// there as the segment ends, so starting the next one sets nothing.
uint16_t accumulators[board::kAxes];
// Axes with steps in the running segment.
Mask moving = 0;
// Axes whose pulse started on the last tick, to end on this one.
volatile Mask raised = 0;
// The direction each DIR pin shows, as Segment::negative does.
Mask shown = 0;

// The main loop's own: where each axis was when the segment at `freed`
// started, and the limits reached since asked.
Play offsets[board::kAxes];
int32_t bases[board::kAxes];
Mask limitsReached = 0;
int32_t limitPositions[board::kAxes];

// The tick's helpers are always inlined: on an AVR board a call from the
// interrupt costs more than the work.
#define BRICK_MOCO_INLINE inline __attribute__((always_inline))

BRICK_MOCO_INLINE Mask bit(uint8_t axis) { return static_cast<Mask>(1u << axis); }

BRICK_MOCO_INLINE uint8_t next(uint8_t index) {
  return static_cast<uint8_t>((index + 1) & (kQueue - 1));
}

// `b` is bit(axis), which the tick keeps as it goes rather than shifting
// for each axis.
BRICK_MOCO_INLINE void startPulse(uint8_t axis, Mask b) {
  if ((stepLows & b) != 0) {
    stepPins[axis].low();
  } else {
    stepPins[axis].high();
  }
}

BRICK_MOCO_INLINE void endPulse(uint8_t axis, Mask b) {
  if ((stepLows & b) != 0) {
    stepPins[axis].high();
  } else {
    stepPins[axis].low();
  }
}

// The level an axis's DIR pin shows for a direction.
bool dirLevel(Mask b, bool negative) { return negative != ((reversed & b) != 0); }

// Starts the segment at `head`, at the end of a tick, so DIR pins set here
// have a whole tick before the first pulse that needs them. Only DIR pins
// whose direction changes are touched.
BRICK_MOCO_INLINE void start() {
  const Segment& segment = queue[head];
  moving = segment.moving;
  Mask turned = static_cast<Mask>((segment.negative ^ shown) & moving);
  if (turned != 0) {
    Mask b = 1;
    for (uint8_t axis = 0; axis < board::kAxes; axis++, b = static_cast<Mask>(b << 1)) {
      if ((turned & b) != 0) {
        if (dirLevel(b, (segment.negative & b) != 0)) {
          dirPins[axis].high();
        } else {
          dirPins[axis].low();
        }
      }
    }
    shown ^= turned;
  }
  left = kSegmentTicks;
  active = true;
}

// What the main loop takes from the running segment at one moment.
struct Progress {
  bool active;
  uint16_t ticks;
  Segment segment;
};

// The steps `segment` has sent toward its direction after `ticks` ticks.
// The accumulator starts at T/2 and gains n a tick, and a step takes T off
// it, so after k ticks it has stepped floor((T/2 + k*n) / T) times: the
// same count as the pulses, without the tick keeping one.
int32_t sent(const Segment& segment, uint16_t ticks, uint8_t axis) {
  uint32_t reached = kSegmentTicks / 2 + static_cast<uint32_t>(ticks) * segment.steps[axis];
  int32_t steps = static_cast<int32_t>(reached / kSegmentTicks);
  return (segment.negative & bit(axis)) != 0 ? -steps : steps;
}

// Counts the segments that have run into the bases and frees their
// places. The tick never touches a place it has left, so this needs no
// lock.
void collect() {
  while (freed != head) {
    const Segment& segment = queue[freed];
    for (uint8_t axis = 0; axis < board::kAxes; axis++) {
      Mask b = bit(axis);
      int32_t steps = segment.steps[axis];
      bases[axis] += offsets[axis].advance(axis, (segment.negative & b) != 0 ? -steps : steps);
      if ((segment.limits & b) != 0) {
        limitsReached |= b;
        limitPositions[axis] = bases[axis];
      }
    }
    freed = next(freed);
  }
}

// The running segment and how far it is, at a moment when every segment
// before it has been counted, so it and the bases agree. The lock is held
// only to copy; the arithmetic is done after.
Progress progress() {
  Progress p;
  for (;;) {
    collect();
    hal::InterruptLock lock;
    if (freed != head) {
      // A segment ended since collect(): count it too.
      continue;
    }
    p.active = active;
    p.ticks = static_cast<uint16_t>(kSegmentTicks - left);
    p.segment = queue[head];
    return p;
  }
}

}  // namespace

int32_t Play::gap(uint8_t axis, bool negative) const {
  if (offset < 0) {
    return 0;
  }
  return negative ? -offset : static_cast<int32_t>(settings::current.backlash[axis]) - offset;
}

int32_t Play::advance(uint8_t axis, int32_t pulses) {
  if (!pulses || !settings::current.backlash[axis]) {
    return pulses;
  }
  int32_t lost = gap(axis, pulses < 0);
  if ((pulses > 0 && pulses < lost) || (pulses < 0 && pulses > lost)) {
    offset = static_cast<int16_t>(offset + pulses);
    return 0;
  }
  offset = pulses < 0 ? 0 : static_cast<int16_t>(settings::current.backlash[axis]);
  return pulses - lost;
}

Play play(uint8_t axis) { return offsets[axis]; }
void resetPlay(uint8_t axis) { offsets[axis].offset = -1; }

void begin() {
  {
    hal::InterruptLock lock;
    head = 0;
    tail = 0;
    freed = 0;
    active = false;
    moving = 0;
    raised = 0;
    shown = 0;
    stepLows = 0;
    reversed = 0;
    limitsReached = 0;
    for (uint8_t axis = 0; axis < board::kAxes; axis++) {
      resetPlay(axis);
      bases[axis] = 0;
      accumulators[axis] = kSegmentTicks / 2;
    }
  }
  for (uint8_t axis = 0; axis < board::kAxes; axis++) {
    detach(axis);
  }
  hal::startTicker(board::kTickHz);
}

bool attach(uint8_t axis, uint8_t stepPin, uint8_t dirPin, bool stepLow, bool reverse) {
  if (axis >= board::kAxes || stepPin == dirPin) {
    return false;
  }
  detach(axis);
  Mask b = bit(axis);
  {
    hal::InterruptLock lock;
    stepLows = stepLow ? static_cast<Mask>(stepLows | b) : static_cast<Mask>(stepLows & ~b);
    reversed = reverse ? static_cast<Mask>(reversed | b) : static_cast<Mask>(reversed & ~b);
  }
  // Each pin starts at the level it rests at, so attaching sends no pulse.
  if (!stepPins[axis].attach(stepPin, stepLow) ||
      !dirPins[axis].attach(dirPin, dirLevel(b, (shown & b) != 0))) {
    detach(axis);
    return false;
  }
  return true;
}

void detach(uint8_t axis) {
  if (axis >= board::kAxes) {
    return;
  }
  {
    // A pulse the last tick started is not ended on a pin let go.
    hal::InterruptLock lock;
    raised = static_cast<Mask>(raised & ~bit(axis));
  }
  stepPins[axis].detach();
  dirPins[axis].detach();
}

bool push(const Segment& segment) {
  collect();
  if (next(tail) == freed) {
    return false;
  }
  Segment& place = queue[tail];
  place = segment;
  place.moving = 0;
  for (uint8_t axis = 0; axis < board::kAxes; axis++) {
    if (place.steps[axis] != 0) {
      place.moving |= bit(axis);
    }
  }
  // The place is the main loop's until `tail` moves past it.
  hal::InterruptLock lock;
  tail = next(tail);
  return true;
}

uint8_t room() {
  collect();
  return static_cast<uint8_t>(kQueue - 1 - ((tail - freed) & (kQueue - 1)));
}

uint8_t queued() {
  hal::InterruptLock lock;
  return static_cast<uint8_t>((tail - head) & (kQueue - 1));
}

bool busy() {
  hal::InterruptLock lock;
  return active || head != tail;
}

void halt() {
  Progress p;
  {
    hal::InterruptLock lock;
    p.active = active;
    p.ticks = static_cast<uint16_t>(kSegmentTicks - left);
    p.segment = queue[head];
    // The running segment and those after it are dropped: the running one
    // is counted below for the pulses it sent, and its place freed with it.
    active = false;
    moving = 0;
    tail = head;
    for (uint8_t axis = 0; axis < board::kAxes; axis++) {
      accumulators[axis] = kSegmentTicks / 2;
    }
  }
  collect();
  if (p.active) {
    for (uint8_t axis = 0; axis < board::kAxes; axis++) {
      int32_t steps = sent(p.segment, p.ticks, axis);
      bases[axis] += offsets[axis].advance(axis, steps);
      // An axis that took every step of a segment taking it to a limit got
      // there, even if the segment is cut short.
      int32_t all = p.segment.steps[axis];
      if ((p.segment.limits & bit(axis)) != 0 && (steps == all || steps == -all)) {
        limitsReached |= bit(axis);
        limitPositions[axis] = bases[axis];
      }
    }
  }
}

void positions(int32_t* out) {
  Progress p = progress();
  for (uint8_t axis = 0; axis < board::kAxes; axis++) {
    out[axis] = bases[axis] + (p.active ? play(axis).advance(axis, sent(p.segment, p.ticks, axis)) : 0);
  }
}

int32_t position(uint8_t axis) {
  if (axis >= board::kAxes) {
    return 0;
  }
  int32_t all[board::kAxes];
  positions(all);
  return all[axis];
}

void setPosition(uint8_t axis, int32_t position) {
  if (axis >= board::kAxes) {
    return;
  }
  int32_t all[board::kAxes];
  positions(all);
  bases[axis] += position - all[axis];
}

int32_t limitPosition(uint8_t axis) { return axis < board::kAxes ? limitPositions[axis] : 0; }

Mask reachedLimits() {
  collect();
  Mask reached = limitsReached;
  limitsReached = 0;
  return reached;
}

void tick() {
  Mask ending = raised;
  if (ending != 0) {
    Mask b = 1;
    for (uint8_t axis = 0; axis < board::kAxes; axis++, b = static_cast<Mask>(b << 1)) {
      if ((ending & b) != 0) {
        endPulse(axis, b);
      }
    }
    raised = 0;
  }
  if (!active) {
    // Nothing steps on the tick a segment starts from idle, so its DIR
    // pins settle first.
    if (head != tail) {
      start();
    }
    return;
  }
  const Segment& segment = queue[head];
  Mask pulsed = 0;
  Mask b = 1;
  for (uint8_t axis = 0; axis < board::kAxes; axis++, b = static_cast<Mask>(b << 1)) {
    if ((moving & b) == 0) {
      continue;
    }
    uint16_t sum = static_cast<uint16_t>(accumulators[axis] + segment.steps[axis]);
    if (sum >= kSegmentTicks) {
      sum = static_cast<uint16_t>(sum - kSegmentTicks);
      startPulse(axis, b);
      pulsed |= b;
    }
    accumulators[axis] = sum;
  }
  raised = pulsed;
  if (--left == 0) {
    // The segment's place is left for the main loop to count and free.
    head = next(head);
    active = false;
    if (head != tail) {
      start();
    }
  }
}

}  // namespace stepper
