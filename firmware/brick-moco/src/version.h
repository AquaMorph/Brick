// The firmware's version, in `info` and the ready event (MF4). It is
// raised by hand with each change to the firmware: the last number for a
// fix, the middle one for something new, and the first for a change that
// breaks the protocol, together with protocol::kVersion (MF14).
#pragma once

#define BRICK_MOCO_FIRMWARE "1.0.0"
