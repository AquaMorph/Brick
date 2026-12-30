// The firmware's tests, on the simulated board (MF17): the protocol as a
// host sees it, and the pulses as a driver sees them.
#include <stdlib.h>
#include <string.h>
#include <unity.h>

#include <string>
#include <vector>

#include "../../src/hal/hal.h"
#include "../../src/settings.h"
#include "../../src/version.h"
#include "harness.h"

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

// Starts the board as harness::boot does, which forgets the pins watched,
// and watches the first axes again.
std::string boot(bool keepStorage = false) {
  std::string ready = harness::boot(keepStorage);
  harness::watchAxis(kStep1, kDir1);
  harness::watchAxis(kStep2, kDir2);
  harness::watchAxis(kStep3, kDir3);
  return ready;
}

// Steps a pin rose from `from` on in each 50 ms, the shortest time the
// accelerations tested show in.
std::vector<int> risesPerWindow(uint8_t step, size_t from = 0) {
  const uint64_t window = 1000;
  const auto& rises = harness::pin(step).riseTicks;
  std::vector<int> counts;
  for (size_t i = from; i < rises.size(); i++) {
    size_t index = static_cast<size_t>((rises[i] - rises[from]) / window);
    if (counts.size() <= index) {
      counts.resize(index + 1, 0);
    }
    counts[index]++;
  }
  return counts;
}

// That no window has more steps than `most`, nor differs from the next by
// more than `change`.
void expectSmooth(const std::vector<int>& counts, int most, int change) {
  for (size_t i = 0; i < counts.size(); i++) {
    TEST_ASSERT_LESS_OR_EQUAL_INT(most, counts[i]);
    if (i > 0) {
      TEST_ASSERT_INT_WITHIN(change, counts[i - 1], counts[i]);
    }
  }
}

}  // namespace

void setUp() {
  boot();
}

void tearDown() {}

// MF4: the controller says who it is when it starts and when asked.
void test_it_says_who_it_is() {
  expectLine("! ready brick-moco proto=1 fw=" BRICK_MOCO_FIRMWARE " board=native axes=8 config=defaults", boot());
  expectLine("ok brick-moco proto=1 fw=" BRICK_MOCO_FIRMWARE " board=native axes=8 rate=9800 line=120 points=1 sethome=1 name=-",
             request("info"));
  expectLine("ok #42 brick-moco proto=1 fw=" BRICK_MOCO_FIRMWARE " board=native axes=8 rate=9800 line=120 points=1 sethome=1 name=-",
             request("#42 info"));
}

// MF3: each request gets one reply, carrying its id; bad lines get errors.
void test_requests_are_answered_with_their_ids() {
  expectLine("ok #7 state=idle 1=0 2=0 3=0 4=0 5=0 6=0 7=0 8=0", request("#7 status"));
  expectLine("err syntax an id is # and a whole number", request("#x status"));
  expectLine("err syntax an id is # and a whole number", request("#-1 status"));
  expectLine("err #3 unknown no command fly", request("#3 fly"));
  expectLine("err #4 syntax no command", request("#4"));
  expectLine("ok info status pos home sethome move jog stop halt enable config save defaults help",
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
  expectSmooth(risesPerWindow(kStep1), 51, 7);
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
  // A least time on a segment boundary is kept as given.
  expectLine("ok ms=100", request("move t=100 1=101"));
  expectStarts("! idle why=done 1=101 ", waitFor("! idle", 200));
  // A move whose own time is a whole number of segments takes just that:
  // 10 steps at 4000 a second squared take 100 ms, 40 take 200, 90 take
  // 300, and a least time equal to it changes nothing.
  expectLine("ok 1=0 2=0 3=0 4=0 5=0 6=0 7=0 8=0", request("pos 1=0"));
  expectLine("ok ms=100", request("move 1=10 t=100"));
  waitFor("! idle", 200);
  expectLine("ok ms=200", request("move 1=50"));
  waitFor("! idle", 300);
  expectLine("ok ms=300", request("move 1=140"));
  expectStarts("! idle why=done 1=140 ", waitFor("! idle", 400));
  // So do long ones, where a float has less to spare.
  expectLine("ok ms=64055", request("move 1=127250"));
  expectLine("ok", request("halt"));
  waitFor("! idle", 10);
  expectLine("ok 1=0 2=0 3=0 4=0 5=0 6=0 7=0 8=0", request("pos 1=0"));
  expectLine("ok ms=256005", request("move 1=10 t=256005"));
  expectLine("ok", request("halt"));
  waitFor("! idle", 10);
  // An hour exactly is taken.
  expectLine("ok 1=0 2=0 3=0 4=0 5=0 6=0 7=0 8=0", request("pos 1=0"));
  expectStarts("ok axis=1", request("config 1 speed=10 accel=4"));
  expectLine("ok ms=3600000", request("move 1=35975"));
  expectLine("ok", request("halt"));
}

void test_backlash_reversals() {
  expectStarts("ok", request("config 1 backlash=40"));
  expectStarts("err", request("config 1 backlash=32768"));
  expectLine("ok", request("save"));
  expectLine("saved", field(boot(true), "config"));
  expectLine("40", field(request("config 1"), "backlash"));
  expectStarts("ok", request("move 1=100"));
  waitFor("! idle");
  expectStarts("ok", request("move 1=110"));
  waitFor("! idle");
  TEST_ASSERT_EQUAL_UINT64(110, harness::pin(kStep1).rises);
  expectStarts("ok", request("move 1=10 2=100"));
  run(90);
  expectStarts("ok 1=110 2=0", request("pos"));
  TEST_ASSERT_GREATER_THAN(110, harness::pin(kStep1).rises);
  expectStarts("! idle why=done 1=10 2=100", waitFor("! idle"));
  TEST_ASSERT_EQUAL_UINT64(250, harness::pin(kStep1).rises);
  TEST_ASSERT_EQUAL_UINT64(100, harness::pin(kStep2).rises);
  expectNoTimingProblems();
}

void test_backlash_resets_on_rewire_and_release() {
  expectStarts("ok", request("config 1 en=40 backlash=20"));
  expectStarts("ok", request("config 2 en=40 backlash=20"));
  expectStarts("ok", request("move 1=10 2=10"));
  waitFor("! idle");
  expectStarts("ok", request("config 1 reverse=1"));
  expectStarts("ok", request("config 2 speed=1000"));
  expectStarts("ok", request("move 1=0 2=0"));
  waitFor("! idle");
  TEST_ASSERT_EQUAL_UINT64(20, harness::pin(kStep1).rises);
  TEST_ASSERT_EQUAL_UINT64(40, harness::pin(kStep2).rises);
  expectStarts("ok", request("enable 1=0"));
  expectStarts("ok", request("enable 1=1"));
  expectStarts("ok", request("move 1=10 2=10"));
  waitFor("! idle");
  TEST_ASSERT_EQUAL_UINT64(30, harness::pin(kStep1).rises);
  TEST_ASSERT_EQUAL_UINT64(50, harness::pin(kStep2).rises);
}

void test_backlash_interrupted() {
  expectStarts("ok", request("config 1 backlash=200 min=0 max=100"));
  expectStarts("ok", request("move 1=100"));
  waitFor("! idle");
  expectStarts("ok", request("move 1=0"));
  run(80);
  expectLine("ok", request("stop"));
  expectStarts("! idle why=stop 1=100", waitFor("! idle"));
  TEST_ASSERT_GREATER_THAN(100, harness::pin(kStep1).rises);
  expectStarts("ok", request("move 1=0"));
  run(80);
  expectLine("ok", request("halt"));
  expectStarts("! idle why=halt 1=100", waitFor("! idle"));
  expectStarts("ok", request("jog 1=-800"));
  expectStarts("! limit 1=0", waitFor("! limit"));
  TEST_ASSERT_EQUAL_UINT64(400, harness::pin(kStep1).rises);
  expectLine("ok", request("stop"));
  waitFor("! idle");
  expectStarts("ok", request("move 1=1"));
  expectStarts("! idle why=done 1=1 ", waitFor("! idle"));
  TEST_ASSERT_EQUAL_UINT64(601, harness::pin(kStep1).rises);
}

void test_settle_after_motion() {
  expectStarts("ok", request("config 1 settle=500"));
  expectStarts("ok", request("config 2 settle=900"));
  expectStarts("err", request("config 1 settle=30001"));
  expectLine("ok ms=600", request("move 1=10 2=0"));
  run(300);
  std::string status = request("status");
  expectLine("10", field(status, "1"));
  TEST_ASSERT_INT_WITHIN(20, 300, number(field(status, "left")));
  expectStarts("! idle why=done", waitFor("! idle", 350));
}

void test_stop_cancels_settle() {
  expectStarts("ok", request("config 1 settle=30000"));
  expectLine("ok ms=30100", request("move 1=10"));
  run(200);
  expectLine("ok", request("stop"));
  expectStarts("! idle why=stop 1=10 ", waitFor("! idle", 50));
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
  expectLine("err busy the rig is moving", request("config jog=200"));
  // Letting go of the pins, or saying where home is, in the middle of a move.
  expectLine("err busy the rig is moving", request("defaults"));
  expectLine("err busy the rig is moving", request("home 1=1"));
  expectLine("err busy the rig is moving", request("enable 1=0"));
  expectStarts("ok state=moving left=", request("status"));
  // Reading settings is fine.
  expectStarts("ok axis=1", request("config 1"));
  expectStarts("! idle #1 why=done 1=5000 ", waitFor("! idle"));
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
  // A slow move stopped early still comes to rest and goes idle.
  expectStarts("ok #11 ms=20000", request("#11 move t=20000 1=" + std::to_string(after + 100)));
  run(300);
  expectLine("ok", request("stop"));
  expectStarts("! idle #11 why=stop 1=", waitFor("! idle", 1000));
  expectStarts("ok state=idle", request("status"));
  // A slow move whose last step is sent is done, even stopped early: a
  // step over 2 s takes it halfway.
  long last = number(field(request("pos"), "1"));
  expectLine("ok #12 ms=2000", request("#12 move t=2000 1=" + std::to_string(last + 1)));
  run(1500);
  expectLine("ok", request("stop"));
  expectStarts("! idle #12 why=done 1=", waitFor("! idle", 1000));
  // A move asked for as one ends is refused or follows its event, which
  // keeps its own id.
  expectStarts("ok #13 ms=", request("#13 move 1=" + std::to_string(last + 11)));
  std::string reply;
  do {
    run(1);
    reply = request("#14 move 1=" + std::to_string(last + 21));
  } while (reply == "err #14 busy the rig is moving");
  expectStarts("ok #14 ms=", reply);
  expectLine(("! idle #13 why=done 1=" + std::to_string(last + 11) + " 2=0 3=0 4=0 5=0 6=0 7=0 8=0")
                 .c_str(),
             waitFor("! idle #13", 1));
  waitFor("! idle #14", 1000);
  // A jog at rest ends, however often it is told to stop.
  expectLine("ok #15", request("#15 jog 1=200"));
  run(200);
  bool ended = false;
  for (int i = 0; i < 500 && !ended; i++) {
    expectLine("ok", request("stop"));
    run(2);
    for (const std::string& event : harness::events()) {
      ended = ended || event.compare(0, 10, "! idle #15") == 0;
    }
  }
  TEST_ASSERT_TRUE(ended);
  expectNoTimingProblems();
}

// MF8, MF9: a halt as an axis reaches its limit still says it arrived.
void test_halt_keeps_a_limit_reached() {
  expectStarts("ok axis=1", request("config 1 max=1"));
  expectLine("ok", request("jog 1=2000"));
  run(33);
  expectLine("ok", request("halt"));
  expectLine("! idle why=halt 1=1 2=0 3=0 4=0 5=0 6=0 7=0 8=0", waitFor("! idle", 5));
  bool limit = false;
  for (const std::string& event : harness::events()) {
    limit = limit || event == "! limit 1=1";
  }
  TEST_ASSERT_TRUE(limit);
}

// MF3, MF9: a halt sent behind a request that waits for the motion queue
// is read behind it, padded and with control characters, which are
// dropped, and stops the rig.
void test_a_halt_behind_a_request_is_read() {
  std::string halt = std::string("\x01\x02") + std::string(116, ' ') + "halt";
  expectLine("ok #1", request("#1 jog 1=2000\n#2 status\n" + halt));
  expectStarts("! idle #1 why=halt ", waitFor("! idle", 20));
  // DEL too, read either way.
  expectLine("ok #3", request("#3 jog 1=2000\n#4 status\nha\x7flt"));
  expectStarts("! idle #3 why=halt ", waitFor("! idle", 20));
  expectLine("ok #5 state=idle", request("#5 sta\x7ftus").substr(0, 16));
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

// MF7: long moves and long times end exactly on their targets, spread
// over the move, and moves past an hour are refused.
void test_long_moves_end_on_their_targets() {
  expectStarts("ok axis=1", request("config 1 accel=10000000 max=100"));
  expectLine("ok ms=20000", request("move 1=100 t=20000"));
  expectLine("! idle why=done 1=100 2=0 3=0 4=0 5=0 6=0 7=0 8=0", waitFor("! idle", 21000));
  TEST_ASSERT_EQUAL_UINT64(100, harness::pin(kStep1).rises);
  // About 5 steps a second: the first comes early, not at the end.
  TEST_ASSERT_LESS_THAN_UINT64(20000ull * 1, harness::pin(kStep1).riseTicks.front());
  expectLine("ok ms=5", request("move 1=99"));
  waitFor("! idle", 100);
  expectStarts("ok axis=2", request("config 2 speed=9800 max=8388609"));
  uint64_t begun = hal::native::ticks();
  std::string reply = request("move 2=8388609");
  expectStarts("ok ms=", reply);
  expectStarts("! idle why=done 1=99 2=8388609 ", waitFor("! idle", 900000));
  TEST_ASSERT_EQUAL_UINT64(8388609, harness::pin(kStep2).rises);
  // It took no longer than it said, at 20 ticks a millisecond.
  TEST_ASSERT_LESS_OR_EQUAL_UINT64(number(field(reply, "ms")) * 20,
                                   harness::pin(kStep2).lastRise - begun);
  // Nor do long moves given a time, cruising near their top speed.
  expectLine("ok 1=0 2=0 3=0 4=0 5=0 6=0 7=0 8=0", request("pos 1=0 2=0"));
  expectStarts("ok axis=1", request("config 1 speed=9800 accel=10000000 max=1000000000"));
  uint64_t start = hal::native::ticks();
  expectLine("ok ms=3443785", request("move 1=33749082 t=3443785"));
  expectStarts("! idle why=done 1=33749082 ", waitFor("! idle", 3500000));
  TEST_ASSERT_LESS_OR_EQUAL_UINT64(3443785ull * 20, harness::pin(kStep1).lastRise - start);
  expectStarts("ok axis=3", request("config 3 speed=5800 accel=9502698"));
  start = hal::native::ticks();
  expectLine("ok ms=3600000", request("move 3=20879993 t=3600000"));
  expectStarts("! idle why=done 1=33749082 2=0 3=20879993 ", waitFor("! idle", 3700000));
  TEST_ASSERT_LESS_OR_EQUAL_UINT64(3600000ull * 20, harness::pin(kStep3).lastRise - start);
  // Nor can a move at top speed slip past the hour by what a float loses.
  expectStarts("ok axis=4", request("config 4 speed=9800 accel=10000000"));
  expectLine("err range the move would take over an hour", request("move 4=35280000"));
  expectStarts("ok axis=3", request("config 3 speed=1"));
  expectLine("err range the move would take over an hour", request("move 3=1000000000"));
  expectLine("ok state=idle 1=33749082 2=0 3=20879993 4=0 5=0 6=0 7=0 8=0", request("status"));
}

// MF8: a jog slows to its limit at its own acceleration, however long it
// has run, coming to rest gently.
void test_a_long_jog_slows_gently_to_its_limit() {
  expectStarts("ok axis=1", request("config 1 speed=9800 accel=101 max=1045980"));
  std::string limit;
  for (int i = 0; i < 1000 && limit.empty(); i++) {
    expectLine("ok", request("jog 1=9800"));
    limit = waitFor("! limit", 400);
  }
  expectLine("! limit 1=1045980", limit);
  // At 101 steps a second squared, the last 100 ms cover half a step, and
  // the last second about 50.
  const auto& rises = harness::pin(kStep1).riseTicks;
  TEST_ASSERT_EQUAL_UINT64(1045980, rises.size());
  uint64_t last = rises.back();
  size_t inLastSecond = 0;
  for (auto it = rises.rbegin(); it != rises.rend() && last - *it < 20000; ++it) {
    inLastSecond++;
  }
  TEST_ASSERT_INT_WITHIN(10, 51, static_cast<int>(inLastSecond));
  // The last step comes at a crawl: about 140 ms after the one before.
  TEST_ASSERT_UINT64_WITHIN(1000, 2800, rises[rises.size() - 1] - rises[rises.size() - 2]);
  expectLine("ok", request("jog 1=0"));
}

// MF8: a jog whose last step is less than a step's speeding up away still
// reaches its limit, either way.
void test_a_jog_never_stops_short_of_its_limit() {
  expectStarts("ok axis=1", request("config 1 accel=3000 max=100 min=-100"));
  expectLine("ok", request("jog 1=2000"));
  expectLine("! limit 1=100", waitFor("! limit", 900));
  expectLine("ok", request("jog 1=-2000"));
  expectLine("! limit 1=-100", waitFor("! limit", 900));
  expectLine("ok", request("jog 1=0"));
  expectStarts("! idle why=stop 1=-100 ", waitFor("! idle", 100));
  expectNoTimingProblems();
}

// MF8: a jog moves only the axes it runs, even with one past its limits.
void test_a_jog_moves_only_its_axes() {
  expectStarts("ok axis=1", request("config 1 min=100 max=200"));
  expectLine("ok", request("jog 2=50"));
  run(200);
  TEST_ASSERT_EQUAL_UINT64(0, harness::pin(kStep1).rises);
  // Axis 1 can still be jogged back toward its limits, not away.
  expectLine("ok", request("jog 1=-500"));
  run(200);
  TEST_ASSERT_EQUAL_UINT64(0, harness::pin(kStep1).rises);
  expectLine("ok", request("jog 1=500 2=0"));
  run(200);
  TEST_ASSERT_GREATER_THAN_UINT64(0, harness::pin(kStep1).rises);
  expectLine("ok", request("jog 1=0"));
  waitFor("! idle", 1000);
  expectNoTimingProblems();
}

// MF8: a jog given 0 is a stop, which no timeout overtakes, and the limit
// event comes once the axis is there.
void test_a_jog_stopped_ends_as_a_stop() {
  expectLine("ok name=- jog=100", request("config jog=100"));
  expectLine("ok", request("jog 1=2000"));
  run(80);
  expectLine("ok", request("jog 1=2000"));
  run(80);
  expectLine("ok", request("jog 1=0"));
  expectStarts("ok state=stopping 1=", request("status"));
  expectStarts("! idle why=stop 1=", waitFor("! idle", 2000));
  expectStarts("ok axis=1", request("config 1 max=300"));
  expectLine("ok name=- jog=1000", request("config jog=1000"));
  expectLine("ok", request("jog 1=2000"));
  std::string limit = waitFor("! limit", 1000);
  expectLine("! limit 1=300", limit);
  expectStarts("ok 1=300 ", request("pos"));
  expectLine("ok", request("jog 1=0"));
  waitFor("! idle", 1000);
  // Turned back without leaving the limit, the axis does not arrive again.
  expectStarts("ok axis=1", request("config 1 max=301"));
  expectLine("ok", request("jog 1=2000"));
  expectLine("! limit 1=301", waitFor("! limit", 1000));
  expectLine("ok", request("jog 1=-1"));
  run(40);
  expectLine("ok", request("jog 1=2000"));
  run(200);
  expectLine("ok", request("jog 1=0"));
  waitFor("! idle", 1000);
  size_t count = 0;
  for (const std::string& event : harness::events()) {
    if (event == "! limit 1=301") {
      count++;
    }
  }
  TEST_ASSERT_EQUAL(1, count);
  // A jog that times out as it reaches the limit still says it arrived.
  expectLine("ok name=- jog=100", request("config jog=100"));
  expectStarts("ok axis=1", request("config 1 max=315"));
  expectLine("ok", request("jog 1=2000"));
  expectLine("! limit 1=315", waitFor("! limit", 1000));
  expectStarts("! idle why=timeout 1=315 ", waitFor("! idle", 1000));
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
  // Sharing the pin would power axis 1 or unpower axis 2 unasked.
  expectLine("err pin pin 40 is shared with an axis enabled otherwise; match them first",
             request("config 2 en=40"));
  expectLine("ok 1=1 2=1 3=1 4=1 5=1 6=1 7=1 8=1", request("enable 1=1"));
  TEST_ASSERT_FALSE(hal::native::level(40));
  // Axis 2 shares the pin, so the two are enabled together.
  expectStarts("ok axis=2", request("config 2 en=40"));
  expectLine("ok 1=0 2=0 3=1 4=1 5=1 6=1 7=1 8=1", request("enable 1=0"));
  TEST_ASSERT_TRUE(hal::native::level(40));
  // Axes sharing the pin cannot be asked for different states at once.
  expectLine("err arg axis 2 shares its enable pin with one given otherwise",
             request("enable 1=1 2=0"));
  TEST_ASSERT_TRUE(hal::native::level(40));
  // A shared pin cannot be high to enable for one axis and low for another.
  expectLine("err pin pin 40 is shared by axes wanting other levels",
             request("config 3 en=40 enhigh=1"));
  // An enable pin that is high to enable.
  expectStarts("ok axis=3", request("config 3 en=41 enhigh=1"));
  TEST_ASSERT_TRUE(hal::native::level(41));
  expectLine("ok 1=0 2=0 3=0 4=1 5=1 6=1 7=1 8=1", request("enable 3=0"));
  TEST_ASSERT_FALSE(hal::native::level(41));
  // Axis 2 lets the pin go and is powered, as an axis without one always
  // is; axis 1 keeps the pin, still disabled.
  expectStarts("ok axis=2", request("config 2 en=-"));
  TEST_ASSERT_TRUE(hal::native::output(40));
  TEST_ASSERT_TRUE(hal::native::level(40));
  expectLine("ok 1=0 2=1 3=0 4=1 5=1 6=1 7=1 8=1", request("enable"));
}

// MF10, MF11: a driver restarted with the same pins keeps driving them,
// so a disabled motor's enable pin never floats.
void test_a_restart_keeps_its_pins_driven() {
  expectStarts("ok axis=1", request("config 1 en=40"));
  expectLine("ok 1=0 2=1 3=1 4=1 5=1 6=1 7=1 8=1", request("enable 1=0"));
  uint32_t enable = hal::native::releases(40);
  uint32_t step = hal::native::releases(kStep1);
  uint32_t dir = hal::native::releases(kDir1);
  expectStarts("ok axis=1", request("config 1 reverse=1"));
  TEST_ASSERT_EQUAL_UINT32(enable, hal::native::releases(40));
  TEST_ASSERT_EQUAL_UINT32(step, hal::native::releases(kStep1));
  TEST_ASSERT_EQUAL_UINT32(dir, hal::native::releases(kDir1));
  TEST_ASSERT_TRUE(hal::native::level(40));
  // A pin no longer used is still let go.
  expectStarts("ok axis=1", request("config 1 en=41"));
  TEST_ASSERT_FALSE(hal::native::output(40));
  TEST_ASSERT_TRUE(hal::native::output(41));
}

// MF11: settings other than pins leave the pins alone.
void test_settings_leave_the_pins_alone() {
  expectStarts("ok axis=1", request("config 1 steplow=1"));
  TEST_ASSERT_TRUE(hal::native::level(kStep1));
  uint64_t rises = harness::pin(kStep1).rises;
  uint64_t changed = harness::pin(kStep1).lastChange;
  expectStarts("ok axis=2", request("config 2 name=foo speed=3000"));
  expectStarts("ok axis=1", request("config 1 accel=5000"));
  TEST_ASSERT_EQUAL_UINT64(rises, harness::pin(kStep1).rises);
  TEST_ASSERT_EQUAL_UINT64(changed, harness::pin(kStep1).lastChange);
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
  // A change refused for a pin the board lacks sends nothing to the
  // driver, even one that would have flipped its other pins.
  expectLine("err pin axis 3 driver cannot use those pins", request("config 3 dir=200 steplow=1"));
  // So is one leaving out a pin the driver needs, without letting go of
  // the pins it has for a moment.
  expectStarts("ok axis=3", request("config 3 en=40"));
  uint32_t step = hal::native::releases(kStep3);
  uint32_t dir = hal::native::releases(kDir3);
  uint32_t enable = hal::native::releases(40);
  expectLine("err pin axis 3 driver cannot use those pins", request("config 3 dir=-"));
  TEST_ASSERT_EQUAL_UINT32(step, hal::native::releases(kStep3));
  TEST_ASSERT_EQUAL_UINT32(dir, hal::native::releases(kDir3));
  TEST_ASSERT_EQUAL_UINT32(enable, hal::native::releases(40));
  TEST_ASSERT_EQUAL_UINT64(0, harness::pin(kStep3).rises);
  TEST_ASSERT_FALSE(hal::native::level(kStep3));
  TEST_ASSERT_TRUE(hal::native::output(kStep3));
}

// MF11: every setting reads back as it was given.
void test_axis_settings_read_back() {
  expectLine(
      "ok axis=1 driver=stepdir ready=1 step=2 dir=3 en=- steplow=0 reverse=0 enhigh=0 "
      "speed=2000 accel=4000 min=-1000000000 max=1000000000 scale=1 unit=- name=- settle=0 backlash=0 small=- large=-",
      request("config 1"));
  expectLine(
      "ok #6 axis=1 driver=stepdir ready=1 step=2 dir=3 en=- steplow=0 reverse=1 enhigh=0 "
      "speed=9800 accel=10000000 min=-500 max=500 scale=1777.7778 unit=deg name=pan settle=0 backlash=0 small=- large=-",
      request("#6 config 1 reverse=1 speed=9800 accel=10000000 min=-500 max=500 "
              "scale=1777.7778 unit=deg name=pan"));
  expectStarts("ok axis=1", request("config 1 scale=0.5 name=- unit=mm"));
  expectLine("0.5", field(request("config 1"), "scale"));
  expectLine("-", field(request("config 1"), "name"));
  expectLine("err arg bad value for speed", request("config 1 speed=9801"));
  expectLine("err arg bad value for speed", request("config 1 speed=0"));
  expectLine("err arg bad value for scale", request("config 1 scale=0"));
  expectLine("err arg bad value for scale", request("config 1 scale=0.000099"));
  expectLine("err arg bad value for scale", request("config 1 scale=1000000.01"));
  expectStarts("ok axis=1", request("config 1 scale=0.0001"));
  TEST_ASSERT_EQUAL_STRING("0.0001", field(request("config 1"), "scale").c_str());
  expectStarts("ok axis=1", request("config 1 scale=1000000"));
  expectStarts("ok axis=1", request("config 1 small=0.1 large=12.5"));
  expectLine("0.1", field(request("config 1"), "small"));
  expectLine("12.5", field(request("config 1"), "large"));
  expectLine("-", field(request("config 2"), "small"));
  expectLine("err arg bad value for small", request("config 1 large=5 small=0"));
  expectLine("err arg bad value for large", request("config 1 large=1000001"));
  expectLine("12.5", field(request("config 1"), "large"));
  expectStarts("ok axis=1", request("config 1 small=-"));
  expectLine("-", field(request("config 1"), "small"));
  expectLine("12.5", field(request("config 1"), "large"));
  expectLine("err arg bad value for name", request("config 1 name=what?"));
  // Nothing given is not none, which is -.
  expectLine("err arg bad value for name", request("config 1 name="));
  expectLine("err arg bad value for name", request("config name="));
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
void checkLegacySettings(uint8_t layout) {
  expectStarts("ok", request("config 1 speed=1234 settle=350 backlash=20"));
  expectLine("ok", request("save"));
  // Recreate the old little-endian header, excluding newer fields.
  uint8_t* data = hal::native::storage();
  uint16_t size = offsetof(settings::Settings, steps);
  if (layout == 1) size = offsetof(settings::Settings, settleMs);
  if (layout == 2) size = offsetof(settings::Settings, backlash);
  if (layout == 4) {
    // The references came right after the backlash.
    memmove(data + 12 + size, data + 12 + offsetof(settings::Settings, references),
            sizeof(settings::References));
    size += sizeof(settings::References);
  }
  data[4] = layout;
  data[6] = size & 255;
  data[7] = size >> 8;
  uint16_t crc = 0xffff;
  for (unsigned i = 12; i < 12u + size; ++i) {
    crc ^= data[i] << 8;
    for (int bit = 0; bit < 8; ++bit) {
      crc = (crc << 1) ^ ((crc & 0x8000) ? 0x1021 : 0);
    }
  }
  data[10] = crc & 255;
  data[11] = crc >> 8;
  expectLine("saved", field(boot(true), "config"));
  expectLine("1234", field(request("config 1"), "speed"));
  expectLine(layout == 1 ? "0" : "350", field(request("config 1"), "settle"));
  expectLine(layout >= 3 ? "20" : "0", field(request("config 1"), "backlash"));
  expectLine("-", field(request("config 1"), "small"));
  expectLine(layout == 4 ? "ok 1=0" : "ok", request("home"));
  // Written the new way by a point alone, keeping the rest.
  expectLine(layout == 4 ? "ok 1=0 2=0" : "ok 2=0", request("home 2=1"));
  TEST_ASSERT_EQUAL_INT(5, data[4]);
  expectLine("saved", field(boot(true), "config"));
  expectLine("1234", field(request("config 1"), "speed"));
  expectLine("-", field(request("config 1"), "large"));
  expectLine(layout == 4 ? "ok 1=0 2=0" : "ok 2=0", request("home"));
}

void test_legacy_settings() {
  checkLegacySettings(1);
  checkLegacySettings(2);
  checkLegacySettings(3);
  expectLine("ok", request("defaults"));
  expectLine("ok 1=0", request("home 1=1"));
  checkLegacySettings(4);
}

void test_points_survive_a_power_cycle() {
  expectLine("ok", request("home"));
  expectStarts("err arg", request("home 1=1 2=2"));
  expectLine("ok", request("home"));
  expectStarts("ok 1=50 2=-10", request("pos 1=50 2=-10"));
  expectLine("ok 1=50 2=-10", request("home 1=1 2=1"));
  expectStarts("ok ms=", request("move 1=80"));
  waitFor("! idle");
  expectStarts("ok 1=0", request("pos 1=0"));
  expectStarts("ok ms=", request("move 1=20 2=15"));
  waitFor("! idle");
  boot(true);
  expectStarts("ok 1=-30 2=-10", request("pos"));
  expectLine("ok 1=-30 2=-10", request("home"));
  // An automatic point save must leave unrelated controller settings alone.
  expectStarts("ok axis=1", request("config 1 speed=1234"));
  expectLine("ok", request("save"));
  expectStarts("ok axis=1", request("config 1 speed=2345"));
  expectStarts("ok ms=", request("move 1=20 2=15"));
  waitFor("! idle");
  expectLine("ok 1=20 2=15", request("home 1=1 2=1"));
  expectStarts("ok 1=0 2=0", request("pos 1=0 2=0"));
  expectStarts("ok ms=", request("move 1=3 2=-5"));
  waitFor("! idle");
  boot(true);
  expectLine("1234", field(request("config 1"), "speed"));
  expectStarts("ok 1=0 2=0", request("pos"));
  expectLine("ok 1=0 2=0", request("home"));
  expectStarts("ok ms=", request("move 1=0 2=0"));
  expectStarts("! idle why=done 1=0 2=0", waitFor("! idle"));
}

// MF19: Home is set to a position the axis is not at, without moving it.
void test_home_is_set_to_a_position() {
  expectStarts("err arg", request("sethome"));
  expectStarts("err arg", request("sethome 1=far"));
  expectStarts("err axis", request("sethome 9=1"));
  expectStarts("err range", request("sethome 1=5 2=1000000001"));
  expectLine("ok", request("home"));
  expectStarts("ok 1=100 2=0", request("pos 1=100"));
  expectLine("ok 1=-250 2=1", request("sethome 1=-250 2=1"));
  expectStarts("ok 1=100 2=0", request("pos"));
  // Measured from zero, and staying where it is as zero changes.
  expectStarts("ok 1=0 2=0", request("pos 1=0"));
  expectLine("ok 1=-350 2=1", request("home"));
  expectStarts("ok ms=", request("move 1=5000"));
  expectLine("err busy the rig is moving", request("sethome 1=1"));
  waitFor("! idle");
  // Kept through a power cycle, where the axis is taken to be there.
  boot(true);
  expectLine("ok 1=-350 2=1", request("home"));
  expectStarts("ok 1=-350 2=1", request("pos"));
}

void test_startup_assumes_home_only_on_axes_with_home() {
  expectStarts("ok 1=42 2=17", request("pos 1=42 2=17"));
  expectLine("ok 1=42", request("home 1=1"));
  expectStarts("ok ms=", request("move 1=84 2=65"));
  waitFor("! idle");
  boot(true);
  expectStarts("ok state=idle 1=42 2=0", request("status"));
  expectStarts("ok ms=", request("move 1=43"));
  expectStarts("! idle why=done 1=43 2=0", waitFor("! idle"));
}

void test_settings_survive_a_power_cycle() {
  expectStarts("ok axis=1", request("config 1 speed=1234 settle=350 scale=80 unit=mm name=pan small=0.5"));
  expectStarts("ok name=dolly", request("config name=dolly"));
  expectLine("ok", request("save"));
  expectLine("! ready brick-moco proto=1 fw=" BRICK_MOCO_FIRMWARE " board=native axes=8 config=saved", boot(true));
  expectStarts("ok axis=1 driver=stepdir ready=1 step=2 dir=3 en=- steplow=0 reverse=0 "
               "enhigh=0 speed=1234 accel=4000 min=-1000000000 max=1000000000 scale=80 unit=mm "
               "name=pan settle=350 backlash=0 small=0.5 large=-",
               request("config 1"));
  expectLine("dolly", field(request("info"), "name"));
  // No position has been set yet.
  expectStarts("ok 1=0 2=0", request("pos"));
  hal::native::storage()[20] ^= 0xFF;
  expectLine("! ready brick-moco proto=1 fw=" BRICK_MOCO_FIRMWARE " board=native axes=8 config=defaults", boot(true));
  expectLine("2000", field(request("config 1"), "speed"));
}

void test_defaults_preserve_rebased_positions() {
  expectStarts("ok ms=", request("move 1=500 2=-100"));
  waitFor("! idle");
  expectStarts("ok 1=0 2=17", request("pos 1=0 2=17"));
  expectLine("ok 1=0", request("home 1=1"));
  expectLine("ok", request("defaults"));
  expectStarts("ok 1=0 2=17", request("pos"));
  expectLine("ok", request("home"));
}

void test_defaults_put_the_board_profile_back() {
  expectStarts("ok axis=2", request("config 2 step=30 dir=31 speed=10 en=40"));
  expectLine("ok", request("defaults"));
  TEST_ASSERT_FALSE(hal::native::output(40));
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
  // 1.098 s, in whole 5 ms segments.
  expectLine("ok ms=1100", reply);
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

// MF7: the axes of a move keep to each one's own speed and acceleration, so
// the slowest sets the pace whichever it is.
void test_the_slowest_axis_sets_the_pace() {
  for (bool swapped : {false, true}) {
    const char* fast = swapped ? "2" : "1";
    const char* slow = swapped ? "1" : "2";
    uint8_t slowPin = swapped ? kStep1 : kStep2;
    boot();
    expectStarts("ok", request(std::string("config ") + slow + " speed=300"));
    expectStarts("ok", request(std::string("config ") + fast + " speed=2000 accel=4000"));
    std::string reply = request("move 1=1000 2=1000");
    // 1000 steps at 300 a second.
    TEST_ASSERT_GREATER_OR_EQUAL_INT(3333, number(field(reply, "ms")));
    TEST_ASSERT_LESS_OR_EQUAL_INT(3500, number(field(reply, "ms")));
    expectStarts("! idle why=done 1=1000 2=1000 ", waitFor("! idle"));
    expectSmooth(risesPerWindow(slowPin), 16, 16);

    boot();
    expectStarts("ok", request(std::string("config ") + slow + " speed=2000 accel=100"));
    // Its 100 steps at 100 a second squared take 2 s; the other's 1000
    // alone take 1.
    expectLine("ok ms=2000", request(std::string("move ") + fast + "=1000 " + slow + "=100"));
    expectStarts("! idle why=done ", waitFor("! idle"));
  }
}

// MF7, MF11: taking up backlash keeps to the axis's speed and acceleration
// as a move does, and is part of the time the move says it takes.
void test_backlash_takeup_keeps_to_speed_and_acceleration() {
  expectStarts("ok", request("config 1 speed=1000 accel=2000 backlash=200"));
  expectStarts("ok", request("move 1=500"));
  waitFor("! idle");
  size_t before = harness::pin(kStep1).riseTicks.size();
  TEST_ASSERT_EQUAL_UINT64(500, before);
  std::string reply = request("move 1=400");
  uint32_t took = 0;
  while (harness::pin(kStep1).riseTicks.size() < before + 200 && took < 5000) {
    expectLine("500", field(request("pos"), "1"));
    run(1);
    took++;
  }
  std::string idle;
  while (idle.empty() && took < 5000) {
    idle = waitFor("! idle", 1);
    took++;
  }
  expectStarts("! idle why=done 1=400 ", idle);
  TEST_ASSERT_INT_WITHIN(10, number(field(reply, "ms")), took);
  TEST_ASSERT_EQUAL_UINT64(before + 300, harness::pin(kStep1).rises);
  expectSmooth(risesPerWindow(kStep1, before), 51, 7);
  expectNoTimingProblems();
}

// MF8: a jog speeds up, slows, and turns around no faster than its axis
// may.
void test_a_jog_keeps_to_its_acceleration() {
  expectStarts("ok", request("config 1 speed=2000 accel=4000"));
  auto jog = [](const char* speed, int ms) {
    for (int i = 0; i < ms; i += 250) {
      expectLine("ok", request(std::string("jog 1=") + speed));
      run(250);
    }
  };
  jog("2000", 1000);
  // Up to 2000 a second in half a second, and half a second at it, less
  // what is queued ahead.
  TEST_ASSERT_INT_WITHIN(120, 1500, static_cast<long>(harness::pin(kStep1).rises));
  jog("-2000", 1500);
  expectLine("ok", request("jog 1=0"));
  expectStarts("! idle why=stop", waitFor("! idle", 1000));
  // 100 steps in 50 ms at the most, changing by 10 at 4000 a second squared.
  expectSmooth(risesPerWindow(kStep1), 101, 13);
  // It came to rest before it turned: no two steps either side of that are
  // as close as at any speed kept.
  const auto& rises = harness::pin(kStep1).riseTicks;
  uint64_t widest = 0;
  for (size_t i = 1; i < rises.size(); i++) {
    uint64_t gap = rises[i] - rises[i - 1];
    widest = gap > widest ? gap : widest;
  }
  TEST_ASSERT_GREATER_THAN(100, widest);
  expectNoTimingProblems();
}

// MF8, MF11: a jog its host no longer renews, as one that crashed, stops as
// soon as the setting says.
void test_a_jog_times_out_when_its_time_says() {
  long before = 0;
  for (int timeout : {500, 200}) {
    boot();
    expectStarts("ok", request("config jog=" + std::to_string(timeout)));
    expectLine("ok", request("jog 1=1000"));
    // Renewed in time, it goes on.
    for (int i = 0; i < 5; i++) {
      run(static_cast<uint32_t>(timeout - 100));
      expectLine("ok", request("jog 1=1000"));
    }
    expectLine("", waitFor("! idle", static_cast<uint32_t>(timeout - 20)));
    // Then what is queued ahead, and a quarter of a second to slow down.
    std::string idle = waitFor("! idle", 20 + 40 + 250 + 60);
    expectStarts("! idle why=timeout 1=", idle);
    long moved = number(field(idle, "1"));
    if (before != 0) {
      TEST_ASSERT_LESS_THAN(before, moved);
    }
    before = moved;
  }
}

// MF9: axes stopped in the middle of a move stay on its line.
void test_stop_keeps_axes_in_proportion() {
  for (uint32_t at : {100, 300, 1000, 2200}) {
    boot();
    expectStarts("ok ms=", request("move 1=4000 2=-2000 3=1000"));
    run(at);
    expectLine("ok", request("stop"));
    long last = 0;
    std::string idle;
    for (int i = 0; i < 700 && idle.empty(); i++) {
      std::string pos = request("pos");
      long one = number(field(pos, "1"));
      TEST_ASSERT_GREATER_OR_EQUAL_INT(last, one);
      TEST_ASSERT_LESS_OR_EQUAL_INT(4000, one);
      TEST_ASSERT_INT_WITHIN(2, -one / 2, number(field(pos, "2")));
      TEST_ASSERT_INT_WITHIN(2, one / 4, number(field(pos, "3")));
      last = one;
      idle = waitFor("! idle", 3);
    }
    expectStarts("! idle why=", idle);
    TEST_ASSERT_EQUAL_UINT64(number(field(idle, "1")), harness::pin(kStep1).rises);
    TEST_ASSERT_EQUAL_UINT64(-number(field(idle, "2")), harness::pin(kStep2).rises);
    TEST_ASSERT_EQUAL_UINT64(number(field(idle, "3")), harness::pin(kStep3).rises);
    expectNoTimingProblems();
  }
}

// MF6, MF11: settings are taken all together or not at all, so a rig is
// never left with half of a change, such as a new limit at the old speed.
void test_a_refused_config_changes_nothing() {
  std::string axis = request("config 1");
  for (const char* change : {
           "config 1 speed=100 settle=5 backlash=9 color=red",
           "config 1 max=50 step=4",
           "config 1 accel=7 min=10 max=5",
           "config 1 speed=100 max",
       }) {
    expectStarts("err ", request(change));
    expectLine(axis.c_str(), request("config 1"));
  }
  std::string controller = request("config");
  expectStarts("err ", request("config jog=200 name=what?"));
  expectLine(controller.c_str(), request("config"));
}

int main() {
  UNITY_BEGIN();
  RUN_TEST(test_it_says_who_it_is);
  RUN_TEST(test_requests_are_answered_with_their_ids);
  RUN_TEST(test_a_long_line_is_refused_whole);
  RUN_TEST(test_a_move_reaches_its_targets_together);
  RUN_TEST(test_a_move_keeps_to_speed_and_acceleration);
  RUN_TEST(test_a_move_can_be_given_a_least_time);
  RUN_TEST(test_backlash_reversals);
  RUN_TEST(test_backlash_resets_on_rewire_and_release);
  RUN_TEST(test_backlash_interrupted);
  RUN_TEST(test_settle_after_motion);
  RUN_TEST(test_stop_cancels_settle);
  RUN_TEST(test_legacy_settings);
  RUN_TEST(test_a_move_nowhere_is_done_at_once);
  RUN_TEST(test_bad_moves_are_refused);
  RUN_TEST(test_a_moving_rig_refuses_what_would_upset_it);
  RUN_TEST(test_stop_slows_a_move_to_rest);
  RUN_TEST(test_halt_keeps_a_limit_reached);
  RUN_TEST(test_a_halt_behind_a_request_is_read);
  RUN_TEST(test_halt_stops_at_once);
  RUN_TEST(test_positions_count_the_pulses_sent);
  RUN_TEST(test_long_moves_end_on_their_targets);
  RUN_TEST(test_a_long_jog_slows_gently_to_its_limit);
  RUN_TEST(test_a_jog_never_stops_short_of_its_limit);
  RUN_TEST(test_a_jog_moves_only_its_axes);
  RUN_TEST(test_a_jog_stopped_ends_as_a_stop);
  RUN_TEST(test_a_jog_runs_while_renewed);
  RUN_TEST(test_a_jog_not_renewed_times_out);
  RUN_TEST(test_a_jog_stops_at_a_soft_limit);
  RUN_TEST(test_pos_sets_positions);
  RUN_TEST(test_enable_pins_power_axes);
  RUN_TEST(test_a_restart_keeps_its_pins_driven);
  RUN_TEST(test_settings_leave_the_pins_alone);
  RUN_TEST(test_pins_are_checked);
  RUN_TEST(test_axis_settings_read_back);
  RUN_TEST(test_reverse_and_steplow_change_the_pins);
  RUN_TEST(test_points_survive_a_power_cycle);
  RUN_TEST(test_home_is_set_to_a_position);
  RUN_TEST(test_startup_assumes_home_only_on_axes_with_home);
  RUN_TEST(test_settings_survive_a_power_cycle);
  RUN_TEST(test_defaults_preserve_rebased_positions);
  RUN_TEST(test_defaults_put_the_board_profile_back);
  RUN_TEST(test_back_and_forth_keeps_pulses_clean);
  RUN_TEST(test_every_axis_at_top_speed);
  RUN_TEST(test_the_slowest_axis_sets_the_pace);
  RUN_TEST(test_backlash_takeup_keeps_to_speed_and_acceleration);
  RUN_TEST(test_a_jog_keeps_to_its_acceleration);
  RUN_TEST(test_a_jog_times_out_when_its_time_says);
  RUN_TEST(test_stop_keeps_axes_in_proportion);
  RUN_TEST(test_a_refused_config_changes_nothing);
  return UNITY_END();
}
