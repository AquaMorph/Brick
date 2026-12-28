/*
 * A key with two uses: let go without a turn of the knob, it runs its first
 * behavior, and while it is held each click of the knob runs its second,
 * clockwise, or third.
 *
 * The keys and the knob run in the system work queue, so nothing here needs a
 * lock.
 *
 * SPDX-License-Identifier: MIT
 */

#define DT_DRV_COMPAT brick_behavior_knob_key

#include <stdlib.h>

#include <zephyr/device.h>
#include <zephyr/kernel.h>

#include <drivers/behavior.h>
#include <zmk/behavior.h>
#include <zmk/behavior_queue.h>
#include <zmk/keymap.h>

#include "../brick_knob_key.h"

BUILD_ASSERT(DT_NUM_INST_STATUS_OKAY(DT_DRV_COMPAT) == 1, "only one key can have the knob");
BUILD_ASSERT(DT_INST_PROP_LEN(0, bindings) == 3, "the key needs a press and two turns");

static const struct zmk_behavior_binding press = ZMK_KEYMAP_EXTRACT_BINDING(0, DT_DRV_INST(0));
static const struct zmk_behavior_binding clockwise = ZMK_KEYMAP_EXTRACT_BINDING(1, DT_DRV_INST(0));
static const struct zmk_behavior_binding counterclockwise =
    ZMK_KEYMAP_EXTRACT_BINDING(2, DT_DRV_INST(0));

static bool held;
static bool turned;
/* The layer it was pressed on, whose knob it takes. */
static uint8_t layer;

static void tap(struct zmk_behavior_binding binding, uint32_t position) {
    /* The queue waits in microseconds. */
    zmk_behavior_queue_add(position, binding, true, DT_INST_PROP(0, tap_ms) * 1000);
    zmk_behavior_queue_add(position, binding, false, 0);
}

bool brick_knob_key_turn(int clicks, uint32_t position, uint8_t on) {
    if (!held || on != layer) {
        return false;
    }
    turned = true;
    for (int i = abs(clicks); i > 0; i--) {
        tap(clicks > 0 ? clockwise : counterclockwise, position);
    }
    return true;
}

static int pressed(struct zmk_behavior_binding *binding, struct zmk_behavior_binding_event event) {
    held = true;
    turned = false;
    layer = event.layer;
    return ZMK_BEHAVIOR_OPAQUE;
}

static int released(struct zmk_behavior_binding *binding, struct zmk_behavior_binding_event event) {
    if (held && !turned) {
        tap(press, event.position);
    }
    held = false;
    return ZMK_BEHAVIOR_OPAQUE;
}

static int init(const struct device *dev) { return 0; }

static const struct behavior_driver_api api = {
    .binding_pressed = pressed,
    .binding_released = released,
};

BEHAVIOR_DT_INST_DEFINE(0, init, NULL, NULL, NULL, POST_KERNEL,
                        CONFIG_KERNEL_INIT_PRIORITY_DEFAULT, &api);
