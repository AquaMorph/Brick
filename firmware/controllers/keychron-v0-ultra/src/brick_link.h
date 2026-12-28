/*
 * What the rest of the firmware asks of Brick's link (brick_link.c).
 *
 * SPDX-License-Identifier: MIT
 */

#pragma once

#include <stdbool.h>
#include <stdint.h>

struct zmk_keycode_state_changed;

/* Whether a key went to Brick, so it is not typed. */
bool brick_link_take(const struct zmk_keycode_state_changed *ev);

/* Swaps minus and Backspace while a number is typed in Brick. */
void brick_link_swap(struct zmk_keycode_state_changed *ev);

/* Whether the pad is a number pad for a number typed in Brick. */
bool brick_link_number(void);

/* The tab the pad is on, from 1 for Direct, linked or not. */
uint8_t brick_link_tab(void);
void brick_link_set_tab(uint8_t to);

/* Whether Brick is taking a picture, or was just asked to by a key. */
bool brick_link_dark(void);

/* Whether an emergency stop holds the rig. */
bool brick_link_emergency(void);
