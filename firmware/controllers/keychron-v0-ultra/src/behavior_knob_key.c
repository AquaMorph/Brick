/*
 * A key with two uses: let go without using the knob, it runs its first
 * behavior, and while it is held each click of the knob runs its second,
 * clockwise, or third, and pressing the knob its fourth, if it has one.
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

struct knob_key {
    struct zmk_behavior_binding press;
    struct zmk_behavior_binding clockwise;
    struct zmk_behavior_binding counterclockwise;
    struct zmk_behavior_binding knob_press;
    bool has_knob_press;
    uint32_t tap_ms;
};

/* The key held, the last one pressed of several, and whether the knob was
 * used since. */
static const struct device *held;
static bool used;
/* The layer it was pressed on, whose knob it takes. */
static uint8_t layer;

static void tap(const struct knob_key *key, struct zmk_behavior_binding binding,
                uint32_t position) {
    /* The queue waits in microseconds. */
    zmk_behavior_queue_add(position, binding, true, key->tap_ms * 1000);
    zmk_behavior_queue_add(position, binding, false, 0);
}

bool brick_knob_key_turn(int clicks, uint32_t position, uint8_t on) {
    if (held == NULL || on != layer) {
        return false;
    }
    const struct knob_key *key = held->config;
    used = true;
    for (int i = abs(clicks); i > 0; i--) {
        tap(key, clicks > 0 ? key->clockwise : key->counterclockwise, position);
    }
    return true;
}

bool brick_knob_key_press(uint32_t position, uint8_t on) {
    if (held == NULL || on != layer) {
        return false;
    }
    const struct knob_key *key = held->config;
    if (!key->has_knob_press) {
        return false;
    }
    used = true;
    tap(key, key->knob_press, position);
    return true;
}

static int pressed(struct zmk_behavior_binding *binding, struct zmk_behavior_binding_event event) {
    held = zmk_behavior_get_binding(binding->behavior_dev);
    used = false;
    layer = event.layer;
    return ZMK_BEHAVIOR_OPAQUE;
}

static int released(struct zmk_behavior_binding *binding, struct zmk_behavior_binding_event event) {
    /* One let go after another was pressed does nothing. */
    if (held != zmk_behavior_get_binding(binding->behavior_dev)) {
        return ZMK_BEHAVIOR_OPAQUE;
    }
    if (!used) {
        const struct knob_key *key = held->config;
        tap(key, key->press, event.position);
    }
    held = NULL;
    return ZMK_BEHAVIOR_OPAQUE;
}

static int init(const struct device *dev) { return 0; }

static const struct behavior_driver_api api = {
    .binding_pressed = pressed,
    .binding_released = released,
};

#define KNOB_KEY(n)                                                                                \
    BUILD_ASSERT(DT_INST_PROP_LEN(n, bindings) >= 3, "a key needs a press and two turns");         \
    static const struct knob_key knob_key_##n = {                                                  \
        .press = ZMK_KEYMAP_EXTRACT_BINDING(0, DT_DRV_INST(n)),                                    \
        .clockwise = ZMK_KEYMAP_EXTRACT_BINDING(1, DT_DRV_INST(n)),                                \
        .counterclockwise = ZMK_KEYMAP_EXTRACT_BINDING(2, DT_DRV_INST(n)),                         \
        .knob_press = COND_CODE_1(DT_INST_PROP_HAS_IDX(n, bindings, 3),                            \
                                  (ZMK_KEYMAP_EXTRACT_BINDING(3, DT_DRV_INST(n))), ({0})),         \
        .has_knob_press = DT_INST_PROP_HAS_IDX(n, bindings, 3),                                    \
        .tap_ms = DT_INST_PROP(n, tap_ms),                                                         \
    };                                                                                             \
    BEHAVIOR_DT_INST_DEFINE(n, init, NULL, NULL, &knob_key_##n, POST_KERNEL,                       \
                            CONFIG_KERNEL_INIT_PRIORITY_DEFAULT, &api);

DT_INST_FOREACH_STATUS_OKAY(KNOB_KEY)
