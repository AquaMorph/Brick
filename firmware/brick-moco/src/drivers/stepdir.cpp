// A stepper driver taking a pulse on its STEP pin for each step and a level
// on its DIR pin for the direction, with an optional enable pin (MF13):
// the TMC2209 in its standalone mode, the TMC2208, A4988, DRV8825, TB6600,
// DM542, and most others.
#include <string.h>

#include "../boards/board.h"
#include "../hal/hal.h"
#include "../stepper.h"
#include "../text.h"
#include "driver.h"

namespace drivers {

namespace {

constexpr uint8_t kStepLow = 1 << 0;
constexpr uint8_t kReverse = 1 << 1;
constexpr uint8_t kEnableHigh = 1 << 2;

// How an axis's settings lay its eight bytes out.
struct Data {
  uint8_t step;
  uint8_t dir;
  uint8_t enable;
  uint8_t flags;
};

static_assert(sizeof(Data) <= 8, "a driver keeps at most 8 bytes an axis");

Data read(const uint8_t* bytes) {
  Data data;
  memcpy(&data, bytes, sizeof data);
  return data;
}

void write(uint8_t* bytes, const Data& data) { memcpy(bytes, &data, sizeof data); }

hal::OutputPin enablePins[board::kAxes];

void defaults(uint8_t axis, uint8_t* bytes) {
  Data data = {board::kNoPin, board::kNoPin, board::kNoPin, 0};
  if (axis < board::kAxes) {
    data.step = board::kPins[axis].step;
    data.dir = board::kPins[axis].dir;
    data.enable = board::kPins[axis].enable;
  }
  write(bytes, data);
}

uint8_t pins(const uint8_t* bytes, Pin* pins) {
  Data data = read(bytes);
  uint8_t count = 0;
  if (data.step != board::kNoPin) {
    pins[count++] = {data.step, false};
  }
  if (data.dir != board::kNoPin) {
    pins[count++] = {data.dir, false};
  }
  if (data.enable != board::kNoPin) {
    pins[count++] = {data.enable, true};
  }
  return count;
}

bool begin(uint8_t axis, const uint8_t* bytes) {
  Data data = read(bytes);
  if (axis >= board::kAxes || data.step == board::kNoPin || data.dir == board::kNoPin) {
    return false;
  }
  enablePins[axis].detach();
  if (data.enable != board::kNoPin && !enablePins[axis].attach(data.enable)) {
    return false;
  }
  if (!stepper::attach(axis, data.step, data.dir, (data.flags & kStepLow) != 0,
                       (data.flags & kReverse) != 0)) {
    enablePins[axis].detach();
    return false;
  }
  return true;
}

void end(uint8_t axis, const uint8_t*) {
  if (axis < board::kAxes) {
    stepper::detach(axis);
    enablePins[axis].detach();
  }
}

void enable(uint8_t axis, const uint8_t* bytes, bool on) {
  Data data = read(bytes);
  if (axis < board::kAxes && enablePins[axis].attached()) {
    // Most drivers, the TMC2209 among them, are enabled by a low level.
    bool high = (data.flags & kEnableHigh) != 0;
    enablePins[axis].write(on == high);
  }
}

bool canDisable(const uint8_t* bytes) { return read(bytes).enable != board::kNoPin; }

Setting setFlag(Data& data, uint8_t flag, const char* value) {
  bool on;
  if (!text::parseFlag(value, on)) {
    return Setting::kInvalid;
  }
  data.flags = on ? static_cast<uint8_t>(data.flags | flag)
                  : static_cast<uint8_t>(data.flags & ~flag);
  return Setting::kSet;
}

Setting setPin(uint8_t& pin, const char* value) {
  return text::parsePin(value, pin) ? Setting::kSet : Setting::kInvalid;
}

Setting set(uint8_t* bytes, const char* key, const char* value) {
  Data data = read(bytes);
  Setting result = Setting::kUnknown;
  if (text::same(key, TEXT("step"))) {
    result = setPin(data.step, value);
  } else if (text::same(key, TEXT("dir"))) {
    result = setPin(data.dir, value);
  } else if (text::same(key, TEXT("en"))) {
    result = setPin(data.enable, value);
  } else if (text::same(key, TEXT("steplow"))) {
    result = setFlag(data, kStepLow, value);
  } else if (text::same(key, TEXT("reverse"))) {
    result = setFlag(data, kReverse, value);
  } else if (text::same(key, TEXT("enhigh"))) {
    result = setFlag(data, kEnableHigh, value);
  }
  if (result == Setting::kSet) {
    write(bytes, data);
  }
  return result;
}

void print(const uint8_t* bytes) {
  Data data = read(bytes);
  text::out.fieldPin(TEXT("step"), data.step);
  text::out.fieldPin(TEXT("dir"), data.dir);
  text::out.fieldPin(TEXT("en"), data.enable);
  text::out.fieldFlag(TEXT("steplow"), (data.flags & kStepLow) != 0);
  text::out.fieldFlag(TEXT("reverse"), (data.flags & kReverse) != 0);
  text::out.fieldFlag(TEXT("enhigh"), (data.flags & kEnableHigh) != 0);
}

const char kName[] TEXT_STORED = "stepdir";

}  // namespace

extern const Type kStepDirType = {
    text::stored(kName), defaults, pins, begin, end, enable, canDisable, set, print,
};

}  // namespace drivers
