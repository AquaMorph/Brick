// The scenes that play around the home page's Buddy on holidays (B21), in
// place of its hop trail. docs/website.md lists them, and `?egg=halloween`
// shows one on any day. Each opens once and then goes on for as long as it is
// in view. Only the scenery is new: Buddy is drawn and moves as in its acts
// (buddy.js), and starts and ends each as the logo (docs/branding.md).

import { ACTS, clamp, line, moved, oval, paintEyes, paintOver, path, rotated } from "./buddy.js";

// A scene's own numbers: its height, the room above it, the ground, and where
// the left of Buddy stands and how much smaller than the logo it is. A scene
// is as wide as the program's window below it, whose edges it is told: the
// left one is below 0, by more the wider the window.
const [HEIGHT, ABOVE, GROUND, BUDDY, SCALE] = [136, 14, 126, 232, 0.44];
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
/** A dotted trail whose dots walk along it, drawing by drawing. */
function dotted(g, points, color, n) {
  g.save();
  g.setLineDash([4, 7]);
  g.lineDashOffset = -n;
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

/** Buddy standing as the logo, between its acts. */
const resting = poses(1, () => ({}));
/** A look at something, `length` drawings long, with a blink in it. */
const glance = (length, face) =>
  poses(length, (n) => (n < 1 || n > length - 2 ? {} : { eyes: n === length >> 1 ? "Arcs" : "Dots", face }));
/** One hop, `height` high. */
const leap = (height) => poses(14, (n) => hop(n, 2, 9, height));
/** What Buddy does at drawing `n` as the scene goes on: from drawing `start`,
    each act of `beats` at its drawing, over again every `period` drawings. */
function routine(n, start, period, beats) {
  const at = n < start ? -1 : (n - start) % period;
  const beat = beats.find(([from, act]) => at >= from && at < from + act.drawings.length);
  return beat ? [beat[1], at - beat[0]] : [resting, 0];
}
/** Which of the things that start every `every` drawings from drawing `start`,
    and last `length`, are there at drawing `n`, each with its age. */
function under(n, start, every, length) {
  const there = [];
  for (let i = Math.max(0, Math.floor((n - start - length) / every) + 1); start + i * every <= n; i++) {
    there.push([i, n - start - i * every]);
  }
  return there;
}
/** How high something is at drawing `n` that jumps `height` high for eight
    drawings, every `period` drawings from drawing `start`. */
function jump(n, start, period, height) {
  const t = n < start ? 1 : ((n - start) % period) / 8;
  return t < 1 ? 4 * height * t * (1 - t) : 0;
}

/** The three hops of the page's own trail, after as many more as it takes to
    come from the window's `left` edge. */
function trail(left) {
  const hops = [[4, 50, 41], [50, 124, 78], [124, 224, 100]];
  const more = Math.max(1, Math.round((4 - left) / 80));
  const wide = (4 - left) / more;
  for (let i = 0; i < more; i++) hops.unshift([4 - (i + 1) * wide, 4 - i * wide, 24]);
  return hops.flatMap(([from, to, height]) =>
    Array.from({ length: 21 }, (_, i) => {
      const t = i / 20;
      return [from + (to - from) * t, GROUND - 1 - 4 * height * t * (1 - t)];
    }),
  );
}
/** How strongly something at `x` shows. The scene is at its fullest beside
    Buddy, and gets quieter toward the window's `left` edge. */
const strength = (x, left) => (x < 0 ? 1 - 0.7 * Math.min(1, x / left) : 1);

/** New Year's Day's year, and the coming one when shown before it. */
const newYear = (today) => today.getFullYear() + (today.getMonth() > 5 ? 1 : 0);

const COUNTED = 38;
const NEWYEAR = [[6, glance(24, [-9, -9])], [38, leap(34)], [62, ACTS.Giggle], [98, glance(18, [-10, -7])], [122, leap(22)], [136, leap(38)]];
const newyear = {
  on: (month, day) => month === 1 && day === 1,
  label: "Play the New Year scene again",
  length: 92,
  still: 54,
  buddy: (n) => (n < ACTS.FilmLeader.drawings.length ? [ACTS.FilmLeader, n] : routine(n, 50, 160, NEWYEAR)),
  scenery(g, n, colors, { left }, today) {
    if (n < COUNTED) {
      dotted(g, trail(left), colors.accent, n);
      return;
    }
    for (const [i, since] of under(n, COUNTED, 7, 19)) {
      // One in four goes off small, and far from Buddy.
      const far = i % 4 === 2;
      const [x, y] = [far ? left * (0.2 + 0.7 * scattered(i)) : 34 + scattered(i) * 152, (far ? 50 : 24) + scattered(i + 50) * 24];
      const strong = strength(x, left);
      const color = [RED, GOLD, BLUE, colors.ink][i % 4];
      // A rocket climbs for five drawings, and then bursts.
      const age = since - 5;
      if (age < 0) {
        const up = GROUND - (GROUND - y) * (1 - (age / 5) ** 2);
        g.save();
        g.globalAlpha = strong;
        stroke(g, [[x, Math.min(GROUND - 2, up + 9)], [x, up - 2]], 2.4, color);
        g.restore();
        continue;
      }
      g.save();
      g.globalAlpha = strong * Math.min(1, (14 - age) / 6);
      g.fillStyle = color;
      const reach = (far ? 18 : 32) * (1 - 0.78 ** (age + 1));
      for (let ray = 0; ray < 12; ray++) {
        const [dx, dy] = rotated(ray % 2 ? reach * 0.68 : reach, 0, ray * 30 + i * 11);
        if (age < 6) stroke(g, [[x + dx * 0.55, y + dy * 0.55], [x + dx, y + dy]], 2.4, color);
        else oval(g, x + dx, y + dy + (age - 6) * 0.9, 1.7);
      }
      g.restore();
    }
    [...String(newYear(today))].forEach((digit, i) => {
      const age = n - COUNTED - 3 * i;
      if (age >= 0) write(g, digit, 64 + i * 31, GROUND - 6 - ([14, 6, 0, 3][age] ?? jump(n, 92 + 3 * i, 60, 9)), 50, colors.accent);
    });
  },
};

const HEART = Array.from({ length: 61 }, (_, i) => {
  const a = (i / 60) * TAU;
  return [50.4 * Math.sin(a) ** 3, -3.15 * (13 * Math.cos(a) - 5 * Math.cos(2 * a) - 2 * Math.cos(3 * a) - Math.cos(4 * a))];
});
const SMITTEN = 24;
const VALENTINE = [[8, glance(22, [-10, -4])], [40, ACTS.Giggle], [76, ACTS.Smitten], [115, leap(26)]];
const valentine = {
  on: (month, day) => month === 2 && day === 14,
  label: "Play the Valentine's Day scene again",
  length: 66,
  still: 65,
  buddy: (n) => (n >= SMITTEN && n - SMITTEN < ACTS.Smitten.drawings.length ? [ACTS.Smitten, n - SMITTEN] : routine(n, SMITTEN + ACTS.Smitten.drawings.length, 136, VALENTINE)),
  scenery(g, n, colors, { left }) {
    const heart = HEART.map(([x, y]) => [112 + x, 66 + y]);
    // Small hearts rise from behind the big one, which goes on beating, and
    // now and then one does farther off.
    for (const [i, age] of under(n, 32, 8, 26)) {
      const size = 0.12 + 0.1 * scattered(i + 20);
      const from = i % 4 === 2 ? left * (0.15 + 0.75 * scattered(i)) : 112 + (scattered(i) - 0.5) * 100;
      const [hx, hy] = [from + 5 * Math.sin(age * 0.4 + i), (from < 0 ? 100 : 60) - age * 2.6];
      g.save();
      g.globalAlpha = strength(from, left) * Math.min(1, (26 - age) / 10);
      shape(g, HEART.map(([x, y]) => [hx + x * size, hy + y * size]), i % 3 ? colors.accent : RED);
      g.restore();
    }
    if (n >= 26) {
      const beat = [0.86, 0.95, 0.9, 0.86, 0.92, 0.88][(n >> 1) % 6];
      shape(g, HEART.map(([x, y]) => [112 + x * beat, 66 + y * beat]), colors.accent);
    }
    const drawn = Math.min(60, n * 3);
    dotted(g, heart.slice(0, drawn + 1), colors.accent, n < 21 ? 0 : n);
    if (n < 21) disc(g, ...heart[drawn], 4, colors.accent);
  },
};

const leapdayAct = poses(40, (n) => {
  if (n >= 16 && n < 26) return { eyes: "Dots", face: [-10, -8] };
  return n >= 26 ? hop(n, 28, 10, 44) : {};
});
// The strip plays on: its last frames jump in turn, and then Buddy does.
const PLAYS = 48;
const LEAPDAY = [[15, leap(36)], [33, ACTS.Blink], [48 + 15, leap(36)], [80, glance(15, [-10, 0])]];
const leapday = {
  on: (month, day) => month === 2 && day === 29,
  label: "Play the leap day scene again",
  length: 70,
  still: 69,
  buddy: (n) => (n < 48 ? [n < 40 ? leapdayAct : resting, n < 40 ? n : 0] : routine(n, 48, 2 * PLAYS, LEAPDAY)),
  scenery(g, n, colors, { left }) {
    // The extra frame is the third from `start`. The strip comes from the
    // window's edge, which cuts it off.
    const [start, top, wide] = [20, 66, 46];
    const first = Math.floor((left - start) / wide);
    // The playhead crosses the strip once for each hop of Buddy's, and gets
    // to Buddy as it leaps.
    const pace = PLAYS / (4 - first);
    const reaches = (i) => 48 + 16 - Math.round((4 - i) * pace);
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
    const up = (i) => top - (i >= 0 && i < 4 ? jump(n, reaches(i), PLAYS, i === 2 ? 15 : 9) : 0);
    g.save();
    g.beginPath();
    g.rect(left + 6, -ABOVE, BUDDY - left, HEIGHT + ABOVE);
    g.clip();
    // The rest of the strip is blank film, which fades into the distance.
    for (let i = first; i < 0; i++) {
      g.save();
      g.globalAlpha = 0.2 * strength(start + i * wide, left) ** 2;
      frame(start + i * wide, top, "");
      g.restore();
    }
    for (const i of [0, 1]) frame(start + i * wide, up(i), String(27 + i));
    const along = clamp((n - 22) / 4, 0, 1) - 1;
    frame(start + (3 + along) * wide, up(3), "1");
    if (n >= 16) frame(start + 2 * wide, up(2) - [60, 44, 26, 10, -3, 0][clamp(n - 21, 0, 5)], "29", true);
    if (n >= 26) write(g, "FEB", start + 2.5 * wide - 1, up(2) - 10, 13, colors.accent);
    // The playhead rides on the frame that plays.
    const played = first + ((n + PLAYS - 16) % PLAYS) / pace;
    const x = start + wide * played + 6;
    const y = up(Math.floor(played)) - 2;
    shape(g, [[x - 4, y - 6], [x + 4, y - 6], [x, y]], colors.accent);
    g.restore();
  },
};

// A zoetrope as it works: it turns by one of its drawings at each drawing
// shown, so they hop in place, and Buddy with them.
const SLITS = 12;
const LOCKED = 24;
const turned = (n) => (n < 12 ? n / 6 : n < LOCKED ? 2 + (n - 12) / 3 : 6 + n - LOCKED);
const animationWatch = poses(30, (n) => (n > 4 ? { eyes: "Dots", face: [-9, 0] } : {}));
const animationHop = poses(SLITS, (n) => {
  const t = n / SLITS;
  return { y: 200 * t * (1 - t), stretch: t === 0 ? -0.07 : 0.04 };
});
// Buddy hops for five turns, and catches its breath for three.
const ANIMATION = [...[0, 1, 2, 3, 4].map((turn) => [turn * SLITS, animationHop]), [66, ACTS.LookAround]];
/** One of the zoetrope's drawings, standing at 0, 0. */
function little(g, colors) {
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
}
/** How far one of them hops, and in how many drawings. */
const [STRIDE, STRIDES] = [58, 10];
const animation = {
  on: (month, day) => month === 10 && day === 28,
  label: "Spin the zoetrope again",
  length: 97,
  still: 95,
  buddy: (n) => (n < 30 ? [animationWatch, n] : routine(n, 30, 8 * SLITS, ANIMATION)),
  scenery(g, n, colors, { left }) {
    const [middle, top, across, deep, tall] = [112, 40, 84, 15, 54];
    // Now and then a drawing comes to life: it hops out from behind the drum,
    // and off along the window.
    const hops = (middle - 60 - left) / STRIDE;
    for (const [, age] of under(n, LOCKED, 43, Math.floor(hops * STRIDES))) {
      const t = (age % STRIDES) / STRIDES;
      g.save();
      const x = middle - 40 - (age / STRIDES) * STRIDE;
      g.globalAlpha = strength(x, left) * Math.min(1, hops - age / STRIDES);
      g.translate(x, GROUND - 2 - 4 * (age < STRIDES ? 24 : 34) * t * (1 - t));
      g.scale(1.25, t === 0 ? 1.1 : 1.3);
      little(g, colors);
      g.restore();
    }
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
      little(g, colors);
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

const LIT = 24;
/** How strongly a candle burns, drawing by drawing. */
const flicker = (n) => [1, 0.82, 0.94, 0.74, 1, 0.88, 0.78][n % 7];
const carved = (height) => poses(23, (n) => ({ ...(height ? hop(n, 7, 9, height) : {}), screen: "Carved", glow: flicker(n) }));
// Now and then the candle goes out, and Buddy is itself for a while.
const HALLOWEEN = [[0, carved()], [23, carved(30)], [46, carved()], [69, carved(40)], [98, ACTS.LookAround]];
/** The lights flicker as they come on. */
const lit = (n) => n >= LIT && ![25, 27, 28].includes(n);
const halloween = {
  on: (month, day) => month === 10 && day === 31,
  label: "Turn the lights out again",
  night: true,
  length: 84,
  still: 52,
  buddy: (n) => (lit(n) ? routine(n, LIT, 132, HALLOWEEN) : null),
  scenery(g, n, colors, { left }) {
    if (!lit(n)) {
      if (n <= 5 || [11, 12, 17].includes(n) || n >= LIT) return;
      atBuddy(g, () => {
        g.fillStyle = colors.ink;
        paintEyes(g, { eyes: "Dots", face: [n < 15 ? 0 : n < 20 ? -12 : 6, 0] });
      });
      return;
    }
    for (let i = 0; i < 18; i++) {
      // A third of the stars are far from Buddy.
      const x = i < 12 ? 6 + ((i + scattered(i + 40)) / 12) * 210 : left * ((i - 12 + scattered(i + 40)) / 6);
      g.save();
      g.globalAlpha = strength(x, left) * (0.45 + 0.4 * Math.sin(n * (0.15 + 0.2 * scattered(i)) + i * 2));
      disc(g, x, scattered(i + 60) * 66 - 8, 1 + scattered(i + 80) * 0.7, "#dedede");
      g.restore();
    }
    disc(g, 52, 34, 17, "#e8dfc4");
    disc(g, 46, 30, 3.5, "#d3c8a8");
    disc(g, 57, 40, 2.5, "#d3c8a8");
    // Eyes open in the dark, look around, blink, and are gone.
    for (const [i, age] of under(n, 44, 34, 26)) {
      const [x, y] = [18 + scattered(i) * 78, 92 + scattered(i + 9) * 18];
      const open = age === 0 || age === 25 ? 0.4 : age === 12 ? 0.15 : 1;
      for (const side of [-6, 6]) {
        disc(g, x + side, y, 4, GLOW, 4.6 * open);
        disc(g, x + side + (age < 8 ? -1.5 : age < 18 ? 1.5 : 0), y, 1.6, DARK.paper, 2.2 * open);
      }
    }
    const low = GROUND - 18 - jump(n, 80, 66, 12);
    const pumpkin = (points) => points.map(([x, y]) => [138 + x, low + y]);
    stroke(g, pumpkin([[0, -15], [4, -24]]), 5, "#5d8a4e");
    for (const side of [-13, 13]) disc(g, 138 + side, low, 12, "#c9741c", 18);
    disc(g, 138, low, 15, ORANGE, 18);
    const candle = flicker(n + 3) > 0.85 ? GLOW : "#ffd05c";
    shape(g, pumpkin([[-13, -3], [-8, -11], [-3, -3]]), candle);
    shape(g, pumpkin([[3, -3], [8, -11], [13, -3]]), candle);
    shape(g, pumpkin([[-14, 3], [-7, 6], [-3, 3], [3, 6], [7, 3], [14, 3], [7, 12], [-7, 12]]), candle);
    // Bats fly along the hop trail, one way and then the other.
    const flight = trail(left);
    const lasts = Math.floor(flight.length / 1.25);
    for (const [i, age] of under(n, 28, 36, lasts)) {
      const along = Math.round(age * 1.25);
      const place = flight[i % 3 === 1 ? flight.length - 1 - along : along];
      // They come out of the distance, and go back into it.
      const size = (0.65 + 0.35 * scattered(i)) * Math.min(1, (age + 1) / 5, (lasts - age) / 5);
      const high = 0.55 + 0.2 * scattered(i + 7);
      const flap = (n + i) % 4 < 2 ? -6 : 5;
      const right = [[3, -7], [4, -2], [12, flap - 3], [20, flap], [14, flap + 3], [10, flap + 7], [5, 4]];
      const left = right.map(([x, y]) => [-x, y]).reverse();
      const bat = [[0, -3], ...right, [0, 8], ...left];
      g.save();
      g.globalAlpha = strength(place[0], left);
      shape(g, bat.map(([x, y]) => [place[0] + x * size, place[1] * high + 4 + y * size]), "#8d78b8");
      g.restore();
    }
  },
};

// The snow stays on Buddy's lid until a click shakes it off, or Buddy does
// once it has had enough, and then settles again.
const [SETTLES, ENOUGH] = [30, 250];
const shaking = poses(22, (n) => (n < 8 ? { x: n % 2 ? 5 : -5, eyes: "Tight" } : hop(n, 10, 8, 28)));
// The snowman waves, and Buddy hops back.
const [WAVES, WAVE_AGAIN] = [62, 104];
const SNOW = [[4, glance(12, [-10, -2])], [18, leap(24)], [42, ACTS.Blink], [72, ACTS.TapAFoot]];
const snow = {
  on: (month) => month === 12,
  label: "Shake the snow off Buddy",
  length: 78,
  still: 77,
  staysOn: true,
  // The drawing of the last shake, and how deep the snow was then.
  shaken: -SETTLES,
  shed: 0,
  deep(n) {
    return clamp((n - this.shaken - SETTLES) / 70, 0, 1) * 13;
  },
  again(n) {
    if (n - this.shaken < SETTLES) return;
    this.shed = this.deep(n);
    this.shaken = n;
  },
  next(n) {
    if (n - this.shaken > ENOUGH && this.buddy(n)[0] === resting) this.again(n);
  },
  buddy(n) {
    const since = n - this.shaken;
    if (since < shaking.drawings.length && this.shaken >= 0) return [shaking, since];
    const [act, at] = routine(n, WAVES, WAVE_AGAIN, SNOW);
    // An act the shake cut short is not picked up again.
    return n - at < this.shaken + shaking.drawings.length ? [resting, 0] : [act, at];
  },
  scenery(g, n, colors, { left, right }) {
    const wide = right - left;
    for (let i = 0; i < 46; i++) {
      // It snows on Buddy, and only a few flakes fall farther off.
      const [from, room] = i < 34 ? [0, right] : [left, -left];
      const size = 1 + scattered(i) * 1.4;
      const fallen = (n / 108) * Math.ceil(size * 1.4);
      const x = from + ((scattered(i + 33) * room + 5 * Math.sin((n >> 1) * 0.2 + i) + room) % room);
      g.save();
      g.globalAlpha = strength(x, left);
      disc(g, x, ((scattered(i + 99) + fallen) % 1) * GROUND, size, colors.snow);
      g.restore();
    }
    const steps = Math.round(wide / 10);
    const drift = Array.from({ length: steps + 1 }, (_, i) => [left + 4 + (i * (wide - 8)) / steps, GROUND - 2.5 - 2 * Math.sin(i * 0.8) - 1.4 * Math.sin(i * 0.33)]);
    shape(g, [[left + 4, GROUND + 3], ...drift, [right - 4, GROUND + 3]], colors.snow);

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
    if (n >= 44) for (const side of [-4, 4]) disc(g, x + side, GROUND - 84, 1.7, LIGHT.hat, n > 60 && n % 46 < 2 ? 0.5 : 1.7);
    if (n >= 48) shape(g, [[x - 1, GROUND - 81], [x + 15, GROUND - 78], [x - 1, GROUND - 77]], ORANGE);
    const waved = n < WAVES ? WAVE_AGAIN : (n - WAVES) % WAVE_AGAIN;
    if (n >= 52) {
      const waving = waved < 20 && waved % 4 < 2;
      stroke(g, [[x - 14, GROUND - 58], [x - 33, GROUND - 70], [x - 39, GROUND - 68]], 2.6, colors.twig);
      stroke(g, [[x + 14, GROUND - 58], [x + 33, GROUND - (waving ? 80 : 68)]], 2.6, colors.twig);
    }
    if (n >= 56) {
      g.fillStyle = BRICK;
      g.fillRect(x - 14, GROUND - 71, 28, 6);
      const blown = 3 * Math.sin((n >> 1) * 0.7);
      shape(g, [[x + 5, GROUND - 70], [x + 11, GROUND - 70], [x + 11 + blown, GROUND - 53], [x + 5 + blown, GROUND - 53]], BRICK);
    }
    if (n >= 60) {
      const brim = GROUND - 90 - ([10, 3][n - 60] ?? (waved > 5 && waved < 15 ? 5 : 0));
      g.fillStyle = colors.hat;
      g.fillRect(x - 15, brim, 30, 3.5);
      g.fillRect(x - 9, brim - 14, 18, 14);
      g.fillStyle = BRICK;
      g.fillRect(x - 9, brim - 4.5, 18, 4);
    }
  },
  /** The snow on the lid, in front of Buddy. */
  front(g, n, colors) {
    const since = n - this.shaken;
    const falling = this.shaken >= 0 && since >= 5 && since < SETTLES;
    const deep = this.shaken >= 0 && since < SETTLES ? this.shed : this.deep(n);
    if (deep <= 1) return;
    atBuddy(g, () => {
      g.fillStyle = g.strokeStyle = colors.snow;
      if (!falling) {
        const [act, at] = this.buddy(n);
        path(g, moved(act.drawings[at], [[48, 99], [78, 79], [112, 79 - deep * 0.8], [150, 79 - deep], [196, 79 - deep * 0.8], [228, 78], [196, 100], [170, 103], [140, 99], [100, 104], [72, 100]]), true);
        g.lineWidth = 5 + deep * 0.5;
        g.fill();
        g.stroke();
        return;
      }
      const age = since - 4;
      for (let i = 0; i < 14; i++) {
        const from = 60 + i * 12.5;
        oval(g, from + (from - 140) * age * 0.09, 88 - 14 * age * (0.4 + scattered(i)) + age * age * 2.3, Math.max(0, (8 - age * 0.3) * (deep / 13)));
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
    drawing every `drawing` milliseconds for as long as it is in view. If
    `still`, it moves only for a while after a click. Returns whether there is
    one. */
export function startEgg(drawing, still) {
  const stage = document.querySelector(".hero-buddy");
  const today = new Date();
  const egg = stage && pick(today);
  if (!egg) return false;
  const buddy = stage.querySelector("[data-buddy]");
  const program = stage.parentElement.querySelector(".app-stage");
  const button = stage.querySelector(".hop-trail");
  const canvas = document.createElement("canvas");
  canvas.className = "egg";
  canvas.setAttribute("aria-hidden", "true");
  stage.prepend(canvas);
  stage.classList.add("has-egg");
  button.setAttribute("aria-label", egg.label);
  if (egg.staysOn) buddy.setAttribute("aria-label", egg.label);
  if (egg.night) {
    stage.closest(".hero").classList.add("night");
    // The logo for dark backgrounds.
    buddy.querySelectorAll("source").forEach((source) => (source.media = "all"));
  }

  const g = canvas.getContext("2d");
  const dark = window.matchMedia("(prefers-color-scheme: dark)");
  let shown = still ? egg.still : 0;
  // The drawing a still scene stops at.
  let until = Infinity;
  let timer;
  let inView = false;
  // Whether the scene draws Buddy, rather than the page's own standing in it,
  // and whether it keeps Buddy from the page's acts and hops meanwhile.
  let acting = false;
  let held = false;

  const hold = (on) => {
    if (on === held) return;
    held = on;
    if (on) buddy.dataset.busy = "1";
    else delete buddy.dataset.busy;
  };
  /** Decides who draws Buddy at the drawing shown. */
  const cast = () => {
    const [act, at] = egg.buddy(shown) ?? [];
    const moving = act !== resting;
    if (egg.staysOn || (timer && shown < egg.length)) acting = true;
    else if (!timer || (buddy.dataset.busy && !held)) acting = false;
    // Buddy comes back from an act of the page's between the scene's own.
    else if (!moving || at === 0) acting = true;
    hold(acting && (egg.staysOn || shown < egg.length || moving));
    buddy.classList.toggle("in-scene", acting);
  };
  const paint = () => {
    // Buddy in the scene stands exactly on the page's own.
    const unit = buddy.offsetWidth / 200 / SCALE;
    if (!unit) return;
    // The scene spans the program's window.
    const left = BUDDY + (program.offsetLeft - stage.offsetLeft - buddy.offsetLeft) / unit;
    const right = left + program.offsetWidth / unit;
    const scale = unit * Math.min(3, window.devicePixelRatio || 1);
    // Setting the size clears it.
    canvas.width = Math.ceil((right - left) * scale);
    canvas.height = Math.ceil((HEIGHT + ABOVE) * scale);
    canvas.style.cssText = `left: ${buddy.offsetLeft + (left - BUDDY) * unit}px; top: ${buddy.offsetTop + buddy.offsetHeight - (GROUND + ABOVE) * unit}px; width: ${(canvas.width / scale) * unit}px; height: ${(canvas.height / scale) * unit}px`;
    g.setTransform(scale, 0, 0, scale, -left * scale, ABOVE * scale);
    g.lineCap = g.lineJoin = "round";
    const colors = egg.night || dark.matches ? DARK : LIGHT;
    egg.scenery(g, shown, colors, { left, right }, today);
    const act = acting && egg.buddy(shown);
    if (act) atBuddy(g, () => paintOver(g, ...act, colors.ink));
    if (acting) egg.front?.(g, shown, colors);
  };
  const step = () => {
    if (!inView || document.hidden) return;
    if (shown + 1 >= until) {
      clearInterval(timer);
      timer = null;
    } else {
      shown++;
      egg.next?.(shown);
    }
    cast();
    paint();
  };
  const play = () => {
    timer ??= setInterval(step, drawing);
    cast();
    paint();
  };

  const again = () => {
    // Not over an act of the page's, nor over the scene's own opening.
    if (buddy.dataset.busy && !held) return;
    if (egg.again) egg.again(shown);
    else if (timer && shown < egg.length) return;
    else shown = 0;
    if (still) until = egg.again ? shown + 108 : egg.length;
    play();
  };
  for (const part of [button, canvas]) part.addEventListener("click", again);
  if (egg.staysOn) buddy.addEventListener("click", again);
  const resized = new ResizeObserver(paint);
  resized.observe(buddy);
  resized.observe(program);
  dark.addEventListener("change", paint);

  // Out of view, the scene waits.
  new IntersectionObserver((entries) => (inView = entries.at(-1).isIntersecting)).observe(stage);
  if (still) {
    cast();
    paint();
  } else {
    play();
  }
  // The scenes write in the headline's typeface.
  document.fonts.load("500 40px Fredoka").then(paint, () => {});
  return true;
}
