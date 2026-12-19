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
  // STEP and DIR are listed even when missing, as board::kNoPin, which no
  // board has, so a change leaving one out is refused before the driver is
  // stopped (MF11).
  uint8_t count = 0;
  pins[count++] = {data.step, false, false};
  pins[count++] = {data.dir, false, false};
  if (data.enable != board::kNoPin) {
    pins[count++] = {data.enable, true, (data.flags & kEnableHigh) != 0};
  }
  return count;
}

// The enable pin's level: most drivers, the TMC2209 among them, are
// enabled by a low level.
bool enableLevel(const Data& data, bool on) { return on == ((data.flags & kEnableHigh) != 0); }

// Lets an axis's enable pin go, unless another axis shares it, which would
// lose it too.
void releaseEnable(uint8_t axis) {
  uint8_t pin = enablePins[axis].pin();
  for (uint8_t other = 0; other < board::kAxes; other++) {
    if (other != axis && enablePins[other].attached() && enablePins[other].pin() == pin) {
      enablePins[axis].forget();
      return;
    }
  }
  enablePins[axis].detach();
}

bool begin(uint8_t axis, const uint8_t* bytes, bool on) {
  Data data = read(bytes);
  if (axis >= board::kAxes || data.step == board::kNoPin || data.dir == board::kNoPin) {
    return false;
  }
  releaseEnable(axis);
  if (data.enable != board::kNoPin &&
      !enablePins[axis].attach(data.enable, enableLevel(data, on))) {
    return false;
  }
  if (!stepper::attach(axis, data.step, data.dir, (data.flags & kStepLow) != 0,
                       (data.flags & kReverse) != 0)) {
    releaseEnable(axis);
    return false;
  }
  return true;
}

void end(uint8_t axis, const uint8_t*) {
  if (axis < board::kAxes) {
    stepper::detach(axis);
    releaseEnable(axis);
  }
}

void enable(uint8_t axis, const uint8_t* bytes, bool on) {
  if (axis < board::kAxes && enablePins[axis].attached()) {
    enablePins[axis].write(enableLevel(read(bytes), on));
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
