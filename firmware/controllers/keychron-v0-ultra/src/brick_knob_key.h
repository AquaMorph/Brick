/*
 * The key that gives the knob another use while it is held
 * (behavior_knob_key.c).
 *
 * SPDX-License-Identifier: MIT
 */

#pragma once

#include <stdbool.h>
#include <stdint.h>

/* Takes a turn of the knob on a layer, clockwise if positive. False if the
 * key is not held there, so the knob does what it does on the layer. */
bool brick_knob_key_turn(int clicks, uint32_t position, uint8_t on);
