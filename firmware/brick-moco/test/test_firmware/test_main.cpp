// The firmware's tests, on the simulated board (MF17): the protocol as a
// host sees it, and the pulses as a driver sees them.
#include <stdlib.h>
#include <string.h>
#include <unity.h>

#include <string>
#include <vector>

#include "../../src/hal/hal.h"
#include "harness.h"

using harness::boot;
using harness::field;
using harness::request;
using harness::run;
using harness::waitFor;

namespace {

// The default pins of the simulated board's first three axes.
constexpr uint8_t kStep1 = 2;
constexpr uint8_t kDir1 = 3;
constexpr uint8_t kStep2 = 4;
constexpr uint8_t kDir2 = 5;
constexpr uint8_t kStep3 = 6;
constexpr uint8_t kDir3 = 7;

void expectLine(const char* expected, const std::string& actual) {
  TEST_ASSERT_EQUAL_STRING(expected, actual.c_str());
}

void expectStarts(const char* prefix, const std::string& actual) {
  if (actual.compare(0, strlen(prefix), prefix) != 0) {
    std::string message = "expected \"" + std::string(prefix) + "...\", got \"" + actual + "\"";
    TEST_FAIL_MESSAGE(message.c_str());
  }
}

void expectNoTimingProblems() {
  const auto& problems = harness::timingProblems();
  if (!problems.empty()) {
    TEST_FAIL_MESSAGE(problems.front().c_str());
  }
}

long number(const std::string& text) { return strtol(text.c_str(), nullptr, 10); }

void watchFirstAxes() {
  harness::watchAxis(kStep1, kDir1);
  harness::watchAxis(kStep2, kDir2);
  harness::watchAxis(kStep3, kDir3);
}

}  // namespace

void setUp() {
  boot();
  watchFirstAxes();
}

void tearDown() {}

// MF4: the controller says who it is when it starts and when asked.
void test_it_says_who_it_is() {
  expectLine("! ready brick-moco proto=1 fw=1.0.0 board=native axes=8 config=defaults", boot());
  expectLine("ok brick-moco proto=1 fw=1.0.0 board=native axes=8 rate=9800 line=120 name=-",
             request("info"));
  expectLine("ok #42 brick-moco proto=1 fw=1.0.0 board=native axes=8 rate=9800 line=120 name=-",
             request("#42 info"));
}

// MF3: each request gets one reply, carrying its id; bad lines get errors.
void test_requests_are_answered_with_their_ids() {
  expectLine("ok #7 state=idle 1=0 2=0 3=0 4=0 5=0 6=0 7=0 8=0", request("#7 status"));
  expectLine("err syntax an id is # and a whole number", request("#x status"));
  expectLine("err syntax an id is # and a whole number", request("#-1 status"));
  expectLine("err #3 unknown no command fly", request("#3 fly"));
  expectLine("err #4 syntax no command", request("#4"));
  expectLine("ok info status pos move jog stop halt enable config save defaults help",
             request("help"));
  // Spaces and tabs between words, and a CR LF line end.
  expectLine("ok #8 state=idle 1=0 2=0 3=0 4=0 5=0 6=0 7=0 8=0", request("  #8 \t status \r"));
}

void test_a_long_line_is_refused_whole() {
  std::string longest = "status" + std::string(114, ' ');
  expectStarts("ok state=idle", request(longest));
  expectLine("err long a line is at most 120 characters", request(longest + " "));
  // The next line is read as its own.
  expectStarts("ok state=idle", request("status"));
}

// MF7: a move takes each axis exactly to its target, all arriving together,
// with pulses a driver can read.
void test_a_move_reaches_its_targets_together() {
  std::string reply = request("#5 move 1=1000 2=-500 3=7");
  expectLine("ok #5 ms=1000", reply);
  // Halfway through, each axis is halfway along.
  run(500);
  long one = static_cast<long>(harness::pin(kStep1).rises);
  long two = static_cast<long>(harness::pin(kStep2).rises);
  TEST_ASSERT_INT_WITHIN(60, 500, one);
  TEST_ASSERT_INT_WITHIN(2, one / 2, two);
  expectLine("! idle #5 why=done 1=1000 2=-500 3=7 4=0 5=0 6=0 7=0 8=0", waitFor("! idle"));
  TEST_ASSERT_EQUAL_UINT64(1000, harness::pin(kStep1).rises);
  TEST_ASSERT_EQUAL_UINT64(500, harness::pin(kStep2).rises);
  TEST_ASSERT_EQUAL_UINT64(7, harness::pin(kStep3).rises);
  // The last steps of the two long moves fall in the same segment or the
  // one before. Axis 3 takes its last step as it nears 7, about 190 ms
  // before the end, as its share of the curve puts it.
  uint64_t last1 = harness::pin(kStep1).lastRise;
  uint64_t last2 = harness::pin(kStep2).lastRise;
  TEST_ASSERT_UINT64_WITHIN(200, last1, last2);
  TEST_ASSERT_UINT64_WITHIN(400, last1 - 3800, harness::pin(kStep3).lastRise);
  // Axis 2 went down, axis 1 up.
  TEST_ASSERT_TRUE(hal::native::level(kDir2));
  TEST_ASSERT_FALSE(hal::native::level(kDir1));
  expectNoTimingProblems();
  expectLine("ok state=idle 1=1000 2=-500 3=7 4=0 5=0 6=0 7=0 8=0", request("status"));
}

// MF7, MF15: no axis goes faster than its speed or speeds up faster than
// its acceleration.
void test_a_move_keeps_to_speed_and_acceleration() {
  expectStarts("ok axis=1", request("config 1 speed=1000 accel=2000"));
  // 0.5 s to reach 1000 steps a second, 9.5 s at it, 0.5 s to stop.
  expectLine("ok ms=10500", request("move 1=10000"));
  expectStarts("! idle", waitFor("! idle"));
  const auto& rises = harness::pin(kStep1).riseTicks;
  TEST_ASSERT_EQUAL_UINT64(10000, rises.size());
  // Steps in each 50 ms: at most 50 at 1000 a second, and changing by at
  // most 5 from one to the next at 2000 a second squared.
  const uint64_t window = 1000;
  uint64_t start = rises.front();
  std::vector<int> counts;
  for (uint64_t tick : rises) {
    size_t index = static_cast<size_t>((tick - start) / window);
    if (counts.size() <= index) {
      counts.resize(index + 1, 0);
    }
    counts[index]++;
  }
  for (size_t i = 0; i < counts.size(); i++) {
    TEST_ASSERT_LESS_OR_EQUAL_INT(51, counts[i]);
    if (i > 0) {
      TEST_ASSERT_INT_WITHIN(7, counts[i - 1], counts[i]);
    }
  }
  // The move took the time it said.
  TEST_ASSERT_UINT64_WITHIN(1000, 210000, rises.back() - rises.front());
  expectNoTimingProblems();
}

// MF7: t= stretches a move to take at least that long.
void test_a_move_can_be_given_a_least_time() {
  expectLine("ok ms=3000", request("move t=3000 1=100"));
  run(2900);
  std::string status = request("status");
  expectStarts("ok state=moving left=", status);
  // The 40 ms queued ahead are counted as left too.
  TEST_ASSERT_INT_WITHIN(30, 110, number(field(status, "left")));
  TEST_ASSERT_INT_WITHIN(3, 97, number(field(status, "1")));
  expectLine("! idle why=done 1=100 2=0 3=0 4=0 5=0 6=0 7=0 8=0", waitFor("! idle", 300));
  TEST_ASSERT_UINT64_WITHIN(1500, 60000, harness::pin(kStep1).lastRise);
}

void test_a_move_nowhere_is_done_at_once() {
  expectLine("ok #2 ms=0", request("#2 move 1=0 2=0"));
  expectLine("! idle #2 why=done 1=0 2=0 3=0 4=0 5=0 6=0 7=0 8=0", waitFor("! idle", 10));
}

// MF7, MF11: soft limits, axes without drivers, and bad words are refused.
void test_bad_moves_are_refused() {
  expectStarts("ok axis=1", request("config 1 min=-100 max=100"));
  expectLine("err range axis 1 target is past its min or max", request("move 1=101"));
  expectLine("err range axis 1 target is past its min or max", request("move 1=-101"));
  expectLine("err axis no axis 9", request("move 9=1"));
  expectLine("err syntax expected axis=value, got 1", request("move 1"));
  expectLine("err arg axis 1 needs a whole number", request("move 1=ten"));
  expectLine("err arg move needs axis=position", request("move"));
  expectLine("err arg t is milliseconds up to 3600000, got 3600001", request("move t=3600001 1=5"));
  expectStarts("ok axis=3 driver=none", request("config 3 driver=none"));
  expectLine("err axis axis 3 has no driver", request("move 3=10"));
  expectLine("ok state=idle 1=0 2=0 4=0 5=0 6=0 7=0 8=0", request("status"));
}

// MF5, MF7: while moving, only what is safe is taken.
void test_a_moving_rig_refuses_what_would_upset_it() {
  expectStarts("ok #1 ms=", request("#1 move 1=5000"));
  run(100);
  expectLine("err busy the rig is moving", request("move 1=0"));
  expectLine("err busy the rig is moving", request("jog 1=10"));
  expectLine("err busy the rig is moving", request("config 1 speed=10"));
  expectLine("err busy the rig is moving", request("save"));
  expectLine("err busy the rig is moving", request("pos 1=0"));
  expectLine("err busy the rig is moving", request("enable 1=1"));
  expectStarts("ok state=moving left=", request("status"));
  // Reading settings is fine.
  expectStarts("ok axis=1", request("config 1"));
}

// MF9: stop slows the move to a stop on its curve.
void test_stop_slows_a_move_to_rest() {
  expectStarts("ok #9 ms=", request("#9 move 1=100000"));
  run(1000);
  long before = static_cast<long>(harness::pin(kStep1).rises);
  expectLine("ok #10", request("#10 stop"));
  expectLine("ok state=stopping", request("status").substr(0, 17));
  std::string idle = waitFor("! idle", 2000);
  expectStarts("! idle #9 why=stop 1=", idle);
  long after = number(field(idle, "1"));
  TEST_ASSERT_EQUAL(after, static_cast<long>(harness::pin(kStep1).rises));
  // From 2000 steps a second at 4000 a second squared: 500 steps to stop,
  // and the 40 ms already queued, about 80 more.
  TEST_ASSERT_INT_WITHIN(60, 580, after - before);
  expectNoTimingProblems();
}

// MF9: halt stops at once, and the position still counts every pulse.
void test_halt_stops_at_once() {
  expectStarts("ok #3 ms=", request("#3 move 1=100000 2=-100000"));
  run(1000);
  expectLine("ok", request("halt"));
  std::string idle = waitFor("! idle", 5);
  expectStarts("! idle #3 why=halt 1=", idle);
  long one = number(field(idle, "1"));
  run(100);
  TEST_ASSERT_EQUAL(one, static_cast<long>(harness::pin(kStep1).rises));
  TEST_ASSERT_EQUAL(-one, number(field(idle, "2")));
  expectNoTimingProblems();
}

// MF5, MF15: a position counts every pulse sent, partway through a
// segment as well as between them.
void test_positions_count_the_pulses_sent() {
  expectStarts("ok ms=", request("move 1=3000 2=-1700"));
  for (int i = 0; i < 60; i++) {
    run(3);
    std::string pos = request("pos");
    TEST_ASSERT_EQUAL(static_cast<long>(harness::pin(kStep1).rises), number(field(pos, "1")));
    TEST_ASSERT_EQUAL(-static_cast<long>(harness::pin(kStep2).rises), number(field(pos, "2")));
  }
  expectStarts("! idle why=done 1=3000 2=-1700 ", waitFor("! idle", 10000));
  expectNoTimingProblems();
}

// MF8: a jog runs until given 0, and stops by itself when not renewed.
void test_a_jog_runs_while_renewed() {
  expectLine("ok #1", request("#1 jog 1=1000 2=-500"));
  for (int i = 0; i < 6; i++) {
    run(500);
    expectLine("ok", request("jog 1=1000"));
  }
  expectStarts("ok state=jogging 1=", request("status"));
  expectLine("ok", request("jog 1=0 2=0"));
  std::string idle = waitFor("! idle", 1000);
  expectStarts("! idle #1 why=stop 1=", idle);
  // About 3 s at 1000 a second, after half a second to reach it.
  TEST_ASSERT_INT_WITHIN(200, 3000, number(field(idle, "1")));
  TEST_ASSERT_LESS_THAN(0, number(field(idle, "2")));
  expectNoTimingProblems();
}

void test_a_jog_not_renewed_times_out() {
  expectLine("ok", request("jog 1=1000"));
  std::string idle = waitFor("! idle", 3000);
  expectStarts("! idle why=timeout 1=", idle);
  expectLine("ok #2 name=- jog=1000", request("#2 config"));
}

void test_a_jog_stops_at_a_soft_limit() {
  expectStarts("ok axis=1", request("config 1 max=700"));
  for (int i = 0; i < 8; i++) {
    expectLine("ok", request("jog 1=2000"));
    run(250);
  }
  expectLine("! limit 1=700", waitFor("! limit", 1));
  expectStarts("ok state=jogging 1=700 ", request("status"));
  TEST_ASSERT_EQUAL_UINT64(700, harness::pin(kStep1).rises);
  expectLine("ok", request("jog 1=-2000"));
  run(200);
  expectLine("ok", request("jog 1=0"));
  expectStarts("! idle why=stop", waitFor("! idle", 1000));
  TEST_ASSERT_LESS_THAN(700, number(field(request("status"), "1")));
  expectLine("err range axis 1 speed is over its top speed", request("jog 1=2001"));
  expectNoTimingProblems();
}

// MF5: pos says where axes are without moving them.
void test_pos_sets_positions() {
  expectLine("ok 1=0 2=0 3=0 4=0 5=0 6=0 7=0 8=0", request("pos"));
  expectLine("ok 1=1500 2=-3 3=0 4=0 5=0 6=0 7=0 8=0", request("pos 1=1500 2=-3"));
  expectLine("ok ms=", request("move 1=1500").substr(0, 6));
  expectLine("! idle why=done 1=1500 2=-3 3=0 4=0 5=0 6=0 7=0 8=0", waitFor("! idle", 10));
  TEST_ASSERT_EQUAL_UINT64(0, harness::pin(kStep1).rises);
  expectLine("err range axis 1 position is past 1000000000 either way",
             request("pos 1=1000000001"));
}

// MF10, MF13: enable pins, active low unless enhigh, shared ones together.
void test_enable_pins_power_axes() {
  expectStarts("ok axis=1 driver=stepdir ready=1 step=2 dir=3 en=40", request("config 1 en=40"));
  TEST_ASSERT_TRUE(hal::native::output(40));
  TEST_ASSERT_FALSE(hal::native::level(40));
  expectLine("ok 1=0 2=1 3=1 4=1 5=1 6=1 7=1 8=1", request("enable 1=0"));
  TEST_ASSERT_TRUE(hal::native::level(40));
  expectLine("err state axis 1 is disabled", request("move 1=10"));
  expectLine("err arg axis 2 has no enable pin", request("enable 2=0"));
  expectLine("err arg axis 1 is enabled with 1 or 0", request("enable 1=2"));
  // Axis 2 shares the pin, so the two are enabled together.
  expectStarts("ok axis=2", request("config 2 en=40"));
  expectLine("ok 1=1 2=1 3=1 4=1 5=1 6=1 7=1 8=1", request("enable 2=1"));
  TEST_ASSERT_FALSE(hal::native::level(40));
  expectLine("ok 1=0 2=0 3=1 4=1 5=1 6=1 7=1 8=1", request("enable 1=0"));
  // An enable pin that is high to enable.
  expectStarts("ok axis=3", request("config 3 en=41 enhigh=1"));
  TEST_ASSERT_TRUE(hal::native::level(41));
  expectLine("ok 1=0 2=0 3=0 4=1 5=1 6=1 7=1 8=1", request("enable 3=0"));
  TEST_ASSERT_FALSE(hal::native::level(41));
}

// MF11: no two axes take one pin, and the board keeps its own.
void test_pins_are_checked() {
  expectLine("err pin pin 2 is used by another axis", request("config 2 step=2"));
  expectLine("err pin pin 0 is kept by the board", request("config 1 step=0"));
  expectLine("err pin pin 4 is used by another axis", request("config 1 dir=4"));
  expectLine("err pin axis 1 driver cannot use those pins", request("config 1 step=200"));
  expectLine("err pin axis 1 driver cannot use those pins", request("config 1 step=-"));
  // Moving a pin to a free one works, and the old one is let go.
  expectStarts("ok axis=1 driver=stepdir ready=1 step=30 dir=3", request("config 1 step=30"));
  TEST_ASSERT_FALSE(hal::native::output(kStep1));
  TEST_ASSERT_TRUE(hal::native::output(30));
  expectStarts("ok axis=2 driver=stepdir ready=1 step=2", request("config 2 step=2"));
}

// MF11: every setting reads back as it was given.
void test_axis_settings_read_back() {
  expectLine(
      "ok axis=1 driver=stepdir ready=1 step=2 dir=3 en=- steplow=0 reverse=0 enhigh=0 "
      "speed=2000 accel=4000 min=-1000000000 max=1000000000 scale=1 unit=- name=-",
      request("config 1"));
  expectLine(
      "ok #6 axis=1 driver=stepdir ready=1 step=2 dir=3 en=- steplow=0 reverse=1 enhigh=0 "
      "speed=9800 accel=10000000 min=-500 max=500 scale=1777.7778 unit=deg name=pan",
      request("#6 config 1 reverse=1 speed=9800 accel=10000000 min=-500 max=500 "
              "scale=1777.7778 unit=deg name=pan"));
  expectStarts("ok axis=1", request("config 1 scale=0.5 name=- unit=mm"));
  expectLine("0.5", field(request("config 1"), "scale"));
  expectLine("-", field(request("config 1"), "name"));
  expectLine("err arg bad value for speed", request("config 1 speed=9801"));
  expectLine("err arg bad value for speed", request("config 1 speed=0"));
  expectLine("err arg bad value for scale", request("config 1 scale=0"));
  expectLine("err arg bad value for name", request("config 1 name=what?"));
  expectLine("err arg bad value for name", request("config 1 name=sixteen-letters!"));
  expectLine("err arg no setting", request("config 1 color=red").substr(0, 18));
  expectLine("err range axis 1 min must be below max", request("config 1 min=10 max=10"));
  expectLine("err arg no driver servo", request("config 1 driver=servo"));
  expectLine("err axis no axis 0", request("config 0"));
  expectLine("ok name=rig-1 jog=250", request("config name=rig-1 jog=250"));
  expectLine("err arg bad value for jog", request("config jog=99"));
}

// MF13: reverse swaps the DIR levels, and steplow makes pulses low.
void test_reverse_and_steplow_change_the_pins() {
  expectStarts("ok axis=1", request("config 1 reverse=1 steplow=1"));
  TEST_ASSERT_TRUE(hal::native::level(kStep1));
  uint64_t before = harness::pin(kStep1).rises;
  expectStarts("ok ms=", request("move 1=-10"));
  expectStarts("! idle", waitFor("! idle"));
  TEST_ASSERT_FALSE(hal::native::level(kDir1));
  TEST_ASSERT_TRUE(hal::native::level(kStep1));
  // Each pulse is low, ending with a rise.
  TEST_ASSERT_EQUAL_UINT64(before + 10, harness::pin(kStep1).rises);
  expectStarts("ok ms=", request("move 1=0"));
  expectStarts("! idle", waitFor("! idle"));
  TEST_ASSERT_TRUE(hal::native::level(kDir1));
}

// MF12: saved settings come back after a power cycle; damaged ones do not.
void test_settings_survive_a_power_cycle() {
  expectStarts("ok axis=1", request("config 1 speed=1234 scale=80 unit=mm name=pan"));
  expectStarts("ok name=dolly", request("config name=dolly"));
  expectLine("ok", request("save"));
  expectLine("! ready brick-moco proto=1 fw=1.0.0 board=native axes=8 config=saved", boot(true));
  expectStarts("ok axis=1 driver=stepdir ready=1 step=2 dir=3 en=- steplow=0 reverse=0 "
               "enhigh=0 speed=1234 accel=4000 min=-1000000000 max=1000000000 scale=80 unit=mm "
               "name=pan",
               request("config 1"));
  expectLine("dolly", field(request("info"), "name"));
  // Positions start at 0 after a power cycle, as the rig cannot know.
  expectStarts("ok 1=0 2=0", request("pos"));
  hal::native::storage()[20] ^= 0xFF;
  expectLine("! ready brick-moco proto=1 fw=1.0.0 board=native axes=8 config=defaults", boot(true));
  expectLine("2000", field(request("config 1"), "speed"));
}

void test_defaults_put_the_board_profile_back() {
  expectStarts("ok axis=2", request("config 2 step=30 dir=31 speed=10"));
  expectLine("ok", request("defaults"));
  expectStarts("ok axis=2 driver=stepdir ready=1 step=4 dir=5 en=- steplow=0 reverse=0 enhigh=0 "
               "speed=2000",
               request("config 2"));
  TEST_ASSERT_FALSE(hal::native::output(30));
  TEST_ASSERT_TRUE(hal::native::output(kStep2));
}

// MF15: direction changes between moves wait for the pulses.
void test_back_and_forth_keeps_pulses_clean() {
  for (int i = 0; i < 5; i++) {
    expectStarts("ok ms=", request("move 1=" + std::to_string(i % 2 == 0 ? 300 : -300) +
                                   " 2=" + std::to_string(i % 2 == 0 ? -7 : 7)));
    expectStarts("! idle", waitFor("! idle"));
  }
  TEST_ASSERT_EQUAL_UINT64(300 + 4 * 600, harness::pin(kStep1).rises);
  expectNoTimingProblems();
}

// MF15: an axis keeps up at its top speed with every axis moving.
void test_every_axis_at_top_speed() {
  for (int axis = 1; axis <= 8; axis++) {
    expectStarts("ok axis=",
                 request("config " + std::to_string(axis) + " speed=9800 accel=100000"));
  }
  harness::watchAxis(8, 9);
  harness::watchAxis(14, 15);
  harness::watchAxis(20, 21);
  // 0.098 s to reach 9800 a second, then a second at it.
  std::string reply =
      request("move 1=9800 2=-9800 3=9800 4=-9800 5=9800 6=-9800 7=9800 8=-9800");
  TEST_ASSERT_INT_WITHIN(1, 1098, number(field(reply, "ms")));
  expectLine("! idle why=done 1=9800 2=-9800 3=9800 4=-9800 5=9800 6=-9800 7=9800 8=-9800",
             waitFor("! idle", 3000));
  TEST_ASSERT_EQUAL_UINT64(9800, harness::pin(20).rises);
  // Two ticks a step at the top speed, which takes nearly all of them.
  const auto& rises = harness::pin(20).riseTicks;
  uint64_t fastest = UINT64_MAX;
  for (size_t i = 1; i < rises.size(); i++) {
    uint64_t gap = rises[i] - rises[i - 1];
    fastest = gap < fastest ? gap : fastest;
  }
  TEST_ASSERT_EQUAL_UINT64(2, fastest);
  expectNoTimingProblems();
}

int main() {
  UNITY_BEGIN();
  RUN_TEST(test_it_says_who_it_is);
  RUN_TEST(test_requests_are_answered_with_their_ids);
  RUN_TEST(test_a_long_line_is_refused_whole);
  RUN_TEST(test_a_move_reaches_its_targets_together);
  RUN_TEST(test_a_move_keeps_to_speed_and_acceleration);
  RUN_TEST(test_a_move_can_be_given_a_least_time);
  RUN_TEST(test_a_move_nowhere_is_done_at_once);
  RUN_TEST(test_bad_moves_are_refused);
  RUN_TEST(test_a_moving_rig_refuses_what_would_upset_it);
  RUN_TEST(test_stop_slows_a_move_to_rest);
  RUN_TEST(test_halt_stops_at_once);
  RUN_TEST(test_positions_count_the_pulses_sent);
  RUN_TEST(test_a_jog_runs_while_renewed);
  RUN_TEST(test_a_jog_not_renewed_times_out);
  RUN_TEST(test_a_jog_stops_at_a_soft_limit);
  RUN_TEST(test_pos_sets_positions);
  RUN_TEST(test_enable_pins_power_axes);
  RUN_TEST(test_pins_are_checked);
  RUN_TEST(test_axis_settings_read_back);
  RUN_TEST(test_reverse_and_steplow_change_the_pins);
  RUN_TEST(test_settings_survive_a_power_cycle);
  RUN_TEST(test_defaults_put_the_board_profile_back);
  RUN_TEST(test_back_and_forth_keeps_pulses_clean);
  RUN_TEST(test_every_axis_at_top_speed);
  return UNITY_END();
}
