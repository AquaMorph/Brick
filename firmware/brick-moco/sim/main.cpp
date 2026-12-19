// The simulator (MF17): the firmware on the simulated board, taking requests
// on standard input and answering on standard output, so the protocol can
// be tried, and a host tested, without a board.
//
//   brick-moco-sim [--fast] [--eeprom FILE]
//
// Time runs as on a board unless --fast is given, when it runs as fast as
// it can. --eeprom keeps the saved settings in FILE between runs. Once its
// input ends, the simulator lets the rig come to rest and exits.
#include <poll.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

#include <chrono>
#include <string>

#include "../src/firmware.h"
#include "../src/hal/hal.h"
#include "../src/motion.h"
#include "../src/protocol.h"

namespace {

// Ticks run between passes of the main loop: 1 ms.
constexpr uint32_t kTicksAPass = board::kTickHz / 1000;

void flushOutput() {
  std::string output = hal::native::takeOutput();
  if (!output.empty()) {
    fwrite(output.data(), 1, output.size(), stdout);
    fflush(stdout);
  }
}

// Reads what is waiting on standard input. False once it has ended.
bool readInput(int waitMs) {
  struct pollfd fd = {STDIN_FILENO, POLLIN, 0};
  if (poll(&fd, 1, waitMs) <= 0) {
    return true;
  }
  char buffer[256];
  ssize_t count = read(STDIN_FILENO, buffer, sizeof buffer);
  if (count <= 0) {
    return false;
  }
  hal::native::feed(std::string(buffer, static_cast<size_t>(count)));
  return true;
}

void loadEeprom(const char* path) {
  FILE* file = fopen(path, "rb");
  if (file == nullptr) {
    return;
  }
  size_t read = fread(hal::native::storage(), 1, hal::storageSize(), file);
  (void)read;
  fclose(file);
}

void saveEeprom(const char* path) {
  FILE* file = fopen(path, "wb");
  if (file == nullptr) {
    fprintf(stderr, "cannot write %s\n", path);
    return;
  }
  fwrite(hal::native::storage(), 1, hal::storageSize(), file);
  fclose(file);
}

}  // namespace

int main(int argc, char** argv) {
  bool fast = false;
  const char* eeprom = nullptr;
  for (int i = 1; i < argc; i++) {
    if (strcmp(argv[i], "--fast") == 0) {
      fast = true;
    } else if (strcmp(argv[i], "--eeprom") == 0 && i + 1 < argc) {
      eeprom = argv[++i];
    } else {
      fprintf(stderr, "usage: %s [--fast] [--eeprom FILE]\n", argv[0]);
      return 2;
    }
  }
  if (eeprom != nullptr) {
    loadEeprom(eeprom);
  }
  firmware::setup();
  flushOutput();
  auto start = std::chrono::steady_clock::now();
  bool open = true;
  for (;;) {
    if (open) {
      open = readInput(fast ? 0 : 1);
    }
    if (fast) {
      hal::native::advanceTicks(kTicksAPass);
    } else {
      auto elapsed = std::chrono::steady_clock::now() - start;
      uint64_t due = static_cast<uint64_t>(
                         std::chrono::duration_cast<std::chrono::microseconds>(elapsed).count()) *
                     board::kTickHz / 1000000;
      while (hal::native::ticks() < due) {
        hal::native::advanceTicks(kTicksAPass);
        firmware::loop();
      }
    }
    firmware::loop();
    flushOutput();
    if (!open && !hal::native::inputWaiting() && !protocol::waiting() &&
        motion::state() == motion::State::kIdle) {
      break;
    }
  }
  if (eeprom != nullptr) {
    saveEeprom(eeprom);
  }
  return 0;
}
