#include "stepper.h"

#include "hal/hal.h"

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

// Segments waiting: the tick takes from head, the main loop adds at tail,
// and one place is always left empty to tell full from empty.
Segment queue[kQueue];
volatile uint8_t head = 0;
volatile uint8_t tail = 0;

// The running segment, which only the tick touches once it is loaded.
Segment running;
volatile bool active = false;
uint16_t left = 0;
uint16_t accumulators[board::kAxes];
// Axes with steps in the running segment.
Mask moving = 0;
// Axes whose pulse started on the last tick, to end on this one.
Mask raised = 0;
// The direction each DIR pin shows, as Segment::negative does.
Mask shown = 0;

// Where each axis was when the running segment started, or is when none
// is running. The tick adds a segment's steps as it ends, rather than
// counting each pulse, which on an AVR board halves the cost of a step.
volatile int32_t bases[board::kAxes];

// The tick's helpers are always inlined: on an AVR board a call from the
// interrupt costs more than the work.
#define BRICK_MOCO_INLINE inline __attribute__((always_inline))

BRICK_MOCO_INLINE Mask bit(uint8_t axis) { return static_cast<Mask>(1u << axis); }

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

BRICK_MOCO_INLINE void showDirection(uint8_t axis, bool negative) {
  if (negative != ((reversed & bit(axis)) != 0)) {
    dirPins[axis].high();
  } else {
    dirPins[axis].low();
  }
}

// The steps `axis` has sent in the running segment, toward its direction.
// The accumulator starts at T/2 and gains n a tick, and a step takes T off
// it, so after k ticks it has stepped floor((T/2 + k*n) / T) times: the
// same count as the pulses, without the tick keeping one. Interrupts must
// be off.
int32_t sent(uint8_t axis) {
  Mask b = bit(axis);
  if (!active || (moving & b) == 0) {
    return 0;
  }
  uint32_t ticks = static_cast<uint32_t>(kSegmentTicks - left);
  uint32_t reached = kSegmentTicks / 2 + ticks * running.steps[axis];
  int32_t steps = static_cast<int32_t>(reached / kSegmentTicks);
  return (running.negative & b) != 0 ? -steps : steps;
}

// Adds the running segment's steps to the axes' positions, as it ends.
BRICK_MOCO_INLINE void finish() {
  Mask b = 1;
  for (uint8_t axis = 0; axis < board::kAxes; axis++, b = static_cast<Mask>(b << 1)) {
    if ((moving & b) == 0) {
      continue;
    }
    if ((running.negative & b) != 0) {
      bases[axis] -= running.steps[axis];
    } else {
      bases[axis] += running.steps[axis];
    }
  }
  moving = 0;
  active = false;
}

// Starts the next segment, at the end of a tick, so DIR pins set here have
// a whole tick before the first pulse that needs them.
BRICK_MOCO_INLINE void load() {
  if (head == tail) {
    return;
  }
  running = queue[head];
  head = static_cast<uint8_t>((head + 1) & (kQueue - 1));
  moving = 0;
  for (uint8_t axis = 0; axis < board::kAxes; axis++) {
    if (running.steps[axis] == 0) {
      continue;
    }
    Mask b = bit(axis);
    moving |= b;
    // Starting halfway spreads the steps evenly with a half gap at each
    // end, so a segment's last tick never steps and the pulses of two
    // segments never touch (MF15).
    accumulators[axis] = kSegmentTicks / 2;
    bool negative = (running.negative & b) != 0;
    if (negative != ((shown & b) != 0)) {
      showDirection(axis, negative);
      shown ^= b;
    }
  }
  left = kSegmentTicks;
  active = true;
}

}  // namespace

void begin() {
  {
    hal::InterruptLock lock;
    head = 0;
    tail = 0;
    active = false;
    moving = 0;
    raised = 0;
    shown = 0;
    stepLows = 0;
    reversed = 0;
    for (uint8_t axis = 0; axis < board::kAxes; axis++) {
      bases[axis] = 0;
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
  if (!stepPins[axis].attach(stepPin) || !dirPins[axis].attach(dirPin)) {
    detach(axis);
    return false;
  }
  hal::InterruptLock lock;
  Mask b = bit(axis);
  stepLows = stepLow ? static_cast<Mask>(stepLows | b) : static_cast<Mask>(stepLows & ~b);
  reversed = reverse ? static_cast<Mask>(reversed | b) : static_cast<Mask>(reversed & ~b);
  endPulse(axis, b);
  showDirection(axis, (shown & b) != 0);
  return true;
}

void detach(uint8_t axis) {
  if (axis >= board::kAxes) {
    return;
  }
  stepPins[axis].detach();
  dirPins[axis].detach();
}

bool push(const Segment& segment) {
  hal::InterruptLock lock;
  uint8_t next = static_cast<uint8_t>((tail + 1) & (kQueue - 1));
  if (next == head) {
    return false;
  }
  queue[tail] = segment;
  tail = next;
  return true;
}

uint8_t room() {
  hal::InterruptLock lock;
  return static_cast<uint8_t>(kQueue - 1 - ((tail - head) & (kQueue - 1)));
}

uint8_t queued() {
  hal::InterruptLock lock;
  return static_cast<uint8_t>(((tail - head) & (kQueue - 1)) + (active ? 1 : 0));
}

bool busy() {
  hal::InterruptLock lock;
  return active || head != tail;
}

void halt() {
  hal::InterruptLock lock;
  head = tail;
  if (active) {
    // The pulses sent so far count; the rest of the segment never runs.
    for (uint8_t axis = 0; axis < board::kAxes; axis++) {
      bases[axis] += sent(axis);
    }
  }
  active = false;
  moving = 0;
}

int32_t position(uint8_t axis) {
  if (axis >= board::kAxes) {
    return 0;
  }
  hal::InterruptLock lock;
  return bases[axis] + sent(axis);
}

void setPosition(uint8_t axis, int32_t position) {
  if (axis >= board::kAxes) {
    return;
  }
  hal::InterruptLock lock;
  bases[axis] = position - sent(axis);
}

void tick() {
  if (raised != 0) {
    Mask b = 1;
    for (uint8_t axis = 0; axis < board::kAxes; axis++, b = static_cast<Mask>(b << 1)) {
      if ((raised & b) != 0) {
        endPulse(axis, b);
      }
    }
    raised = 0;
  }
  if (!active) {
    // Nothing steps on the tick a segment starts from idle, so its DIR
    // pins settle first.
    load();
    return;
  }
  Mask b = 1;
  for (uint8_t axis = 0; axis < board::kAxes; axis++, b = static_cast<Mask>(b << 1)) {
    if ((moving & b) == 0) {
      continue;
    }
    uint16_t sum = static_cast<uint16_t>(accumulators[axis] + running.steps[axis]);
    if (sum >= kSegmentTicks) {
      sum = static_cast<uint16_t>(sum - kSegmentTicks);
      startPulse(axis, b);
      raised |= b;
    }
    accumulators[axis] = sum;
  }
  if (--left == 0) {
    finish();
    load();
  }
}

}  // namespace stepper
