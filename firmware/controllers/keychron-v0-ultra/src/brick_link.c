/*
 * Brick's link to the pad (docs/specs/controller-link.md). Over Bluetooth it
 * is a GATT service of its own beside the keyboard's, and over the cable and
 * 2.4 GHz it shares the raw HID reports of the Keychron Launcher. While Brick
 * is linked, the keys kept for it go to it as numbers instead of being typed,
 * so no other program reacts to them, and the pad follows the tab Brick is on.
 *
 * Everything here runs in the system work queue, as the keys do, but
 * receiving over Bluetooth, which only queues what comes, and sending over
 * it, which has the keyboard's own queue. So nothing needs a lock, and nothing holds up a key.
 *
 * SPDX-License-Identifier: MIT
 */

#include <string.h>

#include <zephyr/bluetooth/bluetooth.h>
#include <zephyr/bluetooth/conn.h>
#include <zephyr/bluetooth/gatt.h>
#include <zephyr/bluetooth/uuid.h>
#include <zephyr/kernel.h>

#include <dt-bindings/zmk/hid_usage_pages.h>
#include <dt-bindings/zmk/modifiers.h>
#include <zmk/battery.h>
#include <zmk/endpoints.h>
#include <zmk/events/keycode_state_changed.h>
#include <zmk/keymap.h>

#include "brick_link.h"
#include "launcher/launcher.h"

/* The version of the messages the pad speaks. */
#define VERSION 1

/* The messages, by their first byte. */
#define HELLO 0x01
#define STATE 0x02
#define BYE 0x03
#define PAD_HELLO 0x81
#define ACTION 0x82
#define PAD_BRIGHTNESS 0x83

/* The longest message. */
#define MESSAGE_SIZE 32
/* The longest the pad sends. */
#define REPLY_SIZE 4

/* The first byte of a raw HID report that holds a message, which no command of
 * the Launcher starts with. The message follows, then zeros. */
#define RAW_HID_MARK 0xBC
#define RAW_HID_SIZE 32

/* What a state says besides the tab. */
#define CAPTURING BIT(0)
#define EMERGENCY BIT(1)
#define NUMBER BIT(2)

/* What the pad's hello says of its power. */
#define PLUGGED_IN BIT(0)

/* Brick says what it shows every 2 seconds. After this long without, it is
 * gone, and the pad types again. */
#define GONE_AFTER K_MSEC(6000)
/* How long the pad's own change of tab is left to reach Brick, in ms. */
#define SETTLE 1000
/* How long the pad is dark after a key that captures is pressed or let go,
 * unless Brick says more. Longer than a hold that asks for a count, which
 * Brick says by then. */
#define DARK_AFTER_KEY K_MSEC(1000)
/* How often the pad looks whether the code to pair is still wanted. */
#define CODE_CHECK K_MSEC(100)

#define SECOND_DIGIT_KEY 0x1F /* 2 */
#define LAST_DIGIT_KEY 0x27   /* 0 */
#define CAPTURE_KEY 0x28      /* Enter */
#define BACKSPACE_KEY 0x2A
#define MINUS_KEY 0x2D
#define NEXT_TAB_KEY 0x31     /* Backslash */
#define PREVIOUS_TAB_KEY 0x35 /* Grave */

/* The keymap's layers, as src/brick_pad.c has them. */
#define LAST_TAB_LAYER 5
#define NUMBERS 6
#define FN 7

/* The tabs whose keys capture, as Brick numbers them. */
#define CINEMATOGRAPHY_TAB 4
#define ANIMATION_TAB 6

/* The layer of each tab, from 1 for Direct. */
static const uint8_t tab_layers[] = {0, NUMBERS, 4, 2, 1, 3, 0, 5};

/* Where the bytes for the program are among the service's attributes. */
#define FROM_PAD_VALUE 4

#define SERVICE_UUID                                                                               \
    BT_UUID_DECLARE_128(BT_UUID_128_ENCODE(0x73445e20, 0xf475, 0x47b7, 0xa344, 0xf757c673e848))
#define TO_PAD_UUID                                                                                \
    BT_UUID_DECLARE_128(BT_UUID_128_ENCODE(0x73445e21, 0xf475, 0x47b7, 0xa344, 0xf757c673e848))
#define FROM_PAD_UUID                                                                              \
    BT_UUID_DECLARE_128(BT_UUID_128_ENCODE(0x73445e22, 0xf475, 0x47b7, 0xa344, 0xf757c673e848))

struct message {
    uint8_t len;
    uint8_t data[MESSAGE_SIZE];
};

struct reply {
    uint8_t len;
    uint8_t data[REPLY_SIZE];
};

K_MSGQ_DEFINE(brick_inbox, sizeof(struct message), 4, 4);
K_MSGQ_DEFINE(brick_outbox, sizeof(struct reply), 16, 4);

/* The keyboard's, in hog.c. */
extern struct k_work_q hog_work_q;
struct bt_conn *destination_connection(void);

/* In launcher.c and ppt_send.c. */
uint8_t launcher_get_path(void);
int zmk_usb_hid_launcher_send(const uint8_t *report, size_t len);
int zmk_24g_send_launcher_report(uint8_t *payload, uint8_t payload_len);

/* In rgb/rgb_matrix.c. */
uint8_t zmk_rgb_matrix_is_enabled(void);
uint8_t zmk_rgb_matrix_get_hue(void);
uint8_t zmk_rgb_matrix_get_sat(void);
uint8_t zmk_rgb_matrix_get_val(void);
void zmk_rgb_matrix_sethsv(uint16_t hue, uint8_t sat, uint8_t val);

/* In behaviors/behavior_keychron.c. */
uint8_t zmk_usb_power_on(void);

/* In ble.c. */
bool zmk_ble_wants_passkey(void);

static void take_messages(struct k_work *work);
static void send_replies(struct k_work *work);
static void unlink_work_cb(struct k_work *work);
static void follow_work_cb(struct k_work *work);
static void code_work_cb(struct k_work *work);
static void lit_work_cb(struct k_work *work);
static K_WORK_DEFINE(inbox_work, take_messages);
static K_WORK_DEFINE(outbox_work, send_replies);
static K_WORK_DELAYABLE_DEFINE(unlink_work, unlink_work_cb);
static K_WORK_DELAYABLE_DEFINE(follow_work, follow_work_cb);
static K_WORK_DELAYABLE_DEFINE(code_work, code_work_cb);
static K_WORK_DELAYABLE_DEFINE(lit_work, lit_work_cb);

/* Read by the lights too, in a thread of their own. */
static volatile bool linked;
static volatile uint8_t flags;
/* Whether a key that captures was just used, and Brick has yet to say so. */
static volatile bool capture_asked;
/* What Brick is linked, or last said hello, over. */
static enum zmk_transport via;

/* The tab Brick last said it is on, and whether the pad has yet to go to it. */
static uint8_t tab;
static bool tab_changed;
/* Whether the pad is a number pad only until the number in Brick is typed, and
 * the layer it was on before. */
static bool typing_number;
static uint8_t before_number;
/* The tab the pad is on, as far as it knows, from 1. It starts on Animation. */
static uint8_t pad_tab = 6;
/* When the knob last changed the tab. */
static int64_t tab_pressed;

/* One more than how bright the lights are in percent, as Brick last said or was
 * told, or 0 before that. */
static uint8_t brightness;

/* The keys that went to Brick as they were pressed, which must be let go the
 * same way. */
static uint32_t taken[8];

static ssize_t receive(struct bt_conn *conn, const struct bt_gatt_attr *attr, const void *buf,
                       uint16_t len, uint16_t offset, uint8_t write_flags) {
    if (offset != 0) {
        return BT_GATT_ERR(BT_ATT_ERR_INVALID_OFFSET);
    }
    if (len == 0 || len > MESSAGE_SIZE) {
        return BT_GATT_ERR(BT_ATT_ERR_INVALID_ATTRIBUTE_LEN);
    }
    /* Only the computer the keys go to. */
    struct bt_conn *keyboard = destination_connection();
    if (keyboard != NULL) {
        bt_conn_unref(keyboard);
    }
    if (keyboard != conn) {
        return BT_GATT_ERR(BT_ATT_ERR_WRITE_NOT_PERMITTED);
    }
    struct message message = {.len = len};
    memcpy(message.data, buf, len);
    if (k_msgq_put(&brick_inbox, &message, K_NO_WAIT)) {
        return BT_GATT_ERR(BT_ATT_ERR_INSUFFICIENT_RESOURCES);
    }
    k_work_submit(&inbox_work);
    return len;
}

/* Brick closed the link, or the computer did as Brick ended. */
static void subscription_changed(const struct bt_gatt_attr *attr, uint16_t value) {
    if (value == 0 && via == ZMK_TRANSPORT_BLE) {
        k_work_reschedule(&unlink_work, K_NO_WAIT);
    }
}

/*
 * Services are placed in the order of their names. This one is last, so the
 * keyboard's stay where a computer that is already paired knows them to be.
 * Only a paired computer can use it.
 */
BT_GATT_SERVICE_DEFINE(zz_brick_link_svc, BT_GATT_PRIMARY_SERVICE(SERVICE_UUID),
                       BT_GATT_CHARACTERISTIC(TO_PAD_UUID, BT_GATT_CHRC_WRITE,
                                              BT_GATT_PERM_WRITE_ENCRYPT, NULL, receive, NULL),
                       BT_GATT_CHARACTERISTIC(FROM_PAD_UUID, BT_GATT_CHRC_NOTIFY,
                                              BT_GATT_PERM_NONE, NULL, NULL, NULL),
                       BT_GATT_CCC(subscription_changed,
                                   BT_GATT_PERM_READ_ENCRYPT | BT_GATT_PERM_WRITE_ENCRYPT));

static void disconnected(struct bt_conn *conn, uint8_t reason) {
    if (via == ZMK_TRANSPORT_BLE) {
        k_work_reschedule(&unlink_work, K_NO_WAIT);
    }
}

BT_CONN_CB_DEFINE(brick_link_conn_callbacks) = {
    .disconnected = disconnected,
};

static void send_replies(struct k_work *work) {
    struct reply reply;
    while (k_msgq_get(&brick_outbox, &reply, K_NO_WAIT) == 0) {
        if (via != ZMK_TRANSPORT_BLE) {
            uint8_t report[RAW_HID_SIZE] = {RAW_HID_MARK};
            memcpy(report + 1, reply.data, reply.len);
            if (via == ZMK_TRANSPORT_USB) {
                zmk_usb_hid_launcher_send(report, sizeof(report));
            } else {
                zmk_24g_send_launcher_report(report, sizeof(report));
            }
            continue;
        }
        struct bt_conn *conn = destination_connection();
        if (conn != NULL) {
            bt_gatt_notify(conn, &zz_brick_link_svc.attrs[FROM_PAD_VALUE], reply.data, reply.len);
            bt_conn_unref(conn);
        }
    }
}

static bool send(const uint8_t *data, uint8_t len, k_timeout_t wait) {
    struct reply reply = {.len = len};
    memcpy(reply.data, data, len);
    if (k_msgq_put(&brick_outbox, &reply, wait)) {
        return false;
    }
    if (via == ZMK_TRANSPORT_BLE) {
        k_work_submit_to_queue(&hog_work_q, &outbox_work);
    } else {
        /* Where the Launcher's replies and the keys are sent from too. */
        k_work_submit(&outbox_work);
    }
    return true;
}

/* Goes to a layer, keeping Fn's while it is held. */
static void go_to_layer(uint8_t layer) {
    bool fn = zmk_keymap_layer_active(FN);
    zmk_keymap_layer_to(layer);
    if (fn) {
        zmk_keymap_layer_activate(FN);
    }
}

/* The layer the pad is on, or would be with Fn let go. */
static uint8_t layer_under_fn(void) {
    uint8_t layer = NUMBERS;
    while (layer > 0 && !zmk_keymap_layer_active(layer)) {
        layer--;
    }
    return layer;
}

/* Goes back from the number pad once the number is typed, unless the user
 * went elsewhere. */
static void end_number(void) {
    if (typing_number && layer_under_fn() == NUMBERS) {
        go_to_layer(before_number);
    }
    typing_number = false;
}

static void lit_work_cb(struct k_work *work) { capture_asked = false; }

/* Whether a key kept for Brick captures on the tab the pad is on. */
static bool captures(uint32_t key) {
    if (key == CAPTURE_KEY) {
        return pad_tab == ANIMATION_TAB || pad_tab == CINEMATOGRAPHY_TAB;
    }
    /* Digits capture that many frames. On Audio they mark mouths. */
    return pad_tab == ANIMATION_TAB && key >= SECOND_DIGIT_KEY && key <= LAST_DIGIT_KEY;
}

/*
 * Goes dark as a key that captures is pressed, as Brick only says so once the
 * picture may be under way. One is taken as the key is let go, so that keeps
 * it dark for longer, unless a count was asked for meanwhile.
 */
static void darken(uint32_t key, bool pressed) {
    if (!captures(key)) {
        return;
    }
    if (pressed) {
        capture_asked = true;
    }
    if (capture_asked) {
        k_work_reschedule(&lit_work, DARK_AFTER_KEY);
    }
}

static void unlink_work_cb(struct k_work *work) {
    linked = false;
    capture_asked = false;
    flags = 0;
    k_work_cancel_delayable(&follow_work);
    end_number();
}

/*
 * A computer that pairs shows a code to type on the pad, whose tabs have no
 * digits. So the pad is a number pad while the code is wanted, even if the
 * knob changes the tab, and then goes back to the layer it was on.
 */
static void code_work_cb(struct k_work *work) {
    static bool typing;
    static uint8_t before;
    if (zmk_ble_wants_passkey()) {
        if (!typing) {
            typing = true;
            before = layer_under_fn();
        }
        if (!zmk_keymap_layer_active(NUMBERS)) {
            go_to_layer(NUMBERS);
        }
        k_work_reschedule(&code_work, CODE_CHECK);
    } else if (typing) {
        typing = false;
        go_to_layer(before);
        if (linked) {
            k_work_reschedule(&follow_work, K_NO_WAIT);
        }
    }
}

/* Called in Bluetooth's thread as a computer asks for its code. */
void brick_link_type_code(void) { k_work_reschedule(&code_work, K_NO_WAIT); }

/*
 * Goes to the layer of Brick's tab once Brick changes it. After that, a layer
 * of another tab is one Brick refused to go to, as while a dialog was open. The
 * number pad is one the user picked, and is left alone. While a number is typed
 * in Brick, the pad is a number pad whatever the tab.
 */
static void follow_work_cb(struct k_work *work) {
    if (!linked) {
        return;
    }
    int64_t since = k_uptime_get() - tab_pressed;
    if (tab_pressed != 0 && since < SETTLE) {
        k_work_reschedule(&follow_work, K_MSEC(SETTLE - since));
        return;
    }
    bool known = tab != 0 && tab < ARRAY_SIZE(tab_layers);
    if (known) {
        pad_tab = tab;
    }
    if (flags & NUMBER) {
        uint8_t under = layer_under_fn();
        if (under != NUMBERS) {
            typing_number = true;
            before_number = under;
            go_to_layer(NUMBERS);
        }
        return;
    }
    end_number();
    if (!known) {
        return;
    }
    uint8_t layer = tab_layers[tab];
    uint8_t shown = zmk_keymap_highest_layer_active();
    if (tab_changed ? shown != layer : shown <= LAST_TAB_LAYER && shown != layer) {
        go_to_layer(layer);
    }
    tab_changed = false;
}

/*
 * Sets the lights as bright as Brick says once that changes, and otherwise
 * tells Brick when they were set on the pad, as with the knob. So the one
 * changed last is the one both keep. Brick says 0 until it knows. Lights that
 * are off cannot be set, and are as they come on again.
 */
static void take_brightness(uint8_t said) {
    if (!zmk_rgb_matrix_is_enabled()) {
        return;
    }
    if (said != 0 && said != brightness) {
        brightness = said;
        zmk_rgb_matrix_sethsv(zmk_rgb_matrix_get_hue(), zmk_rgb_matrix_get_sat(),
                              (MIN(said - 1, 100) * UINT8_MAX + 50) / 100);
        return;
    }
    uint8_t percent = (zmk_rgb_matrix_get_val() * 100 + UINT8_MAX / 2) / UINT8_MAX;
    if (said == 0 || percent + 1 != said) {
        const uint8_t set[] = {PAD_BRIGHTNESS, percent};
        if (send(set, sizeof(set), K_NO_WAIT)) {
            brightness = percent + 1;
        }
    }
}

static void take_state(const uint8_t *data) {
    if (!linked || data[1] != tab) {
        tab_changed = true;
    }
    tab = data[1];
    /* There already, as when the pad changed the tab itself. */
    if (tab < ARRAY_SIZE(tab_layers) && zmk_keymap_highest_layer_active() == tab_layers[tab]) {
        tab_changed = false;
    }
    /* The pictures are taken, or a count is typed first. */
    uint8_t began = data[2] & ~flags;
    uint8_t ended = flags & ~data[2];
    if ((ended & CAPTURING) || (began & NUMBER)) {
        capture_asked = false;
    }
    flags = data[2];
    linked = true;
    k_work_reschedule(&unlink_work, GONE_AFTER);
    k_work_reschedule(&follow_work, K_NO_WAIT);
}

static void take_message(const uint8_t *data, uint8_t len, enum zmk_transport from) {
    /* Only from where the keys go, so Brick looks for the pad there. */
    if (zmk_endpoints_selected().transport != from) {
        return;
    }
    via = from;
    if (data[0] == HELLO && len >= 2) {
        /* The battery is one more than its percentage, as Brick takes 0 for
         * firmware that does not say. Brick asks every 2 seconds. */
        const uint8_t hello[] = {PAD_HELLO, VERSION, MIN(zmk_battery_state_of_charge(), 100) + 1,
                                 zmk_usb_power_on() ? PLUGGED_IN : 0};
        send(hello, sizeof(hello), K_NO_WAIT);
    } else if (data[0] == STATE && len >= 3) {
        take_state(data);
        /* Not from a version that does not say, over Bluetooth. Over the
         * others the zeros after its message say nothing. */
        if (len >= 4) {
            take_brightness(data[3]);
        }
    } else if (data[0] == BYE) {
        k_work_reschedule(&unlink_work, K_NO_WAIT);
    }
    /* Any other is from a later version. */
}

static void take_messages(struct k_work *work) {
    struct message message;
    while (k_msgq_get(&brick_inbox, &message, K_NO_WAIT) == 0) {
        take_message(message.data, message.len, ZMK_TRANSPORT_BLE);
    }
}

/*
 * The Launcher's code asks this about every raw HID report first, over the
 * cable and 2.4 GHz alike. True is for one that was Brick's.
 */
bool launcher_command_kb(uint8_t *data, uint8_t length) {
    if (length < 2 || data[0] != RAW_HID_MARK) {
        return false;
    }
    take_message(data + 1, length - 1,
                 launcher_get_path() == LAUNCHER_PATH_PPT ? ZMK_TRANSPORT_PPT : ZMK_TRANSPORT_USB);
    return true;
}

/*
 * Whether a key goes to Brick rather than being typed: one held with Ctrl,
 * Alt, and Shift, which are the ones kept for it, while Brick is linked.
 */
bool brick_link_take(const struct zmk_keycode_state_changed *ev) {
    /* The count typed is given with Enter, and the pictures follow. */
    if (ev->usage_page == HID_USAGE_KEY && ev->keycode == CAPTURE_KEY && ev->state &&
        ev->implicit_modifiers == 0 && brick_link_number()) {
        darken(CAPTURE_KEY, true);
    }
    if (ev->usage_page != HID_USAGE_KEY || ev->keycode > 0xFF ||
        ev->implicit_modifiers != (MOD_LCTL | MOD_LALT | MOD_LSFT)) {
        return false;
    }
    uint32_t *word = &taken[ev->keycode / 32];
    uint32_t bit = BIT(ev->keycode % 32);
    const uint8_t action[] = {ACTION, ev->keycode, 0, ev->state};
    if (!ev->state) {
        if (!(*word & bit)) {
            return false;
        }
        *word &= ~bit;
        if (linked) {
            darken(ev->keycode, false);
            send(action, sizeof(action), K_MSEC(100));
        }
        return true;
    }
    if (!linked || zmk_endpoints_selected().transport != via ||
        !send(action, sizeof(action), K_NO_WAIT)) {
        return false;
    }
    *word |= bit;
    darken(ev->keycode, true);
    if (ev->keycode == NEXT_TAB_KEY || ev->keycode == PREVIOUS_TAB_KEY) {
        tab_pressed = k_uptime_get();
        k_work_reschedule(&follow_work, K_MSEC(SETTLE));
    }
    return true;
}

bool brick_link_number(void) {
    return linked && (flags & NUMBER) && layer_under_fn() == NUMBERS;
}

/*
 * While a number is typed in Brick, minus is Backspace, in easy reach, and
 * Backspace is minus. Each is let go as what it was pressed as.
 */
void brick_link_swap(struct zmk_keycode_state_changed *ev) {
    static bool swapped[2];
    bool minus = ev->keycode == MINUS_KEY;
    if (ev->usage_page != HID_USAGE_KEY || (!minus && ev->keycode != BACKSPACE_KEY)) {
        return;
    }
    if (ev->state) {
        swapped[minus] = ev->implicit_modifiers == 0 && brick_link_number();
    }
    if (swapped[minus]) {
        ev->keycode = minus ? BACKSPACE_KEY : MINUS_KEY;
    }
}

uint8_t brick_link_tab(void) { return pad_tab; }

void brick_link_set_tab(uint8_t to) { pad_tab = to; }

bool brick_link_dark(void) { return linked && (capture_asked || (flags & CAPTURING)); }

bool brick_link_emergency(void) { return linked && (flags & EMERGENCY); }
