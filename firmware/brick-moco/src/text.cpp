#include "text.h"

#include "boards/board.h"
#include "hal/hal.h"

namespace text {

Writer out;

namespace {

bool digit(char c) { return c >= '0' && c <= '9'; }

}  // namespace

bool same(const char* ram, Text text) {
  size_t i = 0;
  for (; at(text, i) != '\0'; i++) {
    if (ram[i] != at(text, i)) {
      return false;
    }
  }
  return ram[i] == '\0';
}

bool startsWith(const char* ram, Text text) {
  for (size_t i = 0; at(text, i) != '\0'; i++) {
    if (ram[i] != at(text, i)) {
      return false;
    }
  }
  return true;
}

bool parseUnsigned(const char* text, uint32_t& value) {
  if (*text == '\0') {
    return false;
  }
  uint32_t result = 0;
  for (; *text != '\0'; text++) {
    if (!digit(*text)) {
      return false;
    }
    uint32_t d = static_cast<uint32_t>(*text - '0');
    // Against constants, as dividing would take an AVR board hundreds of
    // cycles a digit: 4294967295 is 429496729 tens and 5.
    if (result > UINT32_MAX / 10 || (result == UINT32_MAX / 10 && d > UINT32_MAX % 10)) {
      return false;
    }
    result = result * 10 + d;
  }
  value = result;
  return true;
}

bool parseInt(const char* text, int32_t& value) {
  bool negative = *text == '-';
  if (*text == '-' || *text == '+') {
    text++;
  }
  uint32_t magnitude;
  if (!parseUnsigned(text, magnitude)) {
    return false;
  }
  if (negative) {
    if (magnitude > 2147483648UL) {
      return false;
    }
    value = magnitude == 2147483648UL ? INT32_MIN : -static_cast<int32_t>(magnitude);
  } else {
    if (magnitude > 2147483647UL) {
      return false;
    }
    value = static_cast<int32_t>(magnitude);
  }
  return true;
}

bool parsePin(const char* text, uint8_t& pin) {
  if (text[0] == '-' && text[1] == '\0') {
    pin = board::kNoPin;
    return true;
  }
  uint32_t number;
  if (!parseUnsigned(text, number) || number >= board::kNoPin) {
    return false;
  }
  pin = static_cast<uint8_t>(number);
  return true;
}

bool parseFlag(const char* text, bool& value) {
  if ((text[0] != '0' && text[0] != '1') || text[1] != '\0') {
    return false;
  }
  value = text[0] == '1';
  return true;
}

bool parseDecimal(const char* text, uint32_t& whole, uint32_t& millionths) {
  whole = 0;
  uint32_t fraction = 0;
  uint32_t scale = 1;
  bool any = false;
  for (; digit(*text); text++) {
    if (whole > 100000000UL) {
      return false;
    }
    whole = whole * 10 + static_cast<uint32_t>(*text - '0');
    any = true;
  }
  if (*text == '.') {
    text++;
    for (uint8_t places = 0; digit(*text); text++, places++) {
      if (places == 6) {
        return false;
      }
      fraction = fraction * 10 + static_cast<uint32_t>(*text - '0');
      scale *= 10;
      any = true;
    }
  }
  if (!any || *text != '\0') {
    return false;
  }
  millionths = fraction * (1000000UL / scale);
  return true;
}

void Writer::start(Text kind) {
  used_ = 0;
  put(kind);
}

void Writer::id(int32_t id) {
  if (id < 0) {
    return;
  }
  put(' ');
  put('#');
  putNumber(id);
}

void Writer::word(Text word) {
  put(' ');
  put(word);
}

void Writer::word(const char* word) {
  put(' ');
  put(word);
}

void Writer::number(int32_t value) {
  put(' ');
  putNumber(value);
}

void Writer::field(Text key, Text value) {
  this->key(key);
  if (at(value, 0) == '\0') {
    put('-');
  } else {
    put(value);
  }
}

void Writer::field(Text key, const char* value) {
  this->key(key);
  if (*value == '\0') {
    put('-');
  } else {
    put(value);
  }
}

void Writer::fieldInt(Text key, int32_t value) {
  this->key(key);
  putNumber(value);
}

void Writer::fieldUnsigned(Text key, uint32_t value) {
  this->key(key);
  putUnsigned(value);
}

void Writer::fieldPin(Text key, uint8_t pin) {
  this->key(key);
  if (pin == board::kNoPin) {
    put('-');
  } else {
    putUnsigned(pin);
  }
}

void Writer::fieldFlag(Text key, bool value) {
  this->key(key);
  put(value ? '1' : '0');
}

void Writer::fieldDecimal(Text key, float value) {
  this->key(key);
  if (value < 0) {
    put('-');
    value = -value;
  }
  uint32_t whole = static_cast<uint32_t>(value);
  uint32_t fraction = static_cast<uint32_t>((value - static_cast<float>(whole)) * 10000.0f + 0.5f);
  if (fraction >= 10000) {
    whole++;
    fraction -= 10000;
  }
  putUnsigned(whole);
  if (fraction == 0) {
    return;
  }
  char places[5] = {'0', '0', '0', '0', '\0'};
  for (int8_t i = 3; i >= 0; i--) {
    places[i] = static_cast<char>('0' + fraction % 10);
    fraction /= 10;
  }
  for (int8_t i = 3; i > 0 && places[i] == '0'; i--) {
    places[i] = '\0';
  }
  put('.');
  put(static_cast<const char*>(places));
}

void Writer::axis(uint8_t axis, int32_t value) {
  put(' ');
  putUnsigned(static_cast<uint32_t>(axis) + 1);
  put('=');
  putNumber(value);
}

void Writer::finish() {
  put('\r');
  put('\n');
  flush();
}

void Writer::key(Text key) {
  put(' ');
  put(key);
  put('=');
}

void Writer::put(char c) {
  if (used_ == sizeof buffer_) {
    flush();
  }
  buffer_[used_++] = c;
}

void Writer::put(Text text) {
  for (size_t i = 0; at(text, i) != '\0'; i++) {
    put(at(text, i));
  }
}

void Writer::put(const char* text) {
  while (*text != '\0') {
    put(*text++);
  }
}

void Writer::putNumber(int32_t value) {
  if (value < 0) {
    put('-');
    // Through unsigned, so the lowest number has a magnitude too.
    putUnsigned(0u - static_cast<uint32_t>(value));
  } else {
    putUnsigned(static_cast<uint32_t>(value));
  }
}

void Writer::putUnsigned(uint32_t value) {
  // By subtracting powers of ten, as dividing a 32 bit number takes an AVR
  // board hundreds of cycles a digit, and a status reply has eight numbers.
  static const uint32_t kPowers[] = {1000000000UL, 100000000UL, 10000000UL, 1000000UL,
                                     100000UL,    10000UL,     1000UL,     100UL,
                                     10UL};
  bool started = false;
  for (uint32_t power : kPowers) {
    char digit = '0';
    while (value >= power) {
      value -= power;
      digit++;
    }
    if (started || digit != '0') {
      put(digit);
      started = true;
    }
  }
  put(static_cast<char>('0' + value));
}

void Writer::flush() {
  if (used_ > 0) {
    hal::serialWrite(buffer_, used_);
    used_ = 0;
  }
}

}  // namespace text
