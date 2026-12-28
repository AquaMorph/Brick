/*
 * The keys that give the knob another use while one is held
 * (behavior_knob_key.c).
 *
 * SPDX-License-Identifier: MIT
 */

#pragma once

#include <stdbool.h>
#include <stdint.h>

/* Takes a turn of the knob on a layer, clockwise if positive. False if no
 * such key is held there, so the knob does what it does on the layer. */
bool brick_knob_key_turn(int clicks, uint32_t position, uint8_t on);

/* Takes a press of the knob on a layer. False if no such key is held there,
 * or it has no use for it. */
bool brick_knob_key_press(uint32_t position, uint8_t on);
