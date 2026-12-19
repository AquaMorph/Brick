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

bool OutputPin::attach(uint8_t pin) {
  if (!outputPin(pin)) {
    return false;
  }
  detach();
  pinMode(pin, OUTPUT);
  digitalWriteFast(pin, LOW);
  InterruptLock lock;
  set_ = portSetRegister(pin);
  clear_ = portClearRegister(pin);
  mask_ = digitalPinToBitMask(pin);
  pin_ = pin;
  return true;
}

void OutputPin::detach() {
  if (!attached()) {
    return;
  }
  uint8_t pin = pin_;
  {
    InterruptLock lock;
    set_ = &sink_;
    clear_ = &sink_;
    mask_ = 0;
    pin_ = kNone;
  }
  pinMode(pin, INPUT);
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

int serialRead() { return Serial.read(); }

void serialWrite(const char* data, size_t length) {
  Serial.write(reinterpret_cast<const uint8_t*>(data), length);
}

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
