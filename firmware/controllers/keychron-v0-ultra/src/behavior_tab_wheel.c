/*
 * A key that turns the knob into a tab wheel: held, each click of the knob
 * goes to Brick's next or previous tab, around the ends, and the pad to its
 * layer. Pressed without a turn, it does nothing.
 *
 * The keys, the knob, and the queue of macros all run in the system work
 * queue, so nothing here needs a lock.
 *
 * SPDX-License-Identifier: MIT
 */

#define DT_DRV_COMPAT brick_behavior_tab_wheel

#include <zephyr/device.h>
#include <zephyr/kernel.h>

#include <drivers/behavior.h>
#include <zmk/behavior.h>
#include <zmk/keymap.h>

#include "../brick_link.h"
#include "../brick_tabs.h"

#define TABS DT_INST_PROP_LEN(0, bindings)

/* What steps forward to each tab, in Brick's order. */
static const struct zmk_behavior_binding tabs[] = {
    LISTIFY(DT_INST_PROP_LEN(0, bindings), ZMK_KEYMAP_EXTRACT_BINDING, (, ), DT_DRV_INST(0))};
BUILD_ASSERT(TABS == BRICK_TABS, "the wheel does not have every tab");

static bool held;

static void run(struct zmk_behavior_binding binding, uint32_t position) {
    struct zmk_behavior_binding_event event = {.position = position, .timestamp = k_uptime_get()};
    behavior_keymap_binding_pressed(&binding, event);
    behavior_keymap_binding_released(&binding, event);
}

bool brick_tabs_turn(int clicks, uint32_t position) {
    if (!held) {
        return false;
    }
    int step = clicks > 0 ? 1 : -1;
    for (; clicks != 0; clicks -= step) {
        int at = (brick_link_tab() - 1 + step + TABS) % TABS;
        /* Now rather than once the macro runs, for the click after this. */
        brick_link_set_tab(at + 1);
        /* The tab's layer, but a step in Brick, which may be on another tab
         * than the pad knows when it is not linked. */
        struct zmk_behavior_binding go = tabs[at];
        if (step < 0) {
            go.param1 = DT_INST_PROP(0, previous);
        }
        run(go, position);
    }
    return true;
}

static int pressed(struct zmk_behavior_binding *binding, struct zmk_behavior_binding_event event) {
    held = true;
    return ZMK_BEHAVIOR_OPAQUE;
}

static int released(struct zmk_behavior_binding *binding, struct zmk_behavior_binding_event event) {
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
