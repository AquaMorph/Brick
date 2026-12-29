// Flashes a controller's firmware from its page (B45), over WebHID, as the
// pad's flash.py does from a computer: change the two together. The protocol
// is in app/src/dfu/tdfu.c of Keychron's ZMK. The pad keeps an image aside
// until it has checked it, so one that is cut off or damaged never starts.

const VENDOR = 0x3434;
const PRODUCT = 0x0c00;
const USAGE_PAGE = 0x8c; // The update interface's
const MODEL = "KCZKV08K";
const MODEL_AT = 0x208; // In the image's header
const LARGEST = 0x59000; // The part of flash an image is kept aside in
const TO_PAD = 0xb2; // HID report ids
const FROM_PAD = 0xb1;
const REPORT = 32; // Without its id
const PIECE = 16;
const TRIES = 4;
const MODEL_INFO = 0x60;
const BUILT = 0x6f;
const START = 0x63;
const SEND = 0x64;
const VERIFY = 0x65;
const SWITCH = 0x66;
const BRICK_VERSION = 0xb0; // Brick's own, which other firmware does not answer
const BRICK_MARK = "Brick firmware "; // Before the version in an image

/** A problem to tell the user in its own words. */
class Problem extends Error {}

const CRC_TABLE = Uint32Array.from({ length: 256 }, (_, n) => {
  for (let bit = 0; bit < 8; bit++) n = n & 1 ? (n >>> 1) ^ 0xedb88320 : n >>> 1;
  return n;
});

/** The pad's CRC-32, which is the usual one without the last inversion. */
function crc(data, value = 0xffffffff) {
  for (const byte of data) value = CRC_TABLE[(value ^ byte) & 0xff] ^ (value >>> 8);
  return value >>> 0;
}

/** A number as 4 bytes, the low one first. */
const bytes32 = (n) => [n & 0xff, (n >>> 8) & 0xff, (n >>> 16) & 0xff, n >>> 24];

/** The text in `data` from `at` up to a 0 or `length` bytes. */
function text(data, at = 0, length = data.length) {
  const part = data.subarray(at, at + length);
  const end = part.indexOf(0);
  return String.fromCharCode(...(end < 0 ? part : part.subarray(0, end)));
}

/** What the version build.sh gives Brick's firmware says. */
function describe(version) {
  if (!version) return "Not Brick’s, or from before it had a version";
  return `Brick ${version.replace(/\*$/, "")}${version.endsWith("*") ? ", with uncommitted changes" : ""}`;
}

/** Checks an image is for this pad, and says what it is. */
function readImage(data) {
  if (text(data, MODEL_AT, MODEL.length) !== MODEL) {
    throw new Problem("That file isn’t firmware for the V0 Ultra 8K.");
  }
  if (data.length > LARGEST) throw new Problem("That file is too large for the pad.");
  const mark = new TextDecoder("latin1").decode(data).indexOf(BRICK_MARK);
  return describe(mark < 0 ? "" : text(data, mark + BRICK_MARK.length, 40));
}

/** The update interface of a pad on a USB cable. */
class Pad {
  constructor(device) {
    this.device = device;
    this.number = 0;
    this.replies = [];
    this.heard = null;
    device.addEventListener("inputreport", ({ reportId, data }) => {
      if (reportId !== FROM_PAD) return;
      this.replies.push(new Uint8Array(data.buffer, data.byteOffset, data.byteLength));
      this.heard?.();
    });
  }

  async write(command, data) {
    this.number = (this.number % 255) + 1;
    const body = [command, ...data];
    const length = body.length + 2;
    const sum = body.reduce((a, b) => a + b, 0);
    this.packet = new Uint8Array(REPORT);
    this.packet.set([0xaa, 0x56, length, length ^ 0xff, this.number, ...body, sum & 0xff, (sum >> 8) & 0xff]);
    await this.device.sendReport(TO_PAD, this.packet);
  }

  /** The next reply, or null if none comes in `wait` ms. */
  async read(wait) {
    if (!this.replies.length && wait > 0) {
      await new Promise((resolve) => {
        const timer = setTimeout(resolve, wait);
        this.heard = () => {
          clearTimeout(timer);
          resolve();
        };
      });
      this.heard = null;
    }
    return this.replies.shift() ?? null;
  }

  /** Sends a command and returns what the pad replies, or null when it does
   *  not answer one that is optional. */
  async ask(command, data = [], { wait = 1000, optional = false } = {}) {
    await this.write(command, data);
    for (let attempt = 0; attempt < TRIES; attempt++) {
      // The pad knows a packet it has had by its number.
      if (attempt) await this.device.sendReport(TO_PAD, this.packet);
      const until = performance.now() + wait;
      let reply;
      while ((reply = await this.read(until - performance.now()))) {
        if (reply[6] !== this.number || reply[7] !== command) continue;
        if (reply[8]) throw new Problem("The pad refused the firmware. It still runs what it ran.");
        // Without the reply's header and sum.
        return reply.subarray(9, 9 + reply[2] - 6);
      }
    }
    if (optional) return null;
    throw new Problem("The pad stopped answering. It still runs what it ran. Plug it in again and retry.");
  }

  /** What the pad runs. */
  async info() {
    const model = text(await this.ask(MODEL_INFO), 0, 10);
    if (model !== MODEL) throw new Problem(`This is a ${model}, not a V0 Ultra 8K.`);
    const built = text(await this.ask(BUILT));
    // Older firmware ignores the command, so it is not waited for as long.
    const version = await this.ask(BRICK_VERSION, [], { wait: 300, optional: true });
    return `${describe(version && text(version))}, built ${built}`;
  }

  async flash(data, progress) {
    await this.ask(START, [0]);
    let running = 0xffffffff;
    for (let at = 0; at < data.length; at += PIECE) {
      const piece = data.subarray(at, at + PIECE);
      running = crc(piece, running);
      const reply = await this.ask(SEND, piece);
      if (bytes32(running).some((byte, i) => reply[i + 1] !== byte)) {
        throw new Problem("The pad received something else. It still runs what it ran.");
      }
      progress((at + piece.length) / data.length);
    }
    const [damaged] = await this.ask(VERIFY, [...bytes32(running), ...bytes32(running)], { wait: 5000 });
    if (damaged) throw new Problem("The pad found the firmware damaged. It still runs what it ran.");
    // It may restart before the computer hears that it was told to.
    await this.write(SWITCH, []).catch(() => {});
  }
}

const isPad = (device) =>
  device.vendorId === VENDOR && device.productId === PRODUCT &&
  device.collections.some((c) => c.usagePage === USAGE_PAGE);

export function startFlasher() {
  const flasher = document.querySelector("[data-flasher]");
  if (!flasher) return;
  const find = (name) => flasher.querySelector(`[data-${name}]`);
  if (!("hid" in navigator)) {
    find("unsupported").hidden = false;
    return;
  }
  const [connect, flash, choose] = ["connect", "flash", "choose"].map(find);
  const [runs, sends, bar, status] = ["runs", "sends", "bar", "status"].map(find);
  const { image: published, integrity } = flasher.dataset;
  let pad = null;
  let image = null;
  let busy = false;

  const say = (message, problem = false) => {
    status.textContent = message;
    status.classList.toggle("problem", problem);
  };
  const update = () => {
    connect.disabled = busy;
    choose.disabled = busy;
    flash.disabled = busy || !pad || !image;
  };
  /** Runs one thing at a time, and says what went wrong with it. */
  const run = async (work) => {
    if (busy) return;
    busy = true;
    update();
    try {
      await work();
    } catch (error) {
      if (!(error instanceof Problem)) console.error(error);
      say(error instanceof Problem ? error.message
        : "Lost the pad. Plug it in with its cable and connect it again.", true);
    }
    busy = false;
    bar.hidden = true;
    update();
  };

  const open = async (device) => {
    pad = null;
    runs.textContent = "Not connected";
    try {
      if (!device.opened) await device.open();
    } catch {
      throw new Problem(/Linux/.test(navigator.userAgent)
        ? "The browser can’t open the pad. Add the rule below, plug the pad in again, and retry."
        : "The browser can’t open the pad. Close the Keychron Launcher and retry.");
    }
    const found = new Pad(device);
    runs.textContent = await found.info();
    pad = found;
  };

  connect.addEventListener("click", () => run(async () => {
    say("");
    const devices = await navigator.hid.requestDevice({
      filters: [{ vendorId: VENDOR, productId: PRODUCT, usagePage: USAGE_PAGE }],
    });
    const device = devices.find(isPad);
    if (!device) {
      say("No pad picked. If yours isn’t listed, plug it in with its cable and set its switch to the cable.");
      return;
    }
    await open(device);
    say(image ? "Ready to flash." : "Now choose the firmware.");
  }));

  const load = (data) => {
    image = null;
    sends.textContent = "None";
    sends.textContent = readImage(data);
    image = data;
  };

  choose.addEventListener("change", () => run(async () => {
    const [file] = choose.files;
    if (!file) return;
    load(new Uint8Array(await file.arrayBuffer()));
    say(pad ? "Ready to flash." : "Now connect the pad.");
  }));

  flash.addEventListener("click", () => run(async () => {
    say("Sending the firmware. Leave the cable in and this page open.");
    bar.value = 0;
    bar.hidden = false;
    const flashing = pad;
    await flashing.flash(image, (part) => (bar.value = part));
    pad = null;
    runs.textContent = "Restarting";
    say("The pad checked the firmware and is starting it. Leave the cable in until its lights return.");
  }));

  navigator.hid.addEventListener("disconnect", ({ device }) => {
    if (device !== pad?.device) return;
    pad = null;
    runs.textContent = "Not connected";
    update();
  });
  // Once it has restarted, unless the browser wants the pad picked again.
  navigator.hid.addEventListener("connect", ({ device }) => {
    if (!isPad(device)) return;
    run(async () => {
      await open(device);
      say("The pad is connected.");
    });
  });
  window.addEventListener("beforeunload", (event) => {
    if (busy && !bar.hidden) event.preventDefault();
  });

  find("tool").hidden = false;
  update();
  if (published) {
    run(async () => {
      const reply = await fetch(published, { integrity }).catch(() => null);
      if (!reply?.ok) throw new Problem("The firmware didn’t download. Reload the page, or choose a file.");
      load(new Uint8Array(await reply.arrayBuffer()));
    });
  }
}
