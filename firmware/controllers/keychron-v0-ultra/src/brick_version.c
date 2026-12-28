/*
 * What flash.py asks for to say which Brick the pad's firmware was built
 * from, as Keychron's version is the same in every build of its sources.
 *
 * SPDX-License-Identifier: MIT
 */

#include <zephyr/sys/util.h>

/* Written by build.sh. */
#include "brick_version.h"

/* The most that fits in a reply of one report. */
#define LONGEST 21
BUILD_ASSERT(sizeof(BRICK_VERSION) - 1 <= LONGEST, "BRICK_VERSION is too long for the reply");

#define MARK "Brick firmware "

/* flash.py finds it in an image by the mark. Volatile keeps it there whole. */
static const volatile char marked[] = MARK BRICK_VERSION;

/* Writes the version, without a 0 at its end, and returns its length. */
unsigned char brick_version_write(unsigned char *reply) {
    unsigned char length = sizeof(BRICK_VERSION) - 1;
    for (unsigned char i = 0; i < length; i++)
        reply[i] = marked[sizeof(MARK) - 1 + i];
    return length;
}
