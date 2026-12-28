/*
 * The knob as a tab wheel (behavior_tab_wheel.c).
 *
 * SPDX-License-Identifier: MIT
 */

#pragma once

#include <stdbool.h>
#include <stdint.h>

/* How many tabs Brick has. */
#define BRICK_TABS 7

/* Turns the wheel, clockwise if positive. False if its key is not held, so
 * the knob does what it does on the layer. */
bool brick_tabs_turn(int clicks, uint32_t position);
