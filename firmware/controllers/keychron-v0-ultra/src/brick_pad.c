/*
 * The pad's lights: each key in the color of what it does on the layer it is
 * on, and dark where it does nothing.
 *
 * SPDX-License-Identifier: MIT
 */

#include <zephyr/devicetree.h>
#include <zephyr/kernel.h>
#include <zephyr/sys/util.h>
#include <zmk/keymap.h>

#include "../brick_link.h"
#include "rgb_index.h"

void zmk_rgb_matrix_set_color(int index, uint8_t red, uint8_t green, uint8_t blue);

#define LAYERS 8
#define KEYS 31

/* How long the emergency stop's light is on, then off, in ms. */
#define BLINK 400

#define KEYMAP DT_INST(0, zmk_keymap)

/*
 * The firmware reads every layer's knob binding as it starts and crashes on a
 * missing one. A pad that crashes there never brings up USB, so it could not
 * be flashed again. Refuse to build it.
 */
#define CHECK_LAYER(node)                                                                          \
    BUILD_ASSERT(DT_NODE_HAS_PROP(node, sensor_bindings), "a layer has no sensor-bindings");       \
    BUILD_ASSERT(DT_PROP_LEN(node, bindings) == KEYS, "a layer has the wrong number of keys");
DT_FOREACH_CHILD(KEYMAP, CHECK_LAYER)
BUILD_ASSERT(ZMK_KEYMAP_LAYERS_LEN == LAYERS, "the lights and the keymap have different layers");

enum color {
    ____, /* Nothing */
    STOP, /* The emergency stop */
    SHOT, /* Capture, or add a key */
    MOVE, /* Move through the frames, and play */
    STEP, /* Move between keys, or move one */
    EDIT, /* Undo and redo */
    KILL, /* Remove, or replace */
    VIEW, /* Show or hide something */
    TYPE, /* Digits, mouths, and typing */
    TABS, /* Another tab */
    HERE, /* This tab */
    COLORS,
};

static const uint8_t colors[COLORS][3] = {
    [STOP] = {255, 0, 0},    [SHOT] = {0, 255, 40},   [MOVE] = {0, 70, 255},
    [STEP] = {0, 200, 200}, [EDIT] = {130, 0, 255},  [KILL] = {255, 70, 0},
    [VIEW] = {255, 0, 110},  [TYPE] = {255, 170, 60}, [TABS] = {36, 36, 36},
    [HERE] = {255, 255, 255},
};

/* As the keys are laid out, without the knob, which has no light. */
static const uint8_t lights[LAYERS][RGB_MATRIX_LED_COUNT] = {
    /* Animation */
    {
              KILL, KILL, KILL, STOP,
        HERE, VIEW, EDIT, EDIT, VIEW,
        TABS, MOVE, MOVE, MOVE, SHOT,
        TABS, MOVE, MOVE, MOVE,
        TABS, VIEW, VIEW, VIEW, SHOT,
        TABS, MOVE,       SHOT,
    },
    /* Cinematography */
    {
              ____, ____, ____, STOP,
        TABS, ____, ____, ____, VIEW,
        HERE, ____, ____, ____, ____,
        TABS, ____, ____, ____,
        TABS, ____, ____, ____, SHOT,
        TABS, ____,       ____,
    },
    /* Lighting */
    {
              STEP, KILL, STEP, STOP,
        TABS, VIEW, EDIT, EDIT, VIEW,
        TABS, MOVE, MOVE, MOVE, STEP,
        HERE, MOVE, MOVE, MOVE,
        TABS, STEP, ____, STEP, SHOT,
        TABS, MOVE,       ____,
    },
    /* MOCO */
    {
              ____, KILL, ____, STOP,
        TABS, VIEW, EDIT, EDIT, VIEW,
        TABS, MOVE, STEP, MOVE, SHOT,
        TABS, MOVE, MOVE, MOVE,
        HERE, STEP, STEP, STEP, SHOT,
        TABS, MOVE,       ____,
    },
    /* Audio, whose tab is Fn and M3 */
    {
              STEP, KILL, STEP, STOP,
        TABS, VIEW, EDIT, EDIT, STEP,
        TABS, TYPE, TYPE, TYPE, STEP,
        TYPE, TYPE, TYPE, TYPE,
        TABS, TYPE, TYPE, TYPE, MOVE,
        TABS, TYPE,       VIEW,
    },
    /* Export, whose tab is Fn and M1 */
    {
              ____, ____, ____, STOP,
        TYPE, ____, ____, ____, ____,
        TABS, MOVE, ____, MOVE, ____,
        TABS, MOVE, MOVE, MOVE,
        TABS, ____, ____, ____, MOVE,
        TABS, MOVE,       ____,
    },
    /* Numbers */
    {
              KILL, KILL, MOVE, STOP,
        TABS, KILL, EDIT, EDIT, EDIT,
        TABS, TYPE, TYPE, TYPE, EDIT,
        TABS, TYPE, TYPE, TYPE,
        TABS, TYPE, TYPE, TYPE, SHOT,
        TABS, TYPE,       TYPE,
    },
    /* Fn */
    {
              MOVE, MOVE, MOVE, STOP,
        TYPE, MOVE, VIEW, VIEW, VIEW,
        TYPE, SHOT, SHOT, SHOT, VIEW,
        TYPE, SHOT, SHOT, SHOT,
        TYPE, VIEW, SHOT, SHOT, SHOT,
        HERE, SHOT,       VIEW,
    },
};

/*
 * Called once a frame of the lights is drawn, before it is sent. While Brick
 * takes a picture the pad is dark, so it does not light the set, and while an
 * emergency stop holds the rig its key blinks.
 */
void brick_pad_draw(uint8_t brightness) {
    const uint8_t *layer = lights[zmk_keymap_highest_layer_active()];
    bool dark = brick_link_capturing();
    bool blink = brick_link_emergency() && (k_uptime_get_32() / BLINK) % 2;
    for (int led = 0; led < RGB_MATRIX_LED_COUNT; led++) {
        bool off = dark || (blink && layer[led] == STOP);
        const uint8_t *color = colors[off ? ____ : layer[led]];
        zmk_rgb_matrix_set_color(led, color[0] * brightness / 255, color[1] * brightness / 255,
                                 color[2] * brightness / 255);
    }
}
