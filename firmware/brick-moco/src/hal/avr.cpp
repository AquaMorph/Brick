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

namespace {

// Pins detached but still driven, until releasePins().
uint8_t detached[(NUM_DIGITAL_PINS + 7) / 8];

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
  // The level goes in the port first, so the pin drives it from the start.
  // digitalWrite also stops any PWM on the pin's timer, which would drive
  // it instead.
  digitalWrite(pin, level ? HIGH : LOW);
  pinMode(pin, OUTPUT);
  InterruptLock lock;
  port_ = portOutputRegister(digitalPinToPort(pin));
  mask_ = digitalPinToBitMask(pin);
  pin_ = pin;
  return true;
}

void OutputPin::forget() {
  InterruptLock lock;
  port_ = &sink_;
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
  for (uint8_t pin = 0; pin < NUM_DIGITAL_PINS; pin++) {
    if ((detached[pin >> 3] & (1u << (pin & 7))) != 0) {
      mark(pin, false);
      pinMode(pin, INPUT);
    }
  }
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

namespace {

// A tick rate that does not divide the clock, as 12 kHz on a 16 MHz Mega,
// 1333 and a third cycles, takes the cycles left over a tick at a time:
// the remainder adds up each tick, and a tick it reaches the rate on is a
// cycle longer, so the rate is exact on average and a segment lasts its
// 5 ms (MF15).
uint16_t tickCycles = 0;
uint16_t tickRemainder = 0;
uint16_t tickRate = 0;
uint16_t tickCarry = 0;

}  // namespace

void startTicker(uint32_t hz) {
  InterruptLock lock;
  tickCycles = static_cast<uint16_t>(F_CPU / hz);
  tickRemainder = static_cast<uint16_t>(F_CPU % hz);
  tickRate = static_cast<uint16_t>(hz);
  tickCarry = 0;
  TCCR1A = 0;
  TCCR1B = 0;
  TCNT1 = 0;
  OCR1A = static_cast<uint16_t>(tickCycles - 1);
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
void (*waitHook)() = nullptr;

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

void onWait(void (*hook)()) { waitHook = hook; }

void keepInput() { keepWhatArrived(); }

void serialWrite(const char* data, size_t length) {
  for (size_t i = 0; i < length; i++) {
    // What arrives is kept with every byte sent, not only while waiting
    // to send one, so a burst of events never leaves the serial port's
    // own buffer to fill and drop what the host sent meanwhile.
    keepWhatArrived();
    while (Serial.availableForWrite() == 0) {
      if (waitHook != nullptr) {
        waitHook();
      }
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

ISR(TIMER1_COMPA_vect) {
  if (hal::tickRemainder != 0) {
    // In CTC mode the compare value is read as the timer counts, so the
    // tick that has just begun takes it, the timer being far below it.
    hal::tickCarry += hal::tickRemainder;
    if (hal::tickCarry >= hal::tickRate) {
      hal::tickCarry -= hal::tickRate;
      OCR1A = hal::tickCycles;
    } else {
      OCR1A = static_cast<uint16_t>(hal::tickCycles - 1);
    }
  }
  stepper::tick();
}

#endif
