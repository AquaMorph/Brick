#include "protocol.h"

#include <string.h>

#include "axes.h"
#include "drivers/driver.h"
#include "hal/hal.h"
#include "motion.h"
#include "settings.h"
#include "stepper.h"
#include "text.h"
#include "version.h"

namespace protocol {

namespace {

using stepper::Mask;
using text::out;
using text::same;
using text::Text;

constexpr uint8_t kMaxWords = 16;
// Moves and the time given them are kept to an hour.
constexpr uint32_t kLongestMove = 3600000;
constexpr float kLargestScale = 1000000.0f;

struct Request {
  // The id the host gave it, or -1.
  int32_t id;
  const char* verb;
  // The words after the verb.
  uint8_t count;
  char* words[kMaxWords];
};

char line[kLineLength + 1];
uint8_t length = 0;
bool overflowed = false;
// The id of the request that started the motion running.
int32_t motionId = -1;

Mask bit(uint8_t axis) { return static_cast<Mask>(1u << axis); }

void reply(const Request& request) {
  out.start(TEXT("ok"));
  out.id(request.id);
}

// Starts an error's line; the caller adds its words and finishes it.
void fail(int32_t id, Text code) {
  out.start(TEXT("err"));
  out.id(id);
  out.word(code);
}

void failWith(const Request& request, Text code, Text message) {
  fail(request.id, code);
  out.word(message);
  out.finish();
}

void failAxis(const Request& request, Text code, uint8_t axis, Text message) {
  fail(request.id, code);
  out.word(TEXT("axis"));
  out.number(axis + 1);
  out.word(message);
  out.finish();
}

void failWord(const Request& request, Text code, Text message, const char* word) {
  fail(request.id, code);
  out.word(message);
  out.word(word);
  out.finish();
}

// Splits `word` at its '=' into a key and a value. False without one.
bool split(char* word, const char*& key, const char*& value) {
  char* equals = strchr(word, '=');
  if (equals == nullptr || equals == word) {
    return false;
  }
  *equals = '\0';
  key = word;
  value = equals + 1;
  return true;
}

// An axis by its number in the protocol, from 1.
bool axisNumber(const char* text, uint8_t& axis) {
  uint32_t number;
  if (!text::parseUnsigned(text, number) || number < 1 || number > board::kAxes) {
    return false;
  }
  axis = static_cast<uint8_t>(number - 1);
  return true;
}

// Reads `axis=value` words into `values`, indexed by axis, and `mask`. A
// word whose key is `skip` is left whole for the caller. Replies with the
// error and returns false on a word it cannot read.
bool axisValues(const Request& request, Mask& mask, int32_t* values, Text skip) {
  mask = 0;
  for (uint8_t i = 0; i < request.count; i++) {
    char* word = request.words[i];
    const char* key;
    const char* value;
    if (!split(word, key, value)) {
      failWord(request, TEXT("syntax"), TEXT("expected axis=value, got"), word);
      return false;
    }
    if (skip != nullptr && same(key, skip)) {
      // Put the '=' back for the caller.
      word[strlen(key)] = '=';
      continue;
    }
    uint8_t axis;
    if (!axisNumber(key, axis)) {
      failWord(request, TEXT("axis"), TEXT("no axis"), key);
      return false;
    }
    if (!text::parseInt(value, values[axis])) {
      failAxis(request, TEXT("arg"), axis, TEXT("needs a whole number"));
      return false;
    }
    mask |= bit(axis);
  }
  return true;
}

// Replies with an error for any axis in `mask` that cannot run.
bool axesRun(const Request& request, Mask mask) {
  for (uint8_t axis = 0; axis < board::kAxes; axis++) {
    if ((mask & bit(axis)) == 0) {
      continue;
    }
    if (!axes::configured(axis)) {
      failAxis(request, TEXT("axis"), axis, TEXT("has no driver"));
      return false;
    }
    if (!axes::ready(axis)) {
      failAxis(request, TEXT("axis"), axis, TEXT("did not start; check its config"));
      return false;
    }
  }
  return true;
}

bool idle(const Request& request) {
  if (motion::state() == motion::State::kIdle) {
    return true;
  }
  failWith(request, TEXT("busy"), TEXT("the rig is moving"));
  return false;
}

void positions() {
  for (uint8_t axis = 0; axis < board::kAxes; axis++) {
    if (axes::ready(axis)) {
      out.axis(axis, stepper::position(axis));
    }
  }
}

Text stateName(motion::State state) {
  switch (state) {
    case motion::State::kMoving:
      return TEXT("moving");
    case motion::State::kJogging:
      return TEXT("jogging");
    case motion::State::kStopping:
      return TEXT("stopping");
    case motion::State::kIdle:
      break;
  }
  return TEXT("idle");
}

Text endName(motion::End end) {
  switch (end) {
    case motion::End::kStop:
      return TEXT("stop");
    case motion::End::kHalt:
      return TEXT("halt");
    case motion::End::kTimeout:
      return TEXT("timeout");
    case motion::End::kDone:
      break;
  }
  return TEXT("done");
}

uint32_t topSpeed(uint8_t axis) {
  uint32_t speed = settings::current.axes[axis].speed;
  return speed > stepper::kMaxRate ? stepper::kMaxRate : speed;
}

// Who the controller is: the protocol's name and version, the firmware's,
// and the board's (MF4).
void identify() {
  out.word(TEXT("brick-moco"));
  out.fieldUnsigned(TEXT("proto"), kVersion);
  out.field(TEXT("fw"), TEXT(BRICK_MOCO_FIRMWARE));
  out.field(TEXT("board"), board::kName);
  out.fieldUnsigned(TEXT("axes"), board::kAxes);
}

// info: who the controller is (MF4).
void info(const Request& request) {
  reply(request);
  identify();
  out.fieldUnsigned(TEXT("rate"), stepper::kMaxRate);
  out.fieldUnsigned(TEXT("line"), kLineLength);
  out.field(TEXT("name"), settings::current.controller.name);
  out.finish();
}

// status: what the rig is doing, and where each axis is (MF5).
void status(const Request& request) {
  reply(request);
  motion::State state = motion::state();
  out.field(TEXT("state"), stateName(state));
  if (state != motion::State::kIdle && !motion::jogging()) {
    out.fieldUnsigned(TEXT("left"), motion::remaining());
  }
  positions();
  out.finish();
}

// pos: where each axis is, or says where axes are without moving them
// (MF5).
void pos(const Request& request) {
  if (request.count > 0) {
    Mask mask;
    int32_t values[board::kAxes];
    if (!axisValues(request, mask, values, nullptr) || !axesRun(request, mask) ||
        !idle(request)) {
      return;
    }
    for (uint8_t axis = 0; axis < board::kAxes; axis++) {
      if ((mask & bit(axis)) != 0 &&
          (values[axis] < -settings::kTravel || values[axis] > settings::kTravel)) {
        failAxis(request, TEXT("range"), axis, TEXT("position is past 1000000000 either way"));
        return;
      }
    }
    for (uint8_t axis = 0; axis < board::kAxes; axis++) {
      if ((mask & bit(axis)) != 0) {
        stepper::setPosition(axis, values[axis]);
      }
    }
    motion::resync();
  }
  reply(request);
  positions();
  out.finish();
}

// move: takes axes to positions, arriving together (MF7).
void move(const Request& request) {
  Mask mask;
  int32_t targets[board::kAxes];
  if (!axisValues(request, mask, targets, TEXT("t")) || !axesRun(request, mask)) {
    return;
  }
  uint32_t least = 0;
  for (uint8_t i = 0; i < request.count; i++) {
    const char* word = request.words[i];
    if (text::startsWith(word, TEXT("t=")) &&
        (!text::parseUnsigned(word + 2, least) || least > kLongestMove)) {
      failWord(request, TEXT("arg"), TEXT("t is milliseconds up to 3600000, got"), word + 2);
      return;
    }
  }
  if (mask == 0) {
    failWith(request, TEXT("arg"), TEXT("move needs axis=position"));
    return;
  }
  if (!idle(request)) {
    return;
  }
  for (uint8_t axis = 0; axis < board::kAxes; axis++) {
    if ((mask & bit(axis)) == 0) {
      continue;
    }
    if (!axes::enabled(axis)) {
      failAxis(request, TEXT("state"), axis, TEXT("is disabled"));
      return;
    }
    const settings::Axis& a = settings::current.axes[axis];
    if (targets[axis] < a.min || targets[axis] > a.max) {
      failAxis(request, TEXT("range"), axis, TEXT("target is past its min or max"));
      return;
    }
  }
  uint32_t ms = motion::move(mask, targets, least);
  motionId = request.id;
  reply(request);
  out.fieldUnsigned(TEXT("ms"), ms);
  out.finish();
}

// jog: runs axes at speeds until told otherwise or not renewed (MF8).
void jog(const Request& request) {
  Mask mask;
  int32_t speeds[board::kAxes];
  if (!axisValues(request, mask, speeds, nullptr) || !axesRun(request, mask)) {
    return;
  }
  if (mask == 0) {
    failWith(request, TEXT("arg"), TEXT("jog needs axis=speed"));
    return;
  }
  bool fresh = motion::state() == motion::State::kIdle;
  if (!fresh && !motion::jogging()) {
    failWith(request, TEXT("busy"), TEXT("the rig is moving"));
    return;
  }
  for (uint8_t axis = 0; axis < board::kAxes; axis++) {
    if ((mask & bit(axis)) == 0) {
      continue;
    }
    if (!axes::enabled(axis) && speeds[axis] != 0) {
      failAxis(request, TEXT("state"), axis, TEXT("is disabled"));
      return;
    }
    int32_t top = static_cast<int32_t>(topSpeed(axis));
    if (speeds[axis] > top || speeds[axis] < -top) {
      failAxis(request, TEXT("range"), axis, TEXT("speed is over its top speed"));
      return;
    }
  }
  motion::jog(mask, speeds);
  if (fresh) {
    motionId = request.id;
  }
  reply(request);
  out.finish();
}

// stop: slows everything to a stop (MF9).
void stop(const Request& request) {
  motion::stop();
  reply(request);
  out.finish();
}

// halt: stops everything at once (MF9).
void halt(const Request& request) {
  motion::halt();
  reply(request);
  out.finish();
}

// enable: powers motors, or lets them turn freely (MF10).
void enable(const Request& request) {
  if (request.count > 0) {
    Mask mask;
    int32_t values[board::kAxes];
    if (!axisValues(request, mask, values, nullptr) || !axesRun(request, mask) ||
        !idle(request)) {
      return;
    }
    for (uint8_t axis = 0; axis < board::kAxes; axis++) {
      if ((mask & bit(axis)) == 0) {
        continue;
      }
      if (values[axis] != 0 && values[axis] != 1) {
        failAxis(request, TEXT("arg"), axis, TEXT("is enabled with 1 or 0"));
        return;
      }
      if (values[axis] == 0 && !axes::canDisable(axis)) {
        failAxis(request, TEXT("arg"), axis, TEXT("has no enable pin"));
        return;
      }
    }
    for (uint8_t axis = 0; axis < board::kAxes; axis++) {
      if ((mask & bit(axis)) != 0) {
        axes::enable(axis, values[axis] == 1);
      }
    }
  }
  reply(request);
  for (uint8_t axis = 0; axis < board::kAxes; axis++) {
    if (axes::ready(axis)) {
      out.axis(axis, axes::enabled(axis) ? 1 : 0);
    }
  }
  out.finish();
}

void printController(const Request& request) {
  reply(request);
  out.field(TEXT("name"), settings::current.controller.name);
  out.fieldUnsigned(TEXT("jog"), settings::current.controller.jogTimeout);
  out.finish();
}

void printAxis(const Request& request, uint8_t axis) {
  const settings::Axis& a = settings::current.axes[axis];
  const drivers::Type& driver = drivers::type(a.driver);
  reply(request);
  out.fieldUnsigned(TEXT("axis"), static_cast<uint32_t>(axis) + 1);
  out.field(TEXT("driver"), driver.name);
  out.fieldFlag(TEXT("ready"), axes::ready(axis));
  driver.print(a.data);
  out.fieldUnsigned(TEXT("speed"), a.speed);
  out.fieldUnsigned(TEXT("accel"), a.accel);
  out.fieldInt(TEXT("min"), a.min);
  out.fieldInt(TEXT("max"), a.max);
  out.fieldDecimal(TEXT("scale"), a.scale);
  out.field(TEXT("unit"), a.unit);
  out.field(TEXT("name"), a.name);
  out.finish();
}

// Sets one of the controller's own settings.
bool setController(const Request& request, settings::Controller& c, const char* key,
                   const char* value) {
  uint32_t number;
  if (same(key, TEXT("name"))) {
    if (settings::copyName(c.name, value, settings::kNameLength)) {
      return true;
    }
  } else if (same(key, TEXT("jog"))) {
    if (text::parseUnsigned(value, number) && number >= settings::kJogTimeoutMin &&
        number <= settings::kJogTimeoutMax) {
      c.jogTimeout = static_cast<uint16_t>(number);
      return true;
    }
  } else {
    failWord(request, TEXT("arg"), TEXT("no setting"), key);
    return false;
  }
  failWord(request, TEXT("arg"), TEXT("bad value for"), key);
  return false;
}

// Sets one of an axis's settings that every driver has, or passes it to
// its driver.
bool setAxis(const Request& request, settings::Axis& a, const char* key, const char* value) {
  uint32_t number;
  int32_t signedNumber;
  float decimal;
  bool ok = false;
  if (same(key, TEXT("driver"))) {
    // Taken first, by the caller.
    return true;
  } else if (same(key, TEXT("speed"))) {
    ok = text::parseUnsigned(value, number) && number >= 1 && number <= stepper::kMaxRate;
    if (ok) {
      a.speed = number;
    }
  } else if (same(key, TEXT("accel"))) {
    ok = text::parseUnsigned(value, number) && number >= 1 && number <= settings::kAccelMax;
    if (ok) {
      a.accel = number;
    }
  } else if (same(key, TEXT("min")) || same(key, TEXT("max"))) {
    ok = text::parseInt(value, signedNumber) && signedNumber >= -settings::kTravel &&
         signedNumber <= settings::kTravel;
    if (ok) {
      (key[1] == 'i' ? a.min : a.max) = signedNumber;
    }
  } else if (same(key, TEXT("scale"))) {
    ok = text::parseDecimal(value, decimal) && decimal > 0 && decimal <= kLargestScale;
    if (ok) {
      a.scale = decimal;
    }
  } else if (same(key, TEXT("unit"))) {
    ok = settings::copyName(a.unit, value, settings::kUnitLength);
  } else if (same(key, TEXT("name"))) {
    ok = settings::copyName(a.name, value, settings::kNameLength);
  } else {
    switch (drivers::type(a.driver).set(a.data, key, value)) {
      case drivers::Setting::kSet:
        return true;
      case drivers::Setting::kInvalid:
        break;
      case drivers::Setting::kUnknown:
        failWord(request, TEXT("arg"), TEXT("no setting"), key);
        return false;
    }
  }
  if (!ok) {
    failWord(request, TEXT("arg"), TEXT("bad value for"), key);
  }
  return ok;
}

void failPin(const Request& request, uint8_t pin, Text message) {
  fail(request.id, TEXT("pin"));
  out.word(TEXT("pin"));
  out.number(pin);
  out.word(message);
  out.finish();
}

void configAxis(const Request& request, uint8_t axis) {
  if (request.count == 1) {
    printAxis(request, axis);
    return;
  }
  if (!idle(request)) {
    return;
  }
  settings::Axis next = settings::current.axes[axis];
  const char* keys[kMaxWords];
  const char* values[kMaxWords];
  uint8_t count = 0;
  for (uint8_t i = 1; i < request.count; i++) {
    if (!split(request.words[i], keys[count], values[count])) {
      failWord(request, TEXT("syntax"), TEXT("expected key=value, got"), request.words[i]);
      return;
    }
    count++;
  }
  // The driver first, since the settings after it may be its own.
  for (uint8_t i = 0; i < count; i++) {
    if (!same(keys[i], TEXT("driver"))) {
      continue;
    }
    int8_t driver = drivers::find(values[i]);
    if (driver < 0) {
      failWord(request, TEXT("arg"), TEXT("no driver"), values[i]);
      return;
    }
    if (static_cast<uint8_t>(driver) != next.driver) {
      next.driver = static_cast<uint8_t>(driver);
      memset(next.data, board::kNoPin, sizeof next.data);
      drivers::type(next.driver).defaults(axis, next.data);
    }
  }
  for (uint8_t i = 0; i < count; i++) {
    if (!setAxis(request, next, keys[i], values[i])) {
      return;
    }
  }
  if (next.min >= next.max) {
    failAxis(request, TEXT("range"), axis, TEXT("min must be below max"));
    return;
  }
  uint8_t pin;
  switch (axes::apply(axis, next, pin)) {
    case axes::Problem::kNone:
      break;
    case axes::Problem::kPinTaken:
      failPin(request, pin, TEXT("is used by another axis"));
      return;
    case axes::Problem::kPinReserved:
      failPin(request, pin, TEXT("is kept by the board"));
      return;
    case axes::Problem::kDriver:
      failAxis(request, TEXT("pin"), axis, TEXT("driver cannot use those pins"));
      return;
  }
  motion::resync();
  printAxis(request, axis);
}

// config: the controller's settings, or an axis's (MF11).
void config(const Request& request) {
  uint8_t axis;
  if (request.count > 0 && axisNumber(request.words[0], axis)) {
    configAxis(request, axis);
    return;
  }
  if (request.count > 0 && strchr(request.words[0], '=') == nullptr) {
    failWord(request, TEXT("axis"), TEXT("no axis"), request.words[0]);
    return;
  }
  if (request.count > 0) {
    settings::Controller next = settings::current.controller;
    for (uint8_t i = 0; i < request.count; i++) {
      const char* key;
      const char* value;
      if (!split(request.words[i], key, value)) {
        failWord(request, TEXT("syntax"), TEXT("expected key=value, got"), request.words[i]);
        return;
      }
      if (!setController(request, next, key, value)) {
        return;
      }
    }
    settings::current.controller = next;
  }
  printController(request);
}

// save: keeps the settings through a power cycle (MF12).
void save(const Request& request) {
  if (!idle(request)) {
    return;
  }
  if (!settings::save(settings::current)) {
    failWith(request, TEXT("storage"), TEXT("the board has too little EEPROM"));
    return;
  }
  reply(request);
  out.finish();
}

// defaults: puts the board profile's settings back (MF12).
void defaults(const Request& request) {
  if (!idle(request)) {
    return;
  }
  settings::defaults(settings::current);
  axes::restart();
  motion::resync();
  reply(request);
  out.finish();
}

// help: the commands, for someone typing at a serial monitor.
void help(const Request& request) {
  reply(request);
  out.word(TEXT("info status pos move jog stop halt enable config save defaults help"));
  out.finish();
}

void dispatch(const Request& request) {
  const char* verb = request.verb;
  if (same(verb, TEXT("info"))) {
    info(request);
  } else if (same(verb, TEXT("status"))) {
    status(request);
  } else if (same(verb, TEXT("pos"))) {
    pos(request);
  } else if (same(verb, TEXT("move"))) {
    move(request);
  } else if (same(verb, TEXT("jog"))) {
    jog(request);
  } else if (same(verb, TEXT("stop"))) {
    stop(request);
  } else if (same(verb, TEXT("halt"))) {
    halt(request);
  } else if (same(verb, TEXT("enable"))) {
    enable(request);
  } else if (same(verb, TEXT("config"))) {
    config(request);
  } else if (same(verb, TEXT("save"))) {
    save(request);
  } else if (same(verb, TEXT("defaults"))) {
    defaults(request);
  } else if (same(verb, TEXT("help"))) {
    help(request);
  } else {
    failWord(request, TEXT("unknown"), TEXT("no command"), verb);
  }
}

bool space(char c) { return c == ' ' || c == '\t'; }

// Splits a line into its id, verb, and words, in place, and answers it.
void handle(char* cursor) {
  Request request;
  request.id = -1;
  request.verb = nullptr;
  request.count = 0;
  for (;;) {
    while (space(*cursor)) {
      *cursor++ = '\0';
    }
    if (*cursor == '\0') {
      break;
    }
    char* word = cursor;
    while (*cursor != '\0' && !space(*cursor)) {
      cursor++;
    }
    if (*cursor != '\0') {
      *cursor++ = '\0';
    }
    if (request.verb == nullptr && request.id < 0 && word[0] == '#') {
      int32_t id;
      if (!text::parseInt(word + 1, id) || id < 0 || word[1] == '-' || word[1] == '+') {
        fail(-1, TEXT("syntax"));
        out.word(TEXT("an id is # and a whole number"));
        out.finish();
        return;
      }
      request.id = id;
    } else if (request.verb == nullptr) {
      request.verb = word;
    } else if (request.count < kMaxWords) {
      request.words[request.count++] = word;
    } else {
      failWith(request, TEXT("syntax"), TEXT("too many words"));
      return;
    }
  }
  if (request.verb == nullptr) {
    if (request.id >= 0) {
      failWith(request, TEXT("syntax"), TEXT("no command"));
    }
    return;
  }
  dispatch(request);
}

}  // namespace

void begin(bool loaded) {
  length = 0;
  overflowed = false;
  motionId = -1;
  out.start(TEXT("!"));
  out.word(TEXT("ready"));
  identify();
  out.field(TEXT("config"), loaded ? TEXT("saved") : TEXT("defaults"));
  out.finish();
}

void poll() {
  for (;;) {
    int c = hal::serialRead();
    if (c < 0) {
      return;
    }
    if (c == '\n' || c == '\r') {
      bool handled = false;
      if (overflowed) {
        fail(-1, TEXT("long"));
        out.word(TEXT("a line is at most 120 characters"));
        out.finish();
        handled = true;
      } else if (length > 0) {
        line[length] = '\0';
        handle(line);
        handled = true;
      }
      length = 0;
      overflowed = false;
      if (handled) {
        return;
      }
    } else if (c < ' ' && c != '\t') {
      // Other control characters, as a terminal may send, are dropped.
    } else if (length < kLineLength) {
      line[length++] = static_cast<char>(c);
    } else {
      overflowed = true;
    }
  }
}

void events() {
  Mask hits = motion::limited();
  for (uint8_t axis = 0; axis < board::kAxes; axis++) {
    if ((hits & bit(axis)) != 0) {
      out.start(TEXT("!"));
      out.word(TEXT("limit"));
      out.axis(axis, motion::planned(axis));
      out.finish();
    }
  }
  motion::End why;
  if (motion::ended(why)) {
    out.start(TEXT("!"));
    out.word(TEXT("idle"));
    out.id(motionId);
    out.field(TEXT("why"), endName(why));
    positions();
    out.finish();
    motionId = -1;
  }
}

}  // namespace protocol
