// Reading and writing the protocol's text (MF3): numbers, pins, names, and
// the lines the controller sends.
#pragma once

#include <stddef.h>
#include <stdint.h>

#if defined(ARDUINO_ARCH_AVR) && !defined(BRICK_MOCO_NATIVE)
#include <avr/pgmspace.h>
#endif

namespace text {

// Text the firmware is built with: command names, keys, and messages. An
// AVR board copies text in RAM at startup, and an Uno has only 2 KB of it,
// so there such text is kept in flash and read a byte at a time. Text is
// its own type everywhere, so text in RAM is never passed for it.
class Flash;
using Text = const Flash*;

#if defined(ARDUINO_ARCH_AVR) && !defined(BRICK_MOCO_NATIVE)
#define TEXT(literal) (reinterpret_cast<::text::Text>(PSTR(literal)))
inline char at(Text text, size_t index) {
  return static_cast<char>(pgm_read_byte(reinterpret_cast<const char*>(text) + index));
}
#else
#define TEXT(literal) (reinterpret_cast<::text::Text>(literal))
inline char at(Text text, size_t index) { return reinterpret_cast<const char*>(text)[index]; }
#endif

// Text kept at namespace scope, as in a table: declared
// `const char name[] TEXT_STORED = "...";` and passed as stored(name).
#if defined(ARDUINO_ARCH_AVR) && !defined(BRICK_MOCO_NATIVE)
#define TEXT_STORED PROGMEM
#else
#define TEXT_STORED
#endif
inline Text stored(const char* text) { return reinterpret_cast<Text>(text); }

// Whether `ram` and `text` are the same.
bool same(const char* ram, Text text);
// Whether `ram` starts with `text`.
bool startsWith(const char* ram, Text text);

// Whole numbers in decimal with an optional sign, and nothing else.
bool parseInt(const char* text, int32_t& value);
bool parseUnsigned(const char* text, uint32_t& value);
// A pin number, or '-' for none.
bool parsePin(const char* text, uint8_t& pin);
// 0 or 1.
bool parseFlag(const char* text, bool& value);
// A decimal such as 80 or 1777.7778, with up to 6 places, as its whole
// part and its millionths, exactly as given.
bool parseDecimal(const char* text, uint32_t& whole, uint32_t& millionths);

// Builds a line to the host a piece at a time, sending it as it fills, so
// no line needs room for all of itself.
class Writer {
 public:
  // Starts a line with its first word: ok, err, or ! for an event.
  void start(Text kind);
  // The request's id, as #id, when it has one.
  void id(int32_t id);
  // A word of its own, from the firmware or from RAM, such as a word the
  // host sent.
  void word(Text word);
  void word(const char* word);
  // A number of its own.
  void number(int32_t value);
  // key=value, with '-' for an empty value.
  void field(Text key, Text value);
  void field(Text key, const char* value);
  void fieldInt(Text key, int32_t value);
  void fieldUnsigned(Text key, uint32_t value);
  void fieldPin(Text key, uint8_t pin);
  void fieldFlag(Text key, bool value);
  void fieldDecimal(Text key, float value);
  // axis=value, numbering axes from 1 as the protocol does.
  void axis(uint8_t axis, int32_t value);
  // Ends the line and sends what is left of it.
  void finish();

 private:
  void put(char c);
  void put(Text text);
  void put(const char* text);
  void putNumber(int32_t value);
  void putUnsigned(uint32_t value);
  void key(Text key);
  void flush();

  char buffer_[32];
  uint8_t used_ = 0;
};

extern Writer out;

}  // namespace text
