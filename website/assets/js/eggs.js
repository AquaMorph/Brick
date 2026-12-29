// The scenes that play around the home page's Buddy on holidays (B21), in
// place of its hop trail. docs/website.md lists them, and `?egg=halloween`
// shows one on any day. Only the scenery is new: Buddy is drawn and moves as
// in its acts (buddy.js), and starts and ends as the logo (docs/branding.md).

import { ACTS, clamp, line, oval, paintEyes, paintOver, path, rotated } from "./buddy.js";

// A scene's own numbers: its size, the room above it, the ground, and where
// the left of Buddy stands and how much smaller than the logo it is.
const [WIDTH, HEIGHT, ABOVE, GROUND, BUDDY, SCALE] = [330, 136, 14, 126, 232, 0.44];
const TAU = 2 * Math.PI;
const BRICK = "#962a1e";
const GOLD = "#e9b63e";
const ORANGE = "#ed962f";
const RED = "#e34432";
const BLUE = "#5b78cf";
const GLOW = "#ffe08a";

const LIGHT = { ink: "#0e0e0e", muted: "#5d5650", accent: "#962a1e", snow: "#b9cad6", paper: "#faf8f6", film: "#0e0e0e", frame: "#2b2b2b", drum: "#efe9e3", inside: "#cfc6bd", slit: "#8f857c", twig: "#7a5534", hat: "#22282c" };
const DARK = { ink: "#dedede", muted: "#9c9692", accent: "#d9604f", snow: "#e6edf2", paper: "#0e0e0e", film: "#2a2a2a", frame: "#161616", drum: "#262626", inside: "#0a0a0a", slit: "#0a0a0a", twig: "#a4794f", hat: "#4a4a4a" };

/** A number from 0 to 1 that is always the same for `i`. */
const scattered = (i) => {
  const x = Math.sin(i * 127.1 + 3.7) * 43758.5453;
  return x - Math.floor(x);
};
function shape(g, points, color) {
  path(g, points, true);
  g.fillStyle = color;
  g.fill();
}
function disc(g, x, y, across, color, down = across) {
  g.fillStyle = color;
  oval(g, x, y, across, down);
}
function stroke(g, points, width, color) {
  g.strokeStyle = color;
  line(g, points, width);
}
function dotted(g, points, color) {
  g.save();
  g.setLineDash([4, 7]);
  stroke(g, points, 2.4, color);
  g.restore();
}
function write(g, words, x, y, size, color) {
  g.font = `500 ${size}px Fredoka`;
  g.textAlign = "center";
  g.fillStyle = color;
  g.fillText(words, x, y);
}
/** Paints in the logo's own numbers, where Buddy stands. */
function atBuddy(g, paint) {
  g.save();
  g.translate(BUDDY - 38 * SCALE, GROUND - 228 * SCALE);
  g.scale(SCALE, SCALE);
  paint();
  g.restore();
}

/** Buddy's pose at drawing `n` of a hop `height` high, which takes `length`
    drawings from drawing `start`. */
function hop(n, start, length, height) {
  const t = (n - start) / length;
  if (t <= -0.15 || t >= 1.15) return {};
  if (t <= 0 || t >= 1) return { stretch: -0.08 };
  return { y: 4 * height * t * (1 - t), stretch: 0.05, eyes: t > 0.3 && t < 0.8 ? "Dots" : "Arcs", face: [0, -4] };
}
/** An act of a scene's own, from the pose at each drawing. */
const poses = (length, pose) => ({ prop: "Nothing", drawings: Array.from({ length }, (_, n) => pose(n)) });

/** The three hops of the page's own trail. */
const TRAIL = [[4, 50, 41], [50, 124, 78], [124, 224, 100]].flatMap(([from, to, height]) =>
  Array.from({ length: 21 }, (_, i) => {
    const t = i / 20;
    return [from + (to - from) * t, GROUND - 1 - 4 * height * t * (1 - t)];
  }),
);

/** New Year's Day's year, and the coming one when shown before it. */
const newYear = (today) => today.getFullYear() + (today.getMonth() > 5 ? 1 : 0);

const COUNTED = 38;
const newyearHop = poses(92, (n) => hop(n, 58, 9, 34));
const newyear = {
  on: (month, day) => month === 1 && day === 1,
  label: "Play the New Year scene again",
  length: 92,
  still: 54,
  buddy: (n) => (n < ACTS.FilmLeader.drawings.length ? [ACTS.FilmLeader, n] : [newyearHop, n]),
  scenery(g, n, colors, today) {
    if (n < COUNTED) {
      dotted(g, TRAIL, colors.accent);
      return;
    }
    const fireworks = [[46, 40, RED, 0], [176, 36, GOLD, 5], [112, 28, BLUE, 10], [52, 46, GOLD, 20], [170, 42, RED, 26], [112, 30, colors.ink, 31]];
    fireworks.forEach(([x, y, color, start], i) => {
      const age = n - COUNTED - start;
      if (age < 0 || age > 13) return;
      g.save();
      g.globalAlpha = Math.min(1, (14 - age) / 6);
      g.fillStyle = color;
      const reach = 32 * (1 - 0.78 ** (age + 1));
      for (let ray = 0; ray < 12; ray++) {
        const [dx, dy] = rotated(ray % 2 ? reach * 0.68 : reach, 0, ray * 30 + i * 11);
        if (age < 6) stroke(g, [[x + dx * 0.55, y + dy * 0.55], [x + dx, y + dy]], 2.4, color);
        else oval(g, x + dx, y + dy + (age - 6) * 0.9, 1.7);
      }
      g.restore();
    });
    [...String(newYear(today))].forEach((digit, i) => {
      const age = n - COUNTED - 3 * i;
      if (age >= 0) write(g, digit, 64 + i * 31, GROUND - 6 - ([14, 6, 0, 3][age] ?? 0), 50, colors.accent);
    });
  },
};

const HEART = Array.from({ length: 61 }, (_, i) => {
  const a = (i / 60) * TAU;
  return [50.4 * Math.sin(a) ** 3, -3.15 * (13 * Math.cos(a) - 5 * Math.cos(2 * a) - 2 * Math.cos(3 * a) - Math.cos(4 * a))];
});
const SMITTEN = 24;
const resting = poses(1, () => ({}));
const valentine = {
  on: (month, day) => month === 2 && day === 14,
  label: "Play the Valentine's Day scene again",
  length: 66,
  still: 65,
  buddy: (n) => (n >= SMITTEN && n - SMITTEN < ACTS.Smitten.drawings.length ? [ACTS.Smitten, n - SMITTEN] : [resting, 0]),
  scenery(g, n, colors) {
    const heart = HEART.map(([x, y]) => [112 + x, 66 + y]);
    if (n >= 26) {
      const beat = n < 54 ? [0.86, 0.95, 0.9, 0.86, 0.92, 0.88][(n >> 1) % 6] : 0.88;
      shape(g, HEART.map(([x, y]) => [112 + x * beat, 66 + y * beat]), colors.accent);
    }
    const drawn = Math.min(60, n * 3);
    dotted(g, heart.slice(0, drawn + 1), colors.accent);
    if (n < 21) disc(g, ...heart[drawn], 4, colors.accent);
  },
};

const leapdayAct = poses(70, (n) => {
  if (n >= 16 && n < 26) return { eyes: "Dots", face: [-10, -8] };
  return n >= 26 ? hop(n, 28, 10, 44) : {};
});
const leapday = {
  on: (month, day) => month === 2 && day === 29,
  label: "Play the leap day scene again",
  length: 70,
  still: 69,
  buddy: (n) => [leapdayAct, n],
  scenery(g, n, colors) {
    const [left, top, wide] = [20, 66, 46];
    const frame = (x, y, day, extra) => {
      g.fillStyle = extra ? BRICK : colors.film;
      g.fillRect(x, y, wide - 2, 54);
      g.fillStyle = extra ? "#fff" : colors.paper;
      for (let i = 0; i < 5; i++) {
        g.fillRect(x + 4 + i * 8.4, y + 3, 4, 4);
        g.fillRect(x + 4 + i * 8.4, y + 47, 4, 4);
      }
      g.fillStyle = extra ? "#7a2016" : colors.frame;
      g.fillRect(x + 3, y + 10, wide - 8, 34);
      write(g, day, x + wide / 2 - 1, y + 35, 22, "#fff");
    };
    frame(left, top, "27");
    frame(left + wide, top, "28");
    frame(left + wide * (2 + clamp((n - 22) / 4, 0, 1)), top, "1");
    if (n >= 16) frame(left + 2 * wide, top - [60, 44, 26, 10, -3, 0][clamp(n - 21, 0, 5)], "29", true);
    if (n >= 26) write(g, "FEB", left + 2.5 * wide - 1, top - 10, 13, colors.accent);
  },
};

// A zoetrope as it works: it turns by one of its drawings at each drawing
// shown, so they hop in place, and Buddy with them.
const SLITS = 12;
const LOCKED = 24;
const turned = (n) => (n < 12 ? n / 6 : n < LOCKED ? 2 + (n - 12) / 3 : 6 + n - LOCKED);
const animationAct = poses(97, (n) => {
  if (n < 30) return n > 4 ? { eyes: "Dots", face: [-9, 0] } : {};
  if (n >= 90) return {};
  const t = (turned(n) % SLITS) / SLITS;
  return { y: 200 * t * (1 - t), stretch: t === 0 ? -0.07 : 0.04 };
});
const animation = {
  on: (month, day) => month === 10 && day === 28,
  label: "Spin the zoetrope again",
  length: 97,
  still: 62,
  buddy: (n) => [animationAct, n],
  scenery(g, n, colors) {
    const [middle, top, across, deep, tall] = [112, 40, 84, 15, 54];
    stroke(g, [[middle, GROUND - 14], [middle, GROUND - 4]], 7, colors.ink);
    stroke(g, [[middle - 26, GROUND - 3], [middle + 26, GROUND - 3]], 6, colors.ink);
    const drum = () => {
      g.beginPath();
      g.moveTo(middle - across, top);
      g.lineTo(middle - across, top + tall);
      g.ellipse(middle, top + tall, across, deep, 0, Math.PI, 0, true);
      g.lineTo(middle + across, top);
    };
    const rim = () => {
      g.beginPath();
      g.ellipse(middle, top, across, deep, 0, 0, TAU);
    };
    g.fillStyle = colors.drum;
    drum();
    g.fill();
    g.fillStyle = colors.inside;
    rim();
    g.fill();
    for (let i = 0; i < SLITS; i++) {
      const angle = ((i - turned(n)) / SLITS) * TAU;
      const near = Math.cos(angle);
      if (near < 0.12) continue;
      const [x, y] = [middle + across * Math.sin(angle), top + deep * near];
      g.fillStyle = colors.slit;
      g.fillRect(x - 2 * near, y + 3, 4 * near, 9);
      const t = i / SLITS;
      g.save();
      g.translate(x, y + tall - 6 - 52 * t * (1 - t));
      g.scale(near, 1);
      g.globalAlpha = 0.35 + 0.65 * near;
      g.strokeStyle = g.fillStyle = colors.ink;
      g.lineWidth = 2;
      g.beginPath();
      g.arc(0, -11, 4, Math.PI, 0);
      g.stroke();
      g.fillRect(-6, -1, 4, 3);
      g.fillRect(2, -1, 4, 3);
      g.fillStyle = BRICK;
      g.beginPath();
      g.roundRect(-8, -11, 16, 10, 2);
      g.fill();
      g.restore();
    }
    g.strokeStyle = colors.ink;
    g.lineWidth = 2;
    rim();
    g.stroke();
    drum();
    g.stroke();
  },
};

const [LIT, CARVED_UNTIL] = [24, 78];
const halloweenAct = poses(84, (n) => (n < CARVED_UNTIL ? { screen: "Carved" } : {}));
/** The lights flicker as they come on. */
const lit = (n) => n >= LIT && ![25, 27, 28].includes(n);
const halloween = {
  on: (month, day) => month === 10 && day === 31,
  label: "Turn the lights out again",
  night: true,
  length: 84,
  still: 52,
  buddy: (n) => (lit(n) ? [halloweenAct, n] : null),
  scenery(g, n, colors) {
    if (!lit(n)) {
      if (n <= 5 || [11, 12, 17].includes(n) || n >= LIT) return;
      atBuddy(g, () => {
        g.fillStyle = colors.ink;
        paintEyes(g, { eyes: "Dots", face: [n < 15 ? 0 : n < 20 ? -12 : 6, 0] });
      });
      return;
    }
    disc(g, 52, 34, 17, "#e8dfc4");
    disc(g, 46, 30, 3.5, "#d3c8a8");
    disc(g, 57, 40, 2.5, "#d3c8a8");
    const pumpkin = (points) => points.map(([x, y]) => [138 + x, GROUND - 18 + y]);
    stroke(g, pumpkin([[0, -15], [4, -24]]), 5, "#5d8a4e");
    for (const side of [-13, 13]) disc(g, 138 + side, GROUND - 18, 12, "#c9741c", 18);
    disc(g, 138, GROUND - 18, 15, ORANGE, 18);
    const candle = n % 3 ? GLOW : "#ffd05c";
    shape(g, pumpkin([[-13, -3], [-8, -11], [-3, -3]]), candle);
    shape(g, pumpkin([[3, -3], [8, -11], [13, -3]]), candle);
    shape(g, pumpkin([[-14, 3], [-7, 6], [-3, 3], [3, 6], [7, 3], [14, 3], [7, 12], [-7, 12]]), candle);
    // Bats fly along the hop trail.
    for (const [late, size] of [[0, 1], [9, 0.7], [15, 0.85]]) {
      const place = TRAIL[Math.round((n - 28 - late) * 1.25)];
      if (!place) continue;
      const flap = (n - late) % 4 < 2 ? -6 : 5;
      const right = [[3, -7], [4, -2], [12, flap - 3], [20, flap], [14, flap + 3], [10, flap + 7], [5, 4]];
      const left = right.map(([x, y]) => [-x, y]).reverse();
      const bat = [[0, -3], ...right, [0, 8], ...left];
      shape(g, bat.map(([x, y]) => [place[0] + x * size, place[1] * 0.7 + 4 + y * size]), "#8d78b8");
    }
  },
};

// The snow stays on Buddy's lid until a click shakes it off, and then
// settles again.
const [SHAKE, SETTLE] = [78, 108];
const snowAct = poses(SETTLE + SHAKE, (n) => {
  if (n >= SHAKE && n < 86) return { x: n % 2 ? 5 : -5, eyes: "Tight" };
  return n >= 86 && n < SETTLE ? hop(n, 88, 8, 28) : {};
});
const snow = {
  on: (month) => month === 12,
  label: "Shake the snow off Buddy",
  length: SHAKE,
  still: SHAKE - 1,
  again: [SHAKE, SETTLE + SHAKE],
  staysOn: true,
  buddy: (n) => [snowAct, n],
  scenery(g, n, colors) {
    for (let i = 0; i < 34; i++) {
      const size = 1 + scattered(i) * 1.4;
      const fallen = (n / SETTLE) * Math.ceil(size * 1.4);
      const x = scattered(i + 33) * WIDTH + 5 * Math.sin((n >> 1) * 0.2 + i);
      disc(g, (x + WIDTH) % WIDTH, ((scattered(i + 99) + fallen) % 1) * GROUND, size, colors.snow);
    }
    const drift = Array.from({ length: 33 }, (_, i) => [4 + i * 10.06, GROUND - 2.5 - 2 * Math.sin(i * 0.8) - 1.4 * Math.sin(i * 0.33)]);
    shape(g, [[4, GROUND + 3], ...drift, [WIDTH - 4, GROUND + 3]], colors.snow);

    const x = 112;
    const ball = (start, up, radius) => {
      if (n < start) return;
      const r = radius * ([0.7, 0.7, 1.12, 1.12][n - start] ?? 1);
      disc(g, x, GROUND - up, r, colors.snow);
      g.save();
      g.globalAlpha = 0.18;
      g.strokeStyle = "#4c6373";
      g.lineWidth = 2;
      g.beginPath();
      g.arc(x, GROUND - up, r - 1.5, 0.1, 1.7);
      g.stroke();
      g.restore();
    };
    ball(10, 22, 24);
    ball(22, 55, 17);
    ball(34, 81, 12);
    if (n >= 44) for (const side of [-4, 4]) disc(g, x + side, GROUND - 84, 1.7, LIGHT.hat);
    if (n >= 48) shape(g, [[x - 1, GROUND - 81], [x + 15, GROUND - 78], [x - 1, GROUND - 77]], ORANGE);
    if (n >= 52) {
      const waving = n >= 62 && n < 82 && n % 4 < 2;
      stroke(g, [[x - 14, GROUND - 58], [x - 33, GROUND - 70], [x - 39, GROUND - 68]], 2.6, colors.twig);
      stroke(g, [[x + 14, GROUND - 58], [x + 33, GROUND - (waving ? 80 : 68)]], 2.6, colors.twig);
    }
    if (n >= 56) {
      g.fillStyle = BRICK;
      g.fillRect(x - 14, GROUND - 71, 28, 6);
      g.fillRect(x + 5, GROUND - 70, 6, 17);
    }
    if (n >= 60) {
      const brim = GROUND - 90 - ([10, 3][n - 60] ?? 0);
      g.fillStyle = colors.hat;
      g.fillRect(x - 15, brim, 30, 3.5);
      g.fillRect(x - 9, brim - 14, 18, 14);
      g.fillStyle = BRICK;
      g.fillRect(x - 9, brim - 4.5, 18, 4);
    }
  },
  /** The snow on the lid, in front of Buddy. */
  front(g, n, colors) {
    const settling = n < SETTLE ? n : n - SETTLE;
    const deep = clamp(settling / 70, 0, 1) * 13;
    if (deep <= 1) return;
    atBuddy(g, () => {
      g.fillStyle = g.strokeStyle = colors.snow;
      if (n < 83 || n >= SETTLE) {
        g.translate(snowAct.drawings[n].x ?? 0, 0);
        path(g, [[48, 99], [78, 79], [112, 79 - deep * 0.8], [150, 79 - deep], [196, 79 - deep * 0.8], [228, 78], [196, 100], [170, 103], [140, 99], [100, 104], [72, 100]], true);
        g.lineWidth = 5 + deep * 0.5;
        g.fill();
        g.stroke();
        return;
      }
      const age = n - 82;
      for (let i = 0; i < 14; i++) {
        const from = 60 + i * 12.5;
        oval(g, from + (from - 140) * age * 0.09, 88 - 14 * age * (0.4 + scattered(i)) + age * age * 2.3, Math.max(0, 8 - age * 0.3));
      }
    });
  },
};

const EGGS = { newyear, valentine, leapday, animation, halloween, snow };

/** The scene for `today`, or the one the address asks for. */
function pick(today) {
  const asked = new URLSearchParams(window.location.search).get("egg");
  if (Object.hasOwn(EGGS, asked ?? "")) return EGGS[asked];
  return Object.values(EGGS).find((egg) => egg.on(today.getMonth() + 1, today.getDate()));
}

/** Puts today's scene around the home page's Buddy, if there is one, a
    drawing every `drawing` milliseconds. Returns whether there is. */
export function startEgg(drawing, still) {
  const stage = document.querySelector(".hero-buddy");
  const today = new Date();
  const egg = stage && pick(today);
  if (!egg) return false;
  const buddy = stage.querySelector("[data-buddy]");
  const trail = stage.querySelector(".hop-trail");
  const canvas = document.createElement("canvas");
  canvas.className = "egg";
  canvas.setAttribute("aria-hidden", "true");
  stage.prepend(canvas);
  stage.classList.add("has-egg");
  trail.setAttribute("aria-label", egg.label);
  if (egg.staysOn) buddy.setAttribute("aria-label", egg.label);
  if (egg.night) {
    stage.closest(".hero").classList.add("night");
    // The logo for dark backgrounds.
    buddy.querySelectorAll("source").forEach((source) => (source.media = "all"));
  }

  const g = canvas.getContext("2d");
  const dark = window.matchMedia("(prefers-color-scheme: dark)");
  let shown = 0;
  // Whether the scene draws Buddy, rather than the page's own standing in it.
  let acting = false;
  let timer;

  const paint = () => {
    // Buddy in the scene stands exactly on the page's own.
    const unit = buddy.offsetWidth / 200 / SCALE;
    if (!unit) return;
    const scale = unit * Math.min(3, window.devicePixelRatio || 1);
    // Setting the size clears it.
    canvas.width = Math.ceil(WIDTH * scale);
    canvas.height = Math.ceil((HEIGHT + ABOVE) * scale);
    canvas.style.cssText = `left: ${buddy.offsetLeft - BUDDY * unit}px; top: ${buddy.offsetTop + buddy.offsetHeight - (GROUND + ABOVE) * unit}px; width: ${(canvas.width / scale) * unit}px; height: ${(canvas.height / scale) * unit}px`;
    g.setTransform(scale, 0, 0, scale, 0, ABOVE * scale);
    g.lineCap = g.lineJoin = "round";
    const colors = egg.night || dark.matches ? DARK : LIGHT;
    egg.scenery(g, shown, colors, today);
    const act = acting && egg.buddy(shown);
    if (act) atBuddy(g, () => paintOver(g, ...act, colors.ink));
    if (acting) egg.front?.(g, shown, colors);
  };
  const take = () => {
    acting = true;
    buddy.dataset.busy = "1";
    buddy.classList.add("acting");
  };
  const land = () => {
    if (!egg.staysOn) {
      acting = false;
      buddy.classList.remove("acting");
      delete buddy.dataset.busy;
      buddy.dispatchEvent(new Event("landed"));
    }
    paint();
  };
  const play = (from, to) => {
    // Not over another act of Buddy's, nor over itself.
    if (timer || (!acting && buddy.dataset.busy)) return;
    take();
    shown = from;
    paint();
    timer = setInterval(() => {
      if (shown + 1 < to) {
        shown++;
        paint();
        return;
      }
      clearInterval(timer);
      timer = null;
      land();
    }, drawing);
  };

  const again = () => play(...(egg.again ?? [0, egg.length]));
  trail.addEventListener("click", again);
  if (egg.staysOn) buddy.addEventListener("click", again);
  new ResizeObserver(paint).observe(buddy);
  dark.addEventListener("change", paint);

  if (still) {
    shown = egg.still;
    if (egg.staysOn) take();
    paint();
  } else {
    // The first drawing waits for the scene to come into view.
    take();
    paint();
    const seen = new IntersectionObserver((entries) => {
      if (!entries.some((e) => e.isIntersecting)) return;
      seen.disconnect();
      setTimeout(() => play(0, egg.length), 350);
    });
    seen.observe(buddy);
  }
  // The scenes write in the headline's typeface.
  document.fonts.load("500 40px Fredoka").then(paint, () => {});
  return true;
}
