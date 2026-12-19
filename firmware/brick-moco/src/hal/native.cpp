// The simulated board's hardware layer (MF17).
#if defined(BRICK_MOCO_NATIVE)

#include <string.h>

#include <string>

#include "../stepper.h"
#include "hal.h"

namespace hal {

namespace {

constexpr size_t kStorage = 4096;
constexpr uint32_t kIdleHz = 20000;

struct Board {
  bool levels[native::kPins];
  bool outputs[native::kPins];
  uint32_t releases[native::kPins];
  bool detached[native::kPins];
  std::string input;
  std::string output;
  uint64_t ticks;
  uint64_t micros;
  uint32_t tickHz;
  native::EdgeHook hook;
  uint8_t storage[kStorage];
};

Board board = {};
bool storageReady = false;

void prepareStorage() {
  if (!storageReady) {
    // An erased EEPROM reads as all ones.
    memset(board.storage, 0xFF, sizeof board.storage);
    storageReady = true;
  }
}

void setLevel(uint8_t pin, bool level) {
  if (board.levels[pin] == level) {
    return;
  }
  board.levels[pin] = level;
  if (board.hook != nullptr) {
    board.hook(pin, level, board.ticks);
  }
}

}  // namespace

bool OutputPin::attach(uint8_t pin, bool level) {
  if (!outputPin(pin)) {
    return false;
  }
  detach();
  board.detached[pin] = false;
  setLevel(pin, level);
  board.outputs[pin] = true;
  pin_ = pin;
  return true;
}

void OutputPin::forget() { pin_ = kNone; }

void OutputPin::detach() {
  if (!attached()) {
    return;
  }
  board.detached[pin_] = true;
  pin_ = kNone;
}

void releasePins() {
  for (uint8_t pin = 0; pin < native::kPins; pin++) {
    if (board.detached[pin]) {
      board.detached[pin] = false;
      board.outputs[pin] = false;
      board.releases[pin]++;
    }
  }
}

void OutputPin::high() {
  if (attached()) {
    setLevel(pin_, true);
  }
}

void OutputPin::low() {
  if (attached()) {
    setLevel(pin_, false);
  }
}

void begin(uint32_t) { prepareStorage(); }

void startTicker(uint32_t hz) { board.tickHz = hz; }

uint32_t millis() { return static_cast<uint32_t>(board.micros / 1000); }

int serialRead() {
  if (board.input.empty()) {
    return -1;
  }
  int byte = static_cast<unsigned char>(board.input[0]);
  board.input.erase(0, 1);
  return byte;
}

void serialWrite(const char* data, size_t length) {
  board.output.append(data, length);
}

// Writes here never wait, so the hook is never needed, and the serial
// port's buffer holds more than a request.
void onWait(void (*)()) {}

void keepInput() {}

bool outputPin(uint8_t pin) { return pin < native::kPins; }

size_t storageSize() { return kStorage; }

void storageRead(size_t address, void* data, size_t length) {
  prepareStorage();
  if (address + length <= kStorage) {
    memcpy(data, board.storage + address, length);
  }
}

void storageWrite(size_t address, const void* data, size_t length) {
  prepareStorage();
  if (address + length <= kStorage) {
    memcpy(board.storage + address, data, length);
  }
}

InterruptLock::InterruptLock() : saved_(0) {}

// Nothing interrupts the simulated board.
InterruptLock::~InterruptLock() { (void)saved_; }

namespace native {

void advanceTicks(uint32_t ticks) {
  uint32_t hz = board.tickHz != 0 ? board.tickHz : kIdleHz;
  for (uint32_t i = 0; i < ticks; i++) {
    board.ticks++;
    board.micros = board.ticks * 1000000 / hz;
    if (board.tickHz != 0) {
      stepper::tick();
    }
  }
}

uint64_t ticks() { return board.ticks; }

void feed(const std::string& text) { board.input += text; }

bool inputWaiting() { return !board.input.empty(); }

std::string takeOutput() {
  std::string output;
  output.swap(board.output);
  return output;
}

bool level(uint8_t pin) { return pin < kPins && board.levels[pin]; }

bool output(uint8_t pin) { return pin < kPins && board.outputs[pin]; }

uint32_t releases(uint8_t pin) { return pin < kPins ? board.releases[pin] : 0; }

void onEdge(EdgeHook hook) { board.hook = hook; }

void powerCycle(bool eraseStorage) {
  prepareStorage();
  for (uint8_t pin = 0; pin < kPins; pin++) {
    board.levels[pin] = false;
    board.outputs[pin] = false;
    board.releases[pin] = 0;
    board.detached[pin] = false;
  }
  board.input.clear();
  board.output.clear();
  board.ticks = 0;
  board.micros = 0;
  board.tickHz = 0;
  board.hook = nullptr;
  if (eraseStorage) {
    memset(board.storage, 0xFF, kStorage);
  }
}

uint8_t* storage() {
  prepareStorage();
  return board.storage;
}

}  // namespace native

}  // namespace hal

#endif
