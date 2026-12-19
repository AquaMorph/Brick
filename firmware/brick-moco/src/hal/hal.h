// The hardware layer: everything the firmware needs from a board, and
// nothing else. The rest of the firmware never includes Arduino.h or a
// vendor header, so a new family of boards needs only this layer and a
// board profile (MF16).
//
// Each family implements the functions below in a .cpp of its own and
// declares OutputPin, whose high() and low() must take a few cycles, since
// the step generator calls them from its interrupt.
#pragma once

#include <stddef.h>
#include <stdint.h>

#if defined(BRICK_MOCO_NATIVE)
#include "native.h"
#elif defined(ARDUINO_ARCH_AVR)
#include "avr.h"
#elif defined(TEENSYDUINO)
#include "teensy.h"
#else
#error "Brick MOCO has no hardware layer for this board. See Adding a Board in the README."
#endif

namespace hal {

// Opens the serial port and anything else the board needs first.
void begin(uint32_t baud);

// Starts calling stepper::tick() from a timer interrupt `hz` times a second.
void startTicker(uint32_t hz);

// Milliseconds since the board started, wrapping as an unsigned count.
uint32_t millis();

// The next byte the host sent, or -1 when none is waiting.
int serialRead();

// Sends `length` bytes to the host, waiting for room if it must.
void serialWrite(const char* data, size_t length);

// Keeps what the host has sent so far where the serial port's own buffer
// cannot overflow and drop it, as an Uno's or Mega's 63 bytes can while a
// request is answered and the motion planned. Called through long work;
// a board whose buffer is large enough does nothing.
void keepInput();

// Sets what serialWrite() calls while it waits for room, so the main loop's
// work that cannot wait, refilling the motion queue, goes on while a long
// reply goes out. A board whose writes never wait never calls it.
void onWait(void (*hook)());

// Whether `pin` can be an output on this board.
bool outputPin(uint8_t pin);

// Gives back as inputs the pins detached and not attached again since.
void releasePins();

// Bytes of settings storage that survive a power cycle.
size_t storageSize();
void storageRead(size_t address, void* data, size_t length);
// Writes only the bytes that changed, as EEPROM wears with each write.
void storageWrite(size_t address, const void* data, size_t length);

// Keeps the tick interrupt out while it is in scope, so the main loop can
// read or change what the interrupt uses.
class InterruptLock {
 public:
  InterruptLock();
  ~InterruptLock();
  InterruptLock(const InterruptLock&) = delete;
  InterruptLock& operator=(const InterruptLock&) = delete;

 private:
  uint32_t saved_;
};

}  // namespace hal
