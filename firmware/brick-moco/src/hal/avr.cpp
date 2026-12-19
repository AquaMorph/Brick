// The hardware layer of the AVR boards. The step generator runs from
// Timer1 in CTC mode, so the Servo library, which also uses it, cannot be
// linked in.
#if defined(ARDUINO_ARCH_AVR) && !defined(BRICK_MOCO_NATIVE)

#include <Arduino.h>
#include <EEPROM.h>
#include <avr/interrupt.h>

#include "../stepper.h"
#include "hal.h"

namespace hal {

volatile uint8_t OutputPin::sink_ = 0;

bool OutputPin::attach(uint8_t pin) {
  if (!outputPin(pin)) {
    return false;
  }
  detach();
  pinMode(pin, OUTPUT);
  // Also stops any PWM on the pin's timer, which would drive it instead.
  digitalWrite(pin, LOW);
  InterruptLock lock;
  port_ = portOutputRegister(digitalPinToPort(pin));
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
    port_ = &sink_;
    mask_ = 0;
    pin_ = kNone;
  }
  pinMode(pin, INPUT);
}

void OutputPin::write(bool level) {
  InterruptLock lock;
  if (level) {
    high();
  } else {
    low();
  }
}

void begin(uint32_t baud) { Serial.begin(baud); }

void startTicker(uint32_t hz) {
  InterruptLock lock;
  TCCR1A = 0;
  TCCR1B = 0;
  TCNT1 = 0;
  OCR1A = static_cast<uint16_t>(F_CPU / hz - 1);
  // CTC on OCR1A without a prescaler.
  TCCR1B = _BV(WGM12) | _BV(CS10);
  TIMSK1 = _BV(OCIE1A);
}

uint32_t millis() { return ::millis(); }

namespace {

// Bytes the host sent while a long line was being written. The serial
// port's own buffer holds 64, which a host sending a request as an event
// goes out could fill, so they are kept here until read.
constexpr uint8_t kSpare = 96;
uint8_t spare[kSpare];
uint8_t spareStart = 0;
uint8_t spareCount = 0;

void keepWhatArrived() {
  while (spareCount < kSpare && Serial.available() > 0) {
    spare[(spareStart + spareCount) % kSpare] = static_cast<uint8_t>(Serial.read());
    spareCount++;
  }
}

}  // namespace

int serialRead() {
  if (spareCount > 0) {
    uint8_t byte = spare[spareStart];
    spareStart = static_cast<uint8_t>((spareStart + 1) % kSpare);
    spareCount--;
    return byte;
  }
  return Serial.read();
}

void serialWrite(const char* data, size_t length) {
  for (size_t i = 0; i < length; i++) {
    while (Serial.availableForWrite() == 0) {
      keepWhatArrived();
    }
    Serial.write(static_cast<uint8_t>(data[i]));
  }
}

bool outputPin(uint8_t pin) {
  return pin < NUM_DIGITAL_PINS && digitalPinToPort(pin) != NOT_A_PIN;
}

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

InterruptLock::InterruptLock() : saved_(SREG) { cli(); }

InterruptLock::~InterruptLock() { SREG = static_cast<uint8_t>(saved_); }

}  // namespace hal

ISR(TIMER1_COMPA_vect) { stepper::tick(); }

#endif
