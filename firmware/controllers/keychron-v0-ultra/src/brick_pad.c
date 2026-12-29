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

/* The numbers' layer, and the lights of its Backspace and minus, which trade
 * places while a number is typed in Brick. */
#define NUMBERS 6
#define BACKSPACE_LED 1
#define MINUS_LED 8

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
    STEP, /* Move between keys or lanes, or move or drag something */
    EDIT, /* Undo and redo */
    KILL, /* Remove, or replace */
    VIEW, /* Show or hide something */
    TYPE, /* Digits, mouths, and typing */
    TABS, /* Hold for the tabs, or for Fn */
    HERE, /* Fn, while it is held */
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
        TABS, VIEW, EDIT, EDIT, KILL,
        STEP, MOVE, MOVE, MOVE, SHOT,
        VIEW, VIEW, VIEW, VIEW,
        ____, VIEW, VIEW, VIEW, SHOT,
        TABS, MOVE,       VIEW,
    },
    /* Cinematography */
    {
              ____, ____, ____, STOP,
        TABS, ____, ____, ____, VIEW,
        ____, ____, ____, ____, ____,
        ____, ____, ____, ____,
        ____, ____, ____, ____, SHOT,
        TABS, ____,       ____,
    },
    /* Lighting */
    {
              STEP, KILL, STEP, STOP,
        TABS, VIEW, EDIT, EDIT, VIEW,
        STEP, MOVE, MOVE, MOVE, STEP,
        STEP, MOVE, MOVE, MOVE,
        ____, STEP, ____, STEP, SHOT,
        TABS, MOVE,       ____,
    },
    /* MOCO */
    {
              ____, KILL, ____, STOP,
        TABS, VIEW, EDIT, EDIT, VIEW,
        STEP, MOVE, STEP, MOVE, SHOT,
        STEP, MOVE, MOVE, MOVE,
        ____, STEP, STEP, STEP, SHOT,
        TABS, MOVE,       ____,
    },
    /* Audio */
    {
              STEP, KILL, STEP, STOP,
        TABS, VIEW, EDIT, EDIT, STEP,
        STEP, TYPE, TYPE, TYPE, STEP,
        STEP, TYPE, TYPE, TYPE,
        ____, TYPE, TYPE, TYPE, MOVE,
        TABS, TYPE,       VIEW,
    },
    /* Export */
    {
              ____, ____, ____, STOP,
        TABS, ____, ____, ____, ____,
        ____, MOVE, ____, MOVE, ____,
        ____, MOVE, MOVE, MOVE,
        ____, ____, ____, ____, MOVE,
        TABS, MOVE,       ____,
    },
    /* Numbers */
    {
              KILL, KILL, MOVE, STOP,
        TABS, KILL, EDIT, EDIT, EDIT,
        ____, TYPE, TYPE, TYPE, EDIT,
        ____, TYPE, TYPE, TYPE,
        ____, TYPE, TYPE, TYPE, SHOT,
        TABS, TYPE,       TYPE,
    },
    /* Fn */
    {
              MOVE, MOVE, MOVE, STOP,
        ____, MOVE, VIEW, VIEW, VIEW,
        ____, SHOT, SHOT, SHOT, ____,
        ____, SHOT, SHOT, SHOT,
        TYPE, VIEW, SHOT, SHOT, SHOT,
        HERE, SHOT,       VIEW,
    },
};

/*
 * Called once a frame of the lights is drawn, before it is sent. While Brick
 * takes pictures, and from the press of a key that captures, the pad is dark,
 * so it does not light the set, and while an emergency stop holds the rig its
 * key blinks.
 */
void brick_pad_draw(uint8_t brightness) {
    uint8_t shown = zmk_keymap_highest_layer_active();
    const uint8_t *layer = lights[shown];
    bool swap = shown == NUMBERS && brick_link_number();
    bool dark = brick_link_dark();
    bool blink = brick_link_emergency() && (k_uptime_get_32() / BLINK) % 2;
    for (int led = 0; led < RGB_MATRIX_LED_COUNT; led++) {
        int as = !swap                  ? led
                 : led == MINUS_LED     ? BACKSPACE_LED
                 : led == BACKSPACE_LED ? MINUS_LED
                                        : led;
        bool off = dark || (blink && layer[as] == STOP);
        const uint8_t *color = colors[off ? ____ : layer[as]];
        zmk_rgb_matrix_set_color(led, color[0] * brightness / 255, color[1] * brightness / 255,
                                 color[2] * brightness / 255);
    }
}
