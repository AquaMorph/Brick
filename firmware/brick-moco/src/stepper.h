// The step generator (MF15). The motion planner cuts every motion into 5 ms
// segments, each saying how many steps each axis takes in it and which
// way, and queues them here. A timer interrupt, the tick, spreads each
// segment's steps evenly over its ticks and pulses the STEP pins:
//
//   - a step pulse is high for one tick and low for at least one after;
//   - a DIR pin changes only at the end of a segment, at least one tick
//     after the last step pulse rose and at least one tick before the next;
//   - an axis's position counts every pulse sent, so it is exact.
//
// Everything here is for pulse drivers; the planner never needs to know
// which pins an axis has.
#pragma once

#include <stdint.h>

#include "boards/board.h"

namespace stepper {

// A bit for each axis.
using Mask = uint8_t;

// Ticks in a segment: 5 ms at every tick rate.
constexpr uint16_t kSegmentTicks = static_cast<uint16_t>(board::kTickHz / 200);
// The most steps an axis can take in a segment: a pulse takes two ticks.
constexpr uint16_t kSegmentSteps = kSegmentTicks / 2;
// The fastest an axis may be set to step, in steps a second, which leaves
// a step a segment spare for the planner's rounding.
constexpr uint32_t kMaxRate = board::kTickHz / 2 - 200;
// Segments queued ahead of the one running: 40 ms, so the main loop can be
// busy answering the host without the motion stopping.
constexpr uint8_t kQueue = 8;

struct Segment {
  // Axes stepping toward lower positions.
  Mask negative;
  // Steps each axis takes, at most kSegmentSteps.
  uint16_t steps[board::kAxes];
};

// Starts the tick, with every axis at 0, nothing queued, and no pins.
void begin();

// Drives `axis` from these pins. `stepLow` makes the pulses low instead of
// high, and `reverse` swaps the DIR pin's levels. False when either pin
// cannot be an output.
bool attach(uint8_t axis, uint8_t stepPin, uint8_t dirPin, bool stepLow, bool reverse);
void detach(uint8_t axis);

// Queues a segment after the others. False when the queue is full.
bool push(const Segment& segment);

// How many more segments the queue takes.
uint8_t room();

// Segments queued or running.
uint8_t queued();

// Whether a segment is queued or running.
bool busy();

// Stops at once, dropping every segment, without slowing down.
void halt();

// Where an axis is, in steps, counting every pulse sent.
int32_t position(uint8_t axis);

// Says where an axis is, without moving it. Only while not busy.
void setPosition(uint8_t axis, int32_t position);

// The interrupt, run kTickHz times a second by the hardware layer.
void tick();

}  // namespace stepper
