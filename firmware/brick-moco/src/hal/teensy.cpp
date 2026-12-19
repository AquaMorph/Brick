// The hardware layer of the Teensy boards. The step generator runs from an
// IntervalTimer at a priority above USB's, so a busy host never delays a
// step.
#if defined(TEENSYDUINO) && !defined(BRICK_MOCO_NATIVE)

#include <Arduino.h>
#include <EEPROM.h>
#include <IntervalTimer.h>

#include "../stepper.h"
#include "hal.h"

namespace hal {

PinRegister OutputPin::sink_ = 0;

namespace {

// Pins detached but still driven, until releasePins().
uint8_t detached[(CORE_NUM_DIGITAL + 7) / 8];

void mark(uint8_t pin, bool on) {
  uint8_t bit = static_cast<uint8_t>(1u << (pin & 7));
  detached[pin >> 3] = on ? static_cast<uint8_t>(detached[pin >> 3] | bit)
                          : static_cast<uint8_t>(detached[pin >> 3] & ~bit);
}

}  // namespace

bool OutputPin::attach(uint8_t pin, bool level) {
  if (!outputPin(pin)) {
    return false;
  }
  detach();
  mark(pin, false);
  PinRegister* set = portSetRegister(pin);
  PinRegister* clear = portClearRegister(pin);
  PinMask mask = static_cast<PinMask>(digitalPinToBitMask(pin));
  // The GPIO keeps the level while the pin is still an input, so the pin
  // drives it from the start.
  *(level ? set : clear) = mask;
  pinMode(pin, OUTPUT);
  *(level ? set : clear) = mask;
  InterruptLock lock;
  set_ = set;
  clear_ = clear;
  mask_ = mask;
  pin_ = pin;
  return true;
}

void OutputPin::forget() {
  InterruptLock lock;
  set_ = &sink_;
  clear_ = &sink_;
  mask_ = 0;
  pin_ = kNone;
}

void OutputPin::detach() {
  if (!attached()) {
    return;
  }
  uint8_t pin = pin_;
  forget();
  mark(pin, true);
}

void releasePins() {
  for (uint8_t pin = 0; pin < CORE_NUM_DIGITAL; pin++) {
    if ((detached[pin >> 3] & (1u << (pin & 7))) != 0) {
      mark(pin, false);
      pinMode(pin, INPUT);
    }
  }
}

namespace {

IntervalTimer ticker;

void tick() { stepper::tick(); }

}  // namespace

void begin(uint32_t baud) { Serial.begin(baud); }

void startTicker(uint32_t hz) {
  // USB serial runs at 112; lower numbers come first.
  ticker.priority(48);
  ticker.begin(tick, 1000000.0f / static_cast<float>(hz));
}

uint32_t millis() { return ::millis(); }

namespace {

// What waits to go to the host. USB serial makes a write wait, for up to
// a tenth of a second, when the host is not reading, which would let the
// motion queue run dry, so lines wait here instead and go out as USB
// takes them. Should the host stop reading until this fills, whole lines
// are dropped, never part of one.
constexpr uint32_t kOutput = 1024;
char output[kOutput];
// Bytes ever queued and ever sent, so their difference is what waits, and
// where the line being queued started.
uint32_t queuedBytes = 0;
uint32_t sentBytes = 0;
uint32_t lineStart = 0;
bool dropping = false;

void pump() {
  while (sentBytes != queuedBytes) {
#if defined(KINETISK) || defined(KINETISL)
    // On a Teensy LC or 3.x, USB's interrupt can send the packet being
    // filled between asking how much fits and writing it, and the write
    // then waits for another, for up to 70 ms. Holding off that interrupt,
    // never the tick, for the few microseconds between keeps the promise.
    NVIC_DISABLE_IRQ(IRQ_USBOTG);
#endif
    int room = Serial.availableForWrite();
    if (room <= 0) {
#if defined(KINETISK) || defined(KINETISL)
      NVIC_ENABLE_IRQ(IRQ_USBOTG);
#endif
      return;
    }
    uint32_t at = sentBytes % kOutput;
    uint32_t run = queuedBytes - sentBytes;
    if (run > kOutput - at) {
      run = kOutput - at;
    }
    if (run > static_cast<uint32_t>(room)) {
      run = static_cast<uint32_t>(room);
    }
    size_t wrote = Serial.write(reinterpret_cast<const uint8_t*>(output + at), run);
#if defined(KINETISK) || defined(KINETISL)
    NVIC_ENABLE_IRQ(IRQ_USBOTG);
#endif
    // Nothing taken, or a failure some cores report as -1: try again later.
    if (wrote == 0 || wrote > run) {
      return;
    }
    sentBytes += static_cast<uint32_t>(wrote);
  }
}

}  // namespace

int serialRead() {
  pump();
  return Serial.read();
}

void serialWrite(const char* data, size_t length) {
  pump();
  for (size_t i = 0; i < length; i++) {
    char c = data[i];
    if (!dropping && queuedBytes - sentBytes == kOutput) {
      pump();
      if (queuedBytes - sentBytes == kOutput && lineStart - sentBytes <= kOutput) {
        // Full: take back the part of this line queued so far, none of it
        // sent, as a line is far shorter than the buffer.
        queuedBytes = lineStart;
        dropping = true;
      }
    }
    if (!dropping && queuedBytes - sentBytes < kOutput) {
      output[queuedBytes % kOutput] = c;
      queuedBytes++;
    }
    if (c == '\n') {
      lineStart = queuedBytes;
      dropping = false;
    }
  }
  pump();
}

// Writes here never wait, so the hook is never needed, and the serial
// port's buffer holds more than a request.
void onWait(void (*)()) {}

void keepInput() {}

bool outputPin(uint8_t pin) { return pin < CORE_NUM_DIGITAL; }

size_t storageSize() { return EEPROM.length(); }

void storageRead(size_t address, void* data, size_t length) {
  uint8_t* bytes = static_cast<uint8_t*>(data);
  for (size_t i = 0; i < length; i++) {
    bytes[i] = EEPROM.read(static_cast<int>(address + i));
  }
}

void storageWrite(size_t address, const void* data, size_t length) {
  const uint8_t* bytes = static_cast<const uint8_t*>(data);
  for (size_t i = 0; i < length; i++) {
    EEPROM.update(static_cast<int>(address + i), bytes[i]);
  }
}

InterruptLock::InterruptLock() {
  uint32_t primask;
  __asm__ volatile("mrs %0, primask" : "=r"(primask)::"memory");
  saved_ = primask;
  __disable_irq();
}

InterruptLock::~InterruptLock() {
  if ((saved_ & 1) == 0) {
    __enable_irq();
  }
}

}  // namespace hal

#endif
