# Brick MOCO Firmware

Firmware for do-it-yourself motion control rigs. It drives up to eight stepper motors from an Arduino Uno, an Arduino Mega 2560, or a Teensy, through stepper drivers such as the TMC2209 wired to STEP and DIR pins. A host, such as Brick, a script, or you at a serial monitor, tells it where to move in lines of text, and the firmware plans the motion and makes every step itself.

The full specification is [MOCO Firmware](../../docs/specs/moco-firmware.md) (MF1 to MF19): the protocol, the timing guarantees, and how to extend the firmware. This guide is the practical side.

## Boards

| Board | Name | Axes | Top speed (steps a second) | Default wiring |
| --- | --- | --- | --- | --- |
| Arduino Uno | `uno` | 4 | 9800 | Arduino CNC Shield V3 |
| Arduino Mega 2560 | `mega2560` | 8 | 5800 | RAMPS 1.4 for axes 1 to 5 |
| Teensy LC | `teensylc` | 8 | 9800 | Teensy wiring, and cannot `save` |
| Teensy 3.1 and 3.2 | `teensy32` | 8 | 19800 | Teensy wiring |
| Teensy 3.5, 3.6 | `teensy35`, `teensy36` | 8 | 24800 | Teensy wiring |
| Teensy 4.0, 4.1, MicroMod | `teensy40`, `teensy41`, `teensymm` | 8 | 49800 | Teensy wiring |

The Teensy LC has too little EEPROM to keep the settings, so it starts with its defaults each time and the host gives it its settings when it connects.

The wiring is only where each axis starts. Any axis can be moved to other pins with `config` (see [Setting Up Axes](#setting-up-axes)).

### Teensy Wiring

Each axis has its STEP pin on an even pin and its DIR pin on the next one up, with no enable pins, so the drivers are always powered. This is the wiring the DFMoco Teensy sketch uses, so a rig built for it needs no changes.

| Axis | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| STEP | 2 | 4 | 6 | 8 | 14 | 16 | 18 | 20 |
| DIR | 3 | 5 | 7 | 9 | 15 | 17 | 19 | 21 |

### Arduino CNC Shield V3 (Uno)

| Axis | 1 (X) | 2 (Y) | 3 (Z) | 4 (A) |
| --- | --- | --- | --- | --- |
| STEP | 2 | 3 | 4 | 12 |
| DIR | 5 | 6 | 7 | 13 |
| EN | 8 | 8 | 8 | 8 |

The A axis needs the shield's jumpers set to clone it to D12 and D13. All four drivers share the enable pin, so `enable` powers them on and off together.

### RAMPS 1.4 (Mega 2560)

| Axis | 1 (X) | 2 (Y) | 3 (Z) | 4 (E0) | 5 (E1) |
| --- | --- | --- | --- | --- | --- |
| STEP | 54 (A0) | 60 (A6) | 46 | 26 | 36 |
| DIR | 55 (A1) | 61 (A7) | 48 | 28 | 34 |
| EN | 38 | 56 (A2) | 62 (A8) | 24 | 30 |

Axes 6 to 8 have no driver until you give them pins.

## Wiring a TMC2209

The TMC2209 runs here in its standalone mode: the firmware sends it a pulse on STEP for each step and a level on DIR for the direction, and the driver's own pins set its microstepping. Set the module up for standalone STEP and DIR use as its maker describes, then wire:

- **STEP** and **DIR** to the axis's pins.
- **EN** to the axis's enable pin, if it has one, or to GND to keep the driver always on. The TMC2209 is enabled when EN is low, which is what the firmware does unless the axis has `enhigh=1`.
- **VIO** (sometimes labeled VDD) to the board's logic supply: **5 V** on an Uno or Mega, **3.3 V** on a Teensy. A Teensy 4.x is not 5 V tolerant, and a driver whose VIO is 5 V may not read 3.3 V pulses reliably.
- **GND** to the board's GND, so the two share a ground.
- **VM** and its GND to the motor supply, 4.75 V to 29 V.
- The motor's two coils to 1A/1B and 2A/2B.

**MS1** and **MS2** set the microstepping. Tie each to GND or VIO:

| MS2 | MS1 | Microsteps |
| --- | --- | --- |
| GND | GND | 1/8 |
| GND | VIO | 1/32 |
| VIO | GND | 1/64 |
| VIO | VIO | 1/16 |

Set the motor current with the module's potentiometer as its maker describes. Never connect or disconnect a motor while the driver is powered, as that can destroy it.

The firmware counts steps, whatever their size, so it needs no microstepping setting. A 200-step motor at 1/16 takes 3200 steps a turn. Other drivers that take STEP and DIR, such as the TMC2208, A4988, DRV8825, TB6600, and DM542, wire the same way (MF13). An optocoupled driver whose STEP input is active low takes `steplow=1`.

## Building and Uploading

Uploading the firmware replaces whatever the board ran before. To go back, upload that firmware again.

### Without Building

Each of [Brick's releases](https://github.com/AquaMorph/Brick/releases) has the firmware for every board in its `Brick-<version>-firmware.zip`, in `moco/`. Upload a Teensy's `.hex` with PJRC's [Teensy Loader](https://www.pjrc.com/teensy/loader.html). For an Uno, with its serial port in place of `/dev/ttyACM0`:

```sh
avrdude -p atmega328p -c arduino -b 115200 -P /dev/ttyACM0 -U flash:w:brick-moco-uno.hex:i
```

For a Mega 2560:

```sh
avrdude -p atmega2560 -c wiring -b 115200 -D -P /dev/ttyACM0 -U flash:w:brick-moco-mega2560.hex:i
```

### PlatformIO

[PlatformIO](https://platformio.org) builds every board from the command line, pinned to the same compilers and Arduino cores CI uses. Install it into a virtual environment from `requirements.txt`, which checks every package against its hash:

```sh
cd firmware/brick-moco
python3 -m venv .venv
.venv/bin/pip install --require-hashes --no-deps -r requirements.txt
```

Then build and upload for your board, by its environment in `platformio.ini`:

```sh
.venv/bin/pio run -e teensy41 -t upload
```

The environments are `uno`, `mega2560`, `teensylc`, `teensy31` (for the 3.1 and 3.2), `teensy35`, `teensy36`, `teensy40`, `teensy41`, and `teensymm`. `pio run` alone builds them all. `.venv/bin/pio device monitor` opens a serial monitor at 115200 baud.

### Arduino IDE

For the Uno, use the PlatformIO build above to fit the firmware in flash. For other boards, open `brick-moco.ino` in the Arduino IDE, pick the board in **Tools > Board**, and upload. The IDE builds everything in `src/` with it, and the firmware picks the board's settings by itself. For a Teensy, install [Teensyduino](https://www.pjrc.com/teensy/td_download.html) first and keep **Tools > USB Type** at **Serial**. The serial monitor needs **Newline** as its line ending, at 115200 baud.

## Talking to It

Open a serial monitor at 115200 baud. Each line you send is a request, and each gets exactly one reply, `ok` or `err`. Lines starting with `!` are events the firmware sends by itself. Here is a session with the simulator (see [Simulator and Tests](#simulator-and-tests)), which answers as a board does:

```text
! ready brick-moco proto=1 fw=2026.11.0 board=native axes=8 config=defaults
info
ok brick-moco proto=1 fw=2026.11.0 board=native axes=8 rate=9800 line=120 points=1 sethome=1 name=-
config 1 speed=4000 accel=8000 scale=17.7778 unit=deg name=pan
ok axis=1 driver=stepdir ready=1 step=2 dir=3 en=- steplow=0 reverse=0 enhigh=0 speed=4000 accel=8000 min=-1000000000 max=1000000000 scale=17.7778 unit=deg name=pan settle=0 backlash=0 small=- large=-
#2 move 1=3200 2=-1600
ok #2 ms=1300
status
ok state=moving left=640 1=1656 2=-828 3=0 4=0 5=0 6=0 7=0 8=0
! idle #2 why=done 1=3200 2=-1600 3=0 4=0 5=0 6=0 7=0 8=0
#3 jog 2=800
ok #3
jog 2=800
ok
jog 2=0
ok
! idle #3 why=stop 1=3200 2=-605 3=0 4=0 5=0 6=0 7=0 8=0
move 3=2000000000
err range axis 3 target is past its min or max
fly
err unknown no command fly
```

`help` lists the commands. In short:

| Request | Does |
| --- | --- |
| `info` | Says what the controller is: firmware, board, axes, top speed (MF4). |
| `status` | Says what the rig is doing and where each axis is (MF5). |
| `pos`, `pos 1=0 2=0` | Says where the axes are, or tells the firmware where they are without moving them (MF5). |
| `home`, `home 1=1 2=1` | Reads Home or sets the selected axes’ current positions as Home (MF19). |
| `sethome 1=3200` | Sets Home to positions in steps, without moving there (MF19). |
| `move 1=3200 2=-1600 t=5000` | Moves axes to positions in steps, arriving together, taking at least `t` milliseconds (MF7). |
| `jog 1=500 2=-200` | Runs axes at speeds in steps a second, until given 0 or not renewed within the jog time (MF8). |
| `stop` | Slows everything to a stop (MF9). |
| `halt` | Stops everything at once, without slowing (MF9). |
| `enable`, `enable 1=0` | Says which motors are powered, or lets a motor with an enable pin turn freely (MF10). |
| `config`, `config 1`, `config 1 speed=4000` | Reads or changes the controller's settings or an axis's (MF11). |
| `save` | Keeps the settings through a power cycle (MF12). |
| `defaults` | Puts the board's settings back (MF12). |

Put `#` and a number before a request, as in `#2 move 1=3200`, and its reply carries the same id, as does the `! idle` event that ends a move or jog it started.

On boards reporting `points=1` in `info`, Home and Zero take effect immediately. The firmware automatically writes these points to EEPROM without saving unrelated settings. On power-up or reset, the board assumes each motor is at its saved Home relative to Zero. Axes without a saved Home start at zero. Startup sends no movement commands. Teensy LC lacks space for persistent settings.

Park the rig at Home before shutting down. If the rig is elsewhere on restart, align it or correct its coordinates before commanding a move. The controller cannot verify the physical position.

## Using It With Brick

Plug the board into a USB port. Brick finds every board running Brick MOCO on its USB serial ports by itself, while a project has motors or the MOCO tab shows, so there is no port to pick. It passes over the ports of the project's DMX devices.

Each board is known by its name, so a rig of several boards, or one moved to another computer or USB port, is found again. Open **Controllers** in the MOCO tab's toolbar, pick the board, type a name such as `slider`, and click **Name It**, which saves it on the board. Give every board its own name. The same dialog changes the board's settings, such as each motor's top speed, acceleration, pins, and soft limits: **Apply** sends those changed, and **Save to Board** sends them and saves every setting so the board starts with them. **Export…** keeps them in a file and **Import…** loads one, to set up a replacement board as the old one was.

On the MOCO tab, the house and **0** buttons beside **All motors**, above the lanes, send the rig to Home and to zero. Right-click them for **Set Home**, which sets the current pose, and **Set Rig Zero**, which sets all project motors to zero without moving them. Each lane has the same buttons for its own motor. Both points save automatically on supported boards. Resetting Zero preserves the physical Home location. Existing keyframe numbers stay unchanged.

Then **Add Axis > Motor** lists each named board, and under it the motors you can key, by their numbers here. In the motor's lane, use the steps on either side of its position to move backward or forward, and right-click one to pick another distance. **Save to Board** in that menu keeps the distances on the board, as does **Step buttons** in the motor's settings, so the rig brings them along to any computer. The diamond sets a key at the playhead where the motor is. **Move Rig Here**, **Preview Move**, and capturing on the Animation tab send each board's motors where the keys put them, and wait for them all to get there.

To check that a board answers, with nothing wired to axis 1 or with its motor free to turn, run from the repository root:

```sh
BRICK_MOCO_PORT=/dev/cu.usbmodem1234 cargo test -p brick-moco real -- --ignored --test-threads=1
```

## Setting Up Axes

Each axis's settings are read with `config 1` and changed by adding `key=value` words, all in one request or several. On a Teensy, for example:

```text
config 2 step=22 dir=23 en=-
config 2 speed=6000 accel=20000 min=-3200 max=3200
config 2 scale=8.8889 unit=deg name=tilt reverse=1
```

- `step`, `dir`, `en`: the axis's pins, as numbered on the board, `-` for none. An enable pin may be shared by axes, which are then powered together.
- `reverse=1` turns the motor the other way for the same steps, in place of rewiring it.
- `steplow=1` makes pulses low, for drivers that want that. `enhigh=1` makes the enable pin high to power the motor.
- `speed` and `accel`: the top speed in steps a second and the acceleration in steps a second squared. Start slow, and raise them until the motor misses steps, then back off.
- `small` and `large`: how far the small and large step buttons in the motor's lane move it, in its unit, or in steps without one (`-`, the default, lets Brick pick what suits the unit). In Brick's controller settings enter them under **Display → Step buttons**, or send `config 1 small=0.5 large=25` and `save`.
- `backlash`: motor steps lost on a reversal (0–32767, default 0). In Brick’s controller settings, enter this under **Motion → Backlash**, or send `config 1 backlash=20` and `save` for 20 steps on axis 1. To measure it, start with compensation off, move in one direction until the axis is engaged, then reverse one step at a time and count the steps before the load starts moving. Repeat to check. After restarting, changing backlash or driver settings (including wiring and direction), or releasing a motor, move in one direction to engage the drive before setting zero. Too high a value can move the load beyond its intended position.
- `settle`: milliseconds to wait after the last step before reporting idle (0–30000, default 0). Use `config 1 settle=500` and then `save` for half a second on axis 1. A coordinated move waits once for the longest delay among axes that moved. Brick adds any project settle time afterward.
- `min` and `max`: soft limits in steps that no move or jog passes.
- `scale` and `unit`: steps to a unit, for hosts to show positions in. A 3200-step turn through a 2:1 belt is 6400 steps a turn, or 17.7778 steps a degree.
- `name`: what hosts call the axis.
- `driver=none` takes an axis out of use, and `driver=stepdir` puts it back with the board's pins.

`config name=slider jog=500` sets the controller's own name, to tell two controllers apart, and how long a jog runs without being renewed, in milliseconds.

Settings take effect at once but are lost at power off until you `save`. `defaults` goes back to the board's.

## Simulator and Tests

The firmware builds for your computer as well, with a simulated board (MF17). It has 8 axes wired as a Teensy is, with its pins, clock, serial port, and EEPROM in memory.

```sh
.venv/bin/pio test -e test     # run the tests
.venv/bin/pio run -e native    # build the simulator
.pio/build/native/program      # talk to it on standard input and output
```

The simulator runs in real time. `--fast` runs it as fast as it can, as for a script piping requests in, and `--eeprom FILE` keeps its saved settings in a file between runs. It exits once its input ends and the rig is at rest.

The tests talk to the firmware as a host does and watch the simulated pins as a driver does. Add one for each change of behavior, in `test/test_firmware/test_main.cpp`. From the repository root, with the virtual environment active (`. firmware/brick-moco/.venv/bin/activate`), `cargo xtask firmware` builds every board and runs the tests, as CI does, and `cargo xtask check` includes them.

## Source Layout

| Path | Holds |
| --- | --- |
| `brick-moco.ino` | The sketch, which starts the firmware. |
| `src/firmware.cpp` | Startup and the main loop. |
| `src/protocol.cpp` | The commands, their replies, and events. |
| `src/motion.cpp` | The motion planner, which cuts moves, jogs, and stops into 5 ms segments. |
| `src/stepper.cpp` | The step generator, the timer interrupt that pulses the pins. |
| `src/axes.cpp` | Starting drivers, pin checks, and enabling motors. |
| `src/drivers/` | The drivers: `stepdir.cpp`, and the list of them in `registry.cpp`. |
| `src/settings.cpp` | The settings and saving them. |
| `src/text.cpp` | Reading and writing the protocol's text. |
| `src/boards/` | A profile for each board. |
| `src/hal/` | The hardware layer for each family of boards, and the simulated one. |
| `sim/`, `test/` | The simulator and the tests. |

## Adding a Board

A board whose processor the firmware already supports, an AVR or a Teensy, needs a profile:

1. Copy a profile in `src/boards/` to `src/boards/<board>.h` and set its name, axes, tick rate, serial speed, reserved pins, and default pins. Pick a tick rate that leaves the main loop most of the processor with every axis stepping at once (MF15). Each profile's comment says how its rate was chosen.
2. Add the board's compiler macro to the list in `src/boards/board.h`.
3. Add an environment for it to `platformio.ini`, and to `default_envs` so CI builds it.

A board of a new family, such as an ESP32 or an RP2040, also needs a hardware layer: `src/hal/<family>.h` and `src/hal/<family>.cpp`, implementing everything `src/hal/hal.h` declares, and a line choosing it in `hal.h`. Its `OutputPin::high()` and `low()` run in the step interrupt, so they must take only a few cycles, as a write to a port's set or clear register does. Nothing outside `src/hal/` includes the board's headers. See MF16 for the full list.

## Adding a Driver

A driver turns an axis's steps into what its motor needs. The firmware has `stepdir`, for STEP and DIR stepper drivers. To add one, such as a TMC2209 set up over its UART:

1. Write `src/drivers/<driver>.cpp`, defining a `drivers::Type` (see `src/drivers/driver.h` and `stepdir.cpp`). It keeps its settings for an axis in the axis's 8 bytes of driver data, laid out as it likes.
2. Declare it in `src/drivers/registry.cpp` and add it at the **end** of `kTypes`. Saved settings name drivers by their place in that list, so never reorder it or take one out.
3. Give its settings names other than those every axis has: `driver`, `speed`, `accel`, `backlash`, `settle`, `min`, `max`, `scale`, `unit`, `small`, `large`, and `name`.
4. Add tests and describe it in the spec, beside MF13.

A driver for a motor told positions rather than steps, such as a hobby servo or a DC motor with an encoder, needs a hook in the step generator at the end of each segment. MF16 describes it.

## Adding a Command

Commands are in `src/protocol.cpp`. Write a function for it, call it from `dispatch`, and add it to `help`. It must send exactly one reply, `ok` or `err`, using the existing error codes where they fit (MF6). Describe it in the spec with a number of its own, and raise `kVersion` in `src/protocol.h` only if the change would break a host written for the version before (MF14). Text in `TEXT("...")` stays in flash on an Uno, which has only 2 KB of RAM.
