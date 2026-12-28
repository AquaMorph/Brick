/*
 * What the rest of the firmware asks of Brick's link (brick_link.c).
 *
 * SPDX-License-Identifier: MIT
 */

#pragma once

#include <stdbool.h>

struct zmk_keycode_state_changed;

/* Whether a key went to Brick, so it is not typed. */
bool brick_link_take(const struct zmk_keycode_state_changed *ev);

/* Whether Brick is taking a picture. */
bool brick_link_capturing(void);

/* Whether an emergency stop holds the rig. */
bool brick_link_emergency(void);
