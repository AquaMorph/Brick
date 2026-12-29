/*
 * The keys that run Brick's commands, for QMK, whatever keyboard shortcuts
 * are set in Brick. README.md beside this file says how to use them.
 *
 * Brick's tests compare this with crates/brick/src/firmware_keys.rs.
 *
 * SPDX-License-Identifier: MIT
 */

/* Every tab */
#define BRICK_EMERGENCY_STOP      MEH(KC_E)
#define BRICK_TAB_DIRECT          MEH(KC_F13)
#define BRICK_TAB_AUDIO           MEH(KC_F14)
#define BRICK_TAB_LIGHTING        MEH(KC_F15)
#define BRICK_TAB_CINEMATOGRAPHY  MEH(KC_F16)
#define BRICK_TAB_MOCO            MEH(KC_F17)
#define BRICK_TAB_ANIMATION       MEH(KC_F18)
#define BRICK_TAB_EXPORT          MEH(KC_F19)
#define BRICK_NEXT_TAB            MEH(KC_BSLS)
#define BRICK_PREVIOUS_TAB        MEH(KC_GRV)
#define BRICK_NEW_PROJECT         MEH(KC_F)
#define BRICK_OPEN_PROJECT        MEH(KC_I)
#define BRICK_SAVE_PROJECT_AS     MEH(KC_S)
#define BRICK_CLOSE_PROJECT       MEH(KC_W)
#define BRICK_SETTINGS            MEH(KC_F20)
#define BRICK_QUIT                MEH(KC_Q)

/* Whichever tab is shown */
#define BRICK_PLAY                MEH(KC_SPC)
#define BRICK_FIRST_FRAME         MEH(KC_HOME)
#define BRICK_PREVIOUS_FRAME      MEH(KC_COMM)
#define BRICK_NEXT_FRAME          MEH(KC_DOT)
#define BRICK_LAST_FRAME          MEH(KC_END)
#define BRICK_LIVE_OR_DESELECT    MEH(KC_SLSH)
#define BRICK_REMOVE              MEH(KC_Z)
#define BRICK_UNDO                MEH(KC_U)
#define BRICK_REDO                MEH(KC_Y)
#define BRICK_XSHEET              MEH(KC_X)
#define BRICK_NOTES               MEH(KC_N)
#define BRICK_CAPTURE             MEH(KC_ENT)

/* Lighting, MOCO, and Audio */
#define BRICK_ADD_KEY             MEH(KC_K)
#define BRICK_KEY_ALL_MOTORS      MEH(KC_J)
#define BRICK_SELECT_ALL_KEYS     MEH(KC_A)
#define BRICK_PREVIOUS_KEY        MEH(KC_LBRC)
#define BRICK_NEXT_KEY            MEH(KC_RBRC)
#define BRICK_MOVE_EARLIER        MEH(KC_SCLN)
#define BRICK_MOVE_LATER          MEH(KC_QUOT)
#define BRICK_UP                  MEH(KC_EQL)
#define BRICK_DOWN                MEH(KC_MINS)
/* The lane above and below, or on Animation the overlay and the guides */
#define BRICK_OVERLAY             MEH(KC_O)
#define BRICK_GUIDES              MEH(KC_G)

/* A mouth on Audio, or how many frames to capture on Animation (0 is 10) */
#define BRICK_DIGIT_1             MEH(KC_1)
#define BRICK_DIGIT_2             MEH(KC_2)
#define BRICK_DIGIT_3             MEH(KC_3)
#define BRICK_DIGIT_4             MEH(KC_4)
#define BRICK_DIGIT_5             MEH(KC_5)
#define BRICK_DIGIT_6             MEH(KC_6)
#define BRICK_DIGIT_7             MEH(KC_7)
#define BRICK_DIGIT_8             MEH(KC_8)
#define BRICK_DIGIT_9             MEH(KC_9)
#define BRICK_DIGIT_0             MEH(KC_0)

/* Animation */
#define BRICK_CAPTURE_COUNT       MEH(KC_C)
#define BRICK_REMOVE_PREVIOUS     MEH(KC_B)
#define BRICK_REPLACE             MEH(KC_P)
#define BRICK_LOOP                MEH(KC_L)
#define BRICK_LAST_FRAMES         MEH(KC_BSPC)
#define BRICK_HIGH_RES            MEH(KC_H)
#define BRICK_TIMELINE            MEH(KC_T)
#define BRICK_WIDER_FRAMES        MEH(KC_PPLS)
#define BRICK_NARROWER_FRAMES     MEH(KC_INS)
#define BRICK_REFERENCE           MEH(KC_V)
#define BRICK_DRAWING             MEH(KC_D)
#define BRICK_MUTE                MEH(KC_M)
