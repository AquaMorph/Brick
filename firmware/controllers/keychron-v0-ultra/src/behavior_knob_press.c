/*
 * The knob's press: what the key held has for it (behavior_knob_key.c), or
 * its own behavior otherwise.
 *
 * SPDX-License-Identifier: MIT
 */

#define DT_DRV_COMPAT brick_behavior_knob_press

#include <zephyr/device.h>
#include <zephyr/kernel.h>

#include <drivers/behavior.h>
#include <zmk/behavior.h>
#include <zmk/keymap.h>

#include "../brick_knob_key.h"

BUILD_ASSERT(DT_NUM_INST_STATUS_OKAY(DT_DRV_COMPAT) == 1, "the pad has one knob");

static struct zmk_behavior_binding own = ZMK_KEYMAP_EXTRACT_BINDING(0, DT_DRV_INST(0));

/* Whether the press ran its own behavior, which must be let go too. */
static bool running;

static int pressed(struct zmk_behavior_binding *binding, struct zmk_behavior_binding_event event) {
    running = !brick_knob_key_press(event.position, event.layer);
    return running ? behavior_keymap_binding_pressed(&own, event) : ZMK_BEHAVIOR_OPAQUE;
}

static int released(struct zmk_behavior_binding *binding, struct zmk_behavior_binding_event event) {
    if (!running) {
        return ZMK_BEHAVIOR_OPAQUE;
    }
    running = false;
    return behavior_keymap_binding_released(&own, event);
}

static int init(const struct device *dev) { return 0; }

static const struct behavior_driver_api api = {
    .binding_pressed = pressed,
    .binding_released = released,
};

BEHAVIOR_DT_INST_DEFINE(0, init, NULL, NULL, NULL, POST_KERNEL,
                        CONFIG_KERNEL_INIT_PRIORITY_DEFAULT, &api);
