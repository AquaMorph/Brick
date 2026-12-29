/*
 * The keys that run Brick's commands, for ZMK, whatever keyboard shortcuts
 * are set in Brick. README.md beside this file says how to use them.
 *
 * Brick's tests compare this with crates/brick/src/firmware_keys.rs.
 *
 * SPDX-License-Identifier: MIT
 */

/* Every tab */
#define BRICK_EMERGENCY_STOP      LC(LA(LS(E)))
#define BRICK_TAB_DIRECT          LC(LA(LS(F13)))
#define BRICK_TAB_AUDIO           LC(LA(LS(F14)))
#define BRICK_TAB_LIGHTING        LC(LA(LS(F15)))
#define BRICK_TAB_CINEMATOGRAPHY  LC(LA(LS(F16)))
#define BRICK_TAB_MOCO            LC(LA(LS(F17)))
#define BRICK_TAB_ANIMATION       LC(LA(LS(F18)))
#define BRICK_TAB_EXPORT          LC(LA(LS(F19)))
#define BRICK_NEXT_TAB            LC(LA(LS(BSLH)))
#define BRICK_PREVIOUS_TAB        LC(LA(LS(GRAVE)))
#define BRICK_NEW_PROJECT         LC(LA(LS(F)))
#define BRICK_OPEN_PROJECT        LC(LA(LS(I)))
#define BRICK_SAVE_PROJECT_AS     LC(LA(LS(S)))
#define BRICK_CLOSE_PROJECT       LC(LA(LS(W)))
#define BRICK_SETTINGS            LC(LA(LS(F20)))
#define BRICK_QUIT                LC(LA(LS(Q)))

/* Whichever tab is shown */
#define BRICK_PLAY                LC(LA(LS(SPACE)))
#define BRICK_FIRST_FRAME         LC(LA(LS(HOME)))
#define BRICK_PREVIOUS_FRAME      LC(LA(LS(COMMA)))
#define BRICK_NEXT_FRAME          LC(LA(LS(DOT)))
#define BRICK_LAST_FRAME          LC(LA(LS(END)))
#define BRICK_LIVE_OR_DESELECT    LC(LA(LS(SLASH)))
#define BRICK_REMOVE              LC(LA(LS(Z)))
#define BRICK_UNDO                LC(LA(LS(U)))
#define BRICK_REDO                LC(LA(LS(Y)))
#define BRICK_XSHEET              LC(LA(LS(X)))
#define BRICK_NOTES               LC(LA(LS(N)))
#define BRICK_CAPTURE             LC(LA(LS(RET)))

/* Lighting, MOCO, and Audio */
#define BRICK_ADD_KEY             LC(LA(LS(K)))
#define BRICK_KEY_ALL_MOTORS      LC(LA(LS(J)))
#define BRICK_SELECT_ALL_KEYS     LC(LA(LS(A)))
#define BRICK_PREVIOUS_KEY        LC(LA(LS(LBKT)))
#define BRICK_NEXT_KEY            LC(LA(LS(RBKT)))
#define BRICK_MOVE_EARLIER        LC(LA(LS(SEMI)))
#define BRICK_MOVE_LATER          LC(LA(LS(SQT)))
#define BRICK_UP                  LC(LA(LS(EQUAL)))
#define BRICK_DOWN                LC(LA(LS(MINUS)))
/* The lane above and below, or on Animation the overlay and the guides */
#define BRICK_OVERLAY             LC(LA(LS(O)))
#define BRICK_GUIDES              LC(LA(LS(G)))

/* A mouth on Audio, or how many frames to capture on Animation (0 is 10) */
#define BRICK_DIGIT_1             LC(LA(LS(N1)))
#define BRICK_DIGIT_2             LC(LA(LS(N2)))
#define BRICK_DIGIT_3             LC(LA(LS(N3)))
#define BRICK_DIGIT_4             LC(LA(LS(N4)))
#define BRICK_DIGIT_5             LC(LA(LS(N5)))
#define BRICK_DIGIT_6             LC(LA(LS(N6)))
#define BRICK_DIGIT_7             LC(LA(LS(N7)))
#define BRICK_DIGIT_8             LC(LA(LS(N8)))
#define BRICK_DIGIT_9             LC(LA(LS(N9)))
#define BRICK_DIGIT_0             LC(LA(LS(N0)))

/* Animation */
#define BRICK_CAPTURE_COUNT       LC(LA(LS(C)))
#define BRICK_REMOVE_PREVIOUS     LC(LA(LS(B)))
#define BRICK_REPLACE             LC(LA(LS(P)))
#define BRICK_LOOP                LC(LA(LS(L)))
#define BRICK_LAST_FRAMES         LC(LA(LS(BSPC)))
#define BRICK_HIGH_RES            LC(LA(LS(H)))
#define BRICK_TIMELINE            LC(LA(LS(T)))
#define BRICK_WIDER_FRAMES        LC(LA(LS(KP_PLUS)))
#define BRICK_NARROWER_FRAMES     LC(LA(LS(INS)))
#define BRICK_REFERENCE           LC(LA(LS(V)))
#define BRICK_DRAWING             LC(LA(LS(D)))
#define BRICK_MUTE                LC(LA(LS(M)))
