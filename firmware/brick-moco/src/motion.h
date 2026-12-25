// The motion planner (MF7, MF8, MF9, MF15). It turns a move, a jog, or a
// stop into 5 ms segments for the step generator, a few at a time, from the
// main loop, so the floating point math stays out of the interrupt.
//
// A move takes every axis it names from where it is to its target along
// one shared curve, so they start together, arrive together, and keep in
// proportion on the way: the curve speeds up at a steady rate, cruises, and
// slows down at the same rate, no faster or harder than the slowest axis
// allows. A jog runs each axis at the speed it was last given, speeding up
// and slowing down at the axis's own rate, until it is given 0 or the host
// stops renewing it.
#pragma once

#include <stdint.h>

#include "stepper.h"

namespace motion {

enum class State : uint8_t {
  kIdle,
  kMoving,
  kJogging,
  // Slowing to a stop, after `stop` or a jog that was not renewed.
  kStopping,
};

// Why a motion ended.
enum class End : uint8_t {
  // A move reached its targets.
  kDone,
  // `stop`, or a jog given 0 on every axis, brought it to rest.
  kStop,
  // `halt` stopped it at once.
  kHalt,
  // A jog was not renewed in time.
  kTimeout,
};

// Starts idle, with nothing planned.
void begin();

// Takes each axis's position from the step generator again, after the host
// said where the axes are. Only while idle.
void resync();

// The fastest an axis may go, in steps a second: its own limit, or the
// step generator's.
uint32_t topSpeed(uint8_t axis);

State state();

// Whether the motion is a jog, which `jog` may change.
bool jogging();

// Moves the axes in `mask` to `targets`, indexed by axis, which the caller
// has checked are within their limits, taking at least `minMs`, and sets
// `ms` to how long it will take, in whole 5 ms segments. Only from idle.
// False, starting nothing, for a move that would take over an hour.
bool move(stepper::Mask mask, const int32_t* targets, uint32_t minMs, uint32_t& ms);

// Sets the jog speed of the axes in `mask` to `speeds`, in steps a second,
// indexed by axis, which the caller has checked are within the axes'
// speeds, and renews the jog. From idle or a jog.
void jog(stepper::Mask mask, const int32_t* speeds);

// Slows every axis to a stop.
void stop();

// Stops every axis at once, without slowing down.
void halt();

// About how long the motion has left, in milliseconds; 0 for a jog.
uint32_t remaining();

// Keeps the step generator fed. Called on every pass of the main loop.
void poll();

// Plans the next segment, if the queue has room, and nothing else: safe to
// call while a request is being answered, as while a reply waits to go out.
void refill();

// Whether the motion has segments to plan and the queue is low, so the
// main loop plans before it takes a request.
bool hungry();

// True once after each motion ends, with why.
bool ended(End& why);

// Axes that came to rest at a soft limit while jogging toward it, since
// the last call, counted once the step generator has taken them there.
stepper::Mask limited();

// Where an axis that came to rest at a limit stopped.
int32_t limitPosition(uint8_t axis);

}  // namespace motion
