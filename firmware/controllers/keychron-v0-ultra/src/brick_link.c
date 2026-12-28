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

/* Brick says what it shows every 2 seconds. After this long without, it is
 * gone, and the pad types again. */
#define GONE_AFTER K_MSEC(6000)
/* How long the pad's own change of tab is left to reach Brick, in ms. */
#define SETTLE 1000
/* How often the pad looks whether the code to pair is still wanted. */
#define CODE_CHECK K_MSEC(100)

#define BACKSPACE_KEY 0x2A
#define MINUS_KEY 0x2D
#define NEXT_TAB_KEY 0x31     /* Backslash */
#define PREVIOUS_TAB_KEY 0x35 /* Grave */

/* The keymap's layers, as src/brick_pad.c has them. */
#define LAST_TAB_LAYER 5
#define NUMBERS 6
#define FN 7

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

/* In ble.c. */
bool zmk_ble_wants_passkey(void);

static void take_messages(struct k_work *work);
static void send_replies(struct k_work *work);
static void unlink_work_cb(struct k_work *work);
static void follow_work_cb(struct k_work *work);
static void code_work_cb(struct k_work *work);
static K_WORK_DEFINE(inbox_work, take_messages);
static K_WORK_DEFINE(outbox_work, send_replies);
static K_WORK_DELAYABLE_DEFINE(unlink_work, unlink_work_cb);
static K_WORK_DELAYABLE_DEFINE(follow_work, follow_work_cb);
static K_WORK_DELAYABLE_DEFINE(code_work, code_work_cb);

/* Read by the lights too, in a thread of their own. */
static volatile bool linked;
static volatile uint8_t flags;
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

static void unlink_work_cb(struct k_work *work) {
    linked = false;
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

static void take_state(const uint8_t *data) {
    if (!linked || data[1] != tab) {
        tab_changed = true;
    }
    tab = data[1];
    /* There already, as when the pad changed the tab itself. */
    if (tab < ARRAY_SIZE(tab_layers) && zmk_keymap_highest_layer_active() == tab_layers[tab]) {
        tab_changed = false;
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
        const uint8_t hello[] = {PAD_HELLO, VERSION};
        send(hello, sizeof(hello), K_NO_WAIT);
    } else if (data[0] == STATE && len >= 3) {
        take_state(data);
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
            send(action, sizeof(action), K_MSEC(100));
        }
        return true;
    }
    if (!linked || zmk_endpoints_selected().transport != via ||
        !send(action, sizeof(action), K_NO_WAIT)) {
        return false;
    }
    *word |= bit;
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

bool brick_link_capturing(void) { return linked && (flags & CAPTURING); }

bool brick_link_emergency(void) { return linked && (flags & EMERGENCY); }
