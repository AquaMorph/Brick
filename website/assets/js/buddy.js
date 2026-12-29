// Buddy animated pose to pose, as the program animates it (F16). The poses
// of every drawing come from the program (buddy-acts.json, see
// docs/website.md), and this draws them on a canvas as
// crates/brick-icon/src/buddy/draw.rs does, from the logo's own shapes. Change
// the two together.

import acts from "./buddy-acts.json";

/** The surprises Buddy does left standing, and when clicked. */
export const IDLE = acts.idle;
export const POKED = acts.poked;
/** Every act, by name. */
export const ACTS = acts.acts;

/** Buddy as the logo has it. Each drawing says only what differs. */
const REST = acts.rest;
/** The logo's bounds, and the room around them the acts keep to: above, to
    each side, and below. */
const [LEFT, TOP, WIDTH, HEIGHT] = [38, 44, 200, 184];
const [UP, SIDE, DOWN] = acts.room;
/** How strongly the two drawings before the one shown show, newest first. */
const ONION_SKINS = [0.32, 0.14];
const BRICK = "#962a1e";
const TAU = 2 * Math.PI;

export const rotated = (x, y, degrees) => {
  const a = (degrees * TAU) / 360;
  return [x * Math.cos(a) - y * Math.sin(a), x * Math.sin(a) + y * Math.cos(a)];
};
export const clamp = (value, low, high) => Math.min(high, Math.max(low, value));

/** Moves points of the logo as a pose moves Buddy. */
function body(pose) {
  const deep = Math.abs(pose.depth[0]);
  const middle = 138 - pose.depth[0] / 2;
  const half = deep > 36 ? 76 - (deep - 36) * 0.6 : 76 + (1 - deep / 36) * 8;
  // A point that moves with all of Buddy, as its feet do.
  const ground = (x, y) => {
    const [dx, dy] = rotated(x - pose.pivot[0], y - pose.pivot[1], pose.turn);
    return [dx + pose.pivot[0] + pose.x, dy + pose.pivot[1] - pose.y];
  };
  // A point of the box.
  const place = (x, y) => {
    const tall = 1 + pose.stretch;
    const up = (206 - y) * tall;
    const along = (x - middle) / Math.sqrt(Math.max(0.3, tall)) + (pose.lean * up) / 102;
    const [dx, dy] = rotated(along, -up, pose.box_turn);
    return ground(middle + dx + pose.box_x, 206 + dy - pose.box_y);
  };
  const across = (x) => middle + ((x - 120) * half) / 76;
  return { left: middle - half, right: middle + half, middle, half, ground, place, across, front: (x, y) => place(across(x), y) };
}

/** Where points on the box are once `pose` has moved it. */
export const moved = (pose, points) => placed(body({ ...REST, ...pose }), points);

// Shapes, each painted on the canvas `g` in its fill and stroke color.

export function path(g, points, close) {
  g.beginPath();
  for (const [x, y] of points) g.lineTo(x, y);
  if (close) g.closePath();
}
export function line(g, points, width) {
  path(g, points);
  g.lineWidth = width;
  g.stroke();
}
/** A shape grown on every side with rounded corners. */
function slab(g, points, grow) {
  path(g, points, true);
  g.lineWidth = 2 * grow;
  g.fill();
  g.stroke();
}
export function oval(g, x, y, across, down = across) {
  g.beginPath();
  g.ellipse(x, y, across, down, 0, 0, TAU);
  g.fill();
}
/** Points along a curve from `a` to `b` through the control point `c`. */
function curve(a, c, b) {
  return Array.from({ length: 17 }, (_, n) => {
    const t = n / 16;
    const u = 1 - t;
    return [0, 1].map((i) => u * u * a[i] + 2 * u * t * c[i] + t * t * b[i]);
  });
}
function heart(g, x, y, r) {
  const right = [
    ...curve([0, -0.45], [0.35, -1.15], [0.85, -1]),
    ...curve([0.85, -1], [1.45, -0.75], [1.2, -0.1]),
    ...curve([1.2, -0.1], [0.9, 0.45], [0, 1]),
  ];
  const left = right.map(([hx, hy]) => [-hx, hy]).reverse();
  path(g, [...right, ...left].map(([hx, hy]) => [x + hx * r, y + hy * r]), true);
  g.fill();
}
/** Paints fainter than whole. */
function faint(g, strength, paint) {
  const whole = g.globalAlpha;
  g.globalAlpha = whole * clamp(strength, 0, 1);
  paint();
  g.globalAlpha = whole;
}
function cut(g, paint) {
  g.globalCompositeOperation = "destination-out";
  paint();
  g.globalCompositeOperation = "source-over";
}

// Buddy's parts.

function limbs(g, pose, at) {
  [81, 161].forEach((rest, side) => {
    const hip = at.across(rest);
    const foot = rest + (hip - rest) * pose.step;
    const sole = (x) => {
      const [dx, dy] = rotated(x, -8, pose.feet_turn[side]);
      return at.ground(foot + dx, 228 - pose.feet_up[side] + dy);
    };
    // The leg goes up into the box, so it shows as the box rises.
    slab(g, [at.place(hip - 5, 200), at.place(hip + 5, 200), sole(5), sole(-5)], 8);
  });
  // The handle stands on the lid and turns with it.
  const lid = (pose.lid * TAU) / 360;
  const [sin, cos] = [Math.sin(lid), Math.cos(lid)];
  const [deep, back] = pose.depth;
  const [a, b, c, d, e] = [[-28, -1], [-30, 41], [2, 41], [34, 41], [32, -1]].map(([u, v]) => {
    const tall = v * (1 + pose.handle[1] / 42);
    return at.place(
      at.middle + deep + ((u - 2) * at.half) / 76 + 2 - cos * deep * 0.5 + (sin * tall * deep) / 46 + (pose.handle[0] * v) / 42,
      104 - back + cos * back * 0.5 - sin * 24 - cos * tall - (sin * tall * back) / 46,
    );
  });
  line(g, [...curve(a, b, c), ...curve(c, d, e)], 12);
}

const placed = (at, points) => points.map(([x, y]) => at.place(x, y));

/** The top of the box, which opens on a hinge along its back. */
function lid(g, pose, { left, right, ...at }) {
  const [deep, back] = pose.depth;
  const open = (pose.lid * TAU) / 360;
  const hinge = 104 - back;
  const x = deep - Math.cos(open) * deep;
  const y = hinge + Math.cos(open) * back - Math.sin(open) * 48;
  slab(g, placed(at, [[left + deep, hinge], [right + deep, hinge], [right + x, y], [left + x, y]]), 6);
}
/** The inside of the box, seen where the lid is open. */
function opening(g, pose, { left, right, ...at }) {
  const [deep, back] = pose.depth;
  slab(g, placed(at, [[left + deep, 104 - back], [right + deep, 104 - back], [right, 104], [left, 104]]), 4);
}
/** The edge of the front the side that faces the viewer is on, if one does. */
function sideEdge(pose, at) {
  if (Math.abs(pose.depth[0]) < 8) return null;
  return pose.depth[0] > 0 ? at.right : at.left;
}
function faces(g, pose, at) {
  const { left, right } = at;
  slab(g, placed(at, [[left, 104], [right, 104], [right, 206], [left, 206]]), 6);
  const edge = sideEdge(pose, at);
  if (edge === null) return;
  const [deep, back] = pose.depth;
  slab(g, placed(at, [[edge, 104], [edge + deep, 104 - back], [edge + deep, 206 - back], [edge, 206]]), 6);
}
/** The gaps between the faces, and between the box and its feet. */
function gaps(g, pose, at) {
  const [deep, back] = pose.depth;
  const edge = sideEdge(pose, at);
  if (edge === null) {
    line(g, placed(at, [[at.left - 10, 104], [at.right + 10, 104]]), 7);
  } else {
    const far = deep > 0 ? at.left - 10 : at.right + 10;
    line(g, placed(at, [[far, 104], [edge, 104], [edge + (deep * 46) / 36, 104 - (back * 33) / 26]]), 7);
    line(g, placed(at, [[edge, 104], [edge, 216]]), 7);
  }
  line(g, [at.front(60, 212), at.front(184, 212)], 7);
}

/** Paints on the front in the logo's own numbers. */
function onFront(g, at, paint) {
  const [x, y] = at.front(0, 0);
  const [ax, ay] = at.front(1, 0);
  const [bx, by] = at.front(0, 1);
  g.save();
  g.transform(ax - x, ay - y, bx - x, by - y, x, y);
  paint();
  g.restore();
}
function glass(g) {
  g.beginPath();
  g.roundRect(56, 118, 102, 70, 12);
}
function cutouts(g, pose, at) {
  onFront(g, at, () => {
    glass(g);
    g.fill();
  });
  oval(g, ...at.front(178, 136), 11 * pose.button);
  oval(g, ...at.front(178, 166), 7);
}

function eyes(g, pose) {
  for (const [ex, inward, less] of [[86, 1, 0], [128, -1, pose.wink]]) {
    const [x, y] = [ex + pose.face[0], 144 + pose.face[1]];
    // A winking eye is an arc whatever the other is.
    const look = less < -8 ? "Arcs" : pose.eyes;
    if (look === "Dots") oval(g, x, y, 7.5 * pose.eye_size, 8.6 * pose.eye_size);
    else if (look === "Hearts") heart(g, x, y, 11 * pose.eye_size);
    else if (look === "Spirals") {
      const spiral = Array.from({ length: 27 }, (_, n) => rotated(n * 0.5, 0, n * 24));
      line(g, spiral.map(([dx, dy]) => [x + dx, y + dy]), 4);
    } else if (look === "Crosses") {
      line(g, [[x - 7, y - 7], [x + 7, y + 7]], 7);
      line(g, [[x + 7, y - 7], [x - 7, y + 7]], 7);
    } else if (look === "Tight") {
      line(g, [[x - 7 * inward, y - 8], [x + 6 * inward, y], [x - 7 * inward, y + 8]], 7);
    } else {
      const slant = pose.slant * inward;
      line(g, curve([x - 10, y + 4 - slant], [x, y + 4 - pose.open - less], [x + 10, y + 4 + slant]), 7);
    }
  }
}
function mouth(g, pose) {
  const half = pose.mouth / 2;
  const x = 107 + pose.face[0] + pose.mouth_x;
  // A frown starts lower, so it stays in the middle of its place.
  const y = 162 + pose.face[1] + (13 - Math.max(-13, pose.smile)) * 0.25;
  const [left, right] = [[x - half, y], [x + half, y]];
  const lip = curve(left, [x, y + pose.smile], right);
  if (pose.gape <= 0.5) line(g, lip, 7);
  else if (pose.mouth < 16) oval(g, x, y + 6, half + 3, 4 + pose.gape);
  else slab(g, [...lip, ...curve(right, [x, y + pose.smile + 2 * pose.gape], left)], 3.5);
}

/** The lines a 1, 2, or 3 is written with. */
const DIGITS = {
  1: [[-6, -9], [1, -14], [1, 14]],
  2: [
    ...curve([-9, -7], [-8, -15], [0, -15]),
    ...curve([0, -15], [10, -15], [9, -6]),
    ...curve([9, -6], [7, 1], [-9, 14]),
    [10, 14],
  ],
  3: [
    ...curve([-8, -11], [-4, -15], [1, -15]),
    ...curve([1, -15], [9, -15], [9, -8]),
    ...curve([9, -8], [9, -1], [-1, -1]),
    ...curve([-1, -1], [10, -1], [10, 7]),
    ...curve([10, 7], [10, 15], [0, 15]),
    ...curve([0, 15], [-6, 15], [-9, 10]),
  ],
};
const digit = (g, number, x, y) => line(g, DIGITS[number].map(([dx, dy]) => [x + dx, y + dy]), 7);

/** What the screen shows, `n` drawings into the act. */
const SCREENS = {
  Face(g, pose) {
    eyes(g, pose);
    mouth(g, pose);
  },
  Off() {},
  // Only the website's, for Halloween (eggs.js).
  Carved(g, pose) {
    g.globalAlpha = pose.glow ?? 1;
    for (const cutout of [
      [[74, 146], [86, 126], [98, 146]],
      [[116, 146], [128, 126], [140, 146]],
      [[70, 156], [84, 161], [92, 156], [107, 162], [122, 156], [130, 161], [144, 156], [130, 177], [118, 173], [107, 181], [96, 173], [84, 177]],
    ]) {
      path(g, cutout, true);
      g.fill();
    }
    g.globalAlpha = 1;
  },
  Line(g, pose, n) {
    const warm = clamp((n - 8) / 2, 0, 1);
    const wide = 45 * Math.min(1, warm * 2 + 0.15);
    const tall = 2 + 20 * Math.max(0, warm - 0.5);
    g.fillRect(107 - wide, 153 - tall, 2 * wide, 2 * tall);
  },
  Snow(g) {
    for (let y = 118; y < 188; y += 7) {
      for (let x = 56; x < 160; x += 8) if (Math.random() < 0.46) g.fillRect(x, y, 8, 7);
    }
  },
  Slate(g) {
    g.fillRect(50, 112, 114, 25);
    cut(g, () => {
      for (let x = 40; x < 184; x += 24) {
        path(g, [[x, 137], [x + 12, 137], [x + 26, 112], [x + 14, 112]], true);
        g.fill();
      }
    });
    line(g, [[70, 154], [102, 154]], 5);
    line(g, [[70, 171], [92, 171]], 5);
    digit(g, 1, 133, 163);
  },
  Leader(g, pose, n) {
    const counted = clamp((n - 1) / 12, 0, 2.999);
    faint(g, 0.35, () => {
      g.beginPath();
      g.moveTo(107, 153);
      g.arc(107, 153, 90, -TAU / 4, (counted % 1) * TAU - TAU / 4);
      g.fill();
    });
    oval(g, 107, 153, 31);
    cut(g, () => oval(g, 107, 153, 27));
    digit(g, 3 - Math.floor(counted), 107, 153);
  },
};

/** What shares the stage with Buddy, `n` drawings into the act. The apple is
    painted with the box it falls into. */
const PROPS = {
  Glint(g, n) {
    const size = 21 * clamp(Math.min((n - 3) / 2, (11 - n) / 5), 0, 1);
    if (size <= 1) return;
    const points = Array.from({ length: 8 }, (_, k) => rotated(0, k % 2 ? -size * 0.28 : -size, 45 * k + 4 * n));
    path(g, points.map(([x, y]) => [244 + x, 58 + y]), true);
    g.fill();
  },
  Hearts(g, n) {
    for (const [x, start] of [[232, 4], [62, 9], [190, 14]]) {
      const t = (n - start) / 12;
      if (t <= 0 || t >= 1) continue;
      faint(g, 2.4 - 2.4 * t, () => heart(g, x + 8 * Math.sin(t * 7), 38 - 55 * t, 5 + 7 * Math.min(1, t * 3)));
    }
  },
  Snores(g, n) {
    if (n >= 41) return;
    for (const [start, size] of [[18, 11], [24, 15], [30, 19]]) {
      const t = (n - start) / 13;
      if (t <= 0 || t >= 1) continue;
      const [x, y, r] = [214 + 34 * t + 4 * Math.sin(t * 9), 58 - 70 * t, size / 2];
      const z = [[x - r, y - r], [x + r, y - r], [x - r, y + r], [x + r, y + r]];
      faint(g, 2 - 2 * t, () => line(g, z, size * 0.25));
    }
  },
  Clap(g, n) {
    if (n < 13 || n >= 16) return;
    const near = 5 + (n - 13) * 4;
    for (const [x, y, angle] of [[38, 80, 200], [52, 62, 240], [226, 56, -60], [242, 76, -20]]) {
      line(g, [near, near + 12].map((r) => rotated(r, 0, angle)).map(([dx, dy]) => [x + dx, y + dy]), 6);
    }
  },
};
function balloon(g, pose, at, n) {
  const [x, y] = at.place(140, 46 - pose.handle[1]);
  if (n < 23) {
    const above = 12 * Math.max(0, 1 - n / 5);
    line(g, [[x, y - above], [x, y - 9 - above]], 3);
    oval(g, x, y - 26.5 - above, 15.5, 18);
  } else if (n < 25) {
    const far = 12 + (n - 23) * 5;
    for (let k = 0; k < 8; k++) {
      line(g, [far, far + 7].map((r) => rotated(r, 0, 45 * k)).map(([dx, dy]) => [x + dx, y - 30 + dy]), 4);
    }
  }
}
function apple(g, n, halo) {
  const y = 2 + 130 * ((n - 3) / 8) ** 1.5;
  oval(g, 130, y, halo ? 22 : 16);
  oval(g, 146, y, halo ? 22 : 16);
  line(g, curve([138, y - 12], [138, y - 24], [146, y - 28]), halo ? 15 : 5);
}

/** A canvas the size of `like` to put a part together on, in `color`. */
const spare = new Map();
function layer(name, like, color) {
  if (!spare.has(name)) spare.set(name, document.createElement("canvas").getContext("2d"));
  const g = spare.get(name);
  // Setting the size clears it.
  g.canvas.width = like.canvas.width;
  g.canvas.height = like.canvas.height;
  g.setTransform(like.getTransform());
  g.lineCap = g.lineJoin = "round";
  g.fillStyle = g.strokeStyle = color;
  return g;
}
function stamp(g, from, strength = 1) {
  g.save();
  g.resetTransform();
  g.globalAlpha = strength;
  g.drawImage(from.canvas, 0, 0);
  g.restore();
}

/** Drawing `n` of `act`, on a layer of its own. */
function drawing(g, act, n, ink) {
  const pose = { ...REST, ...act.drawings[n] };
  const at = body(pose);
  const whole = layer("whole", g, ink);
  if (n === 0 || n === act.drawings.length - 1) act = { ...act, prop: "Nothing" };
  if (act.prop === "Balloon") balloon(whole, pose, at, n);

  const details = layer("details", g, ink);
  limbs(details, pose, at);
  cut(details, () => cutouts(details, pose, at));

  const front = layer("front", g, BRICK);
  const face = layer("face", g, ink);
  lid(front, pose, at);
  faces(front, pose, at);
  if (act.prop === "Apple" && n >= 3 && n < 11) {
    cut(front, () => apple(front, n, true));
    apple(face, n, false);
    // It falls behind the front of the box.
    cut(face, () => faces(face, pose, at));
    faces(front, pose, at);
  }
  for (const part of [front, face]) cut(part, () => gaps(part, pose, at));
  cut(front, () => cutouts(front, pose, at));

  // The face stays within the screen, and is put together apart, as some
  // screens cut into what they show.
  const shown = layer("shown", g, ink);
  onFront(shown, at, () => {
    glass(shown);
    shown.clip();
    SCREENS[pose.screen](shown, pose, n);
  });
  for (const part of [details, front, face, shown]) stamp(whole, part);
  PROPS[act.prop]?.(whole, n);
  return whole;
}

/** Paints drawing `n` of `act`, with the two before it as onion skins. */
function paint(g, act, n, ink) {
  g.save();
  g.resetTransform();
  g.clearRect(0, 0, g.canvas.width, g.canvas.height);
  g.restore();
  paintOver(g, act, n, ink);
}

/** Paints Buddy's eyes alone, as seen in the dark. */
export function paintEyes(g, pose) {
  const whole = { ...REST, ...pose };
  onFront(g, body(whole), () => eyes(g, whole));
}

/** Paints drawing `n` of `act` over what is there, which shows neither
    through Buddy nor through its screen. */
export function paintOver(g, act, n, ink) {
  for (let back = ONION_SKINS.length; back > 0; back--) {
    if (n >= back) stamp(g, drawing(g, act, n - back, ink), ONION_SKINS[back - 1]);
  }
  // The skins show only around the drawing shown, not through it.
  const pose = { ...REST, ...act.drawings[n] };
  const at = body(pose);
  const solid = layer("solid", g, "#000");
  for (const part of [limbs, lid, faces, opening]) part(solid, pose, at);
  cut(g, () => stamp(g, solid));
  stamp(g, drawing(g, act, n, ink));
}

/** Starts the act `name` over `buddy`, a button with the logo in it.
    Returns what paints each drawing in turn, and once the act is over takes
    itself away, leaving the logo, and returns false. */
export function startAct(buddy, name) {
  const act = acts.acts[name];
  const unit = buddy.offsetWidth / WIDTH;
  const scale = unit * Math.min(3, window.devicePixelRatio || 1);
  const canvas = document.createElement("canvas");
  canvas.className = "buddy-act";
  canvas.setAttribute("aria-hidden", "true");
  const size = [WIDTH + 2 * SIDE, HEIGHT + UP + DOWN];
  [canvas.width, canvas.height] = size.map((side) => Math.ceil(side * scale));
  canvas.style.cssText = `left: ${-SIDE * unit}px; top: ${-UP * unit}px; width: ${canvas.width / scale * unit}px; height: ${canvas.height / scale * unit}px`;
  const g = canvas.getContext("2d");
  g.setTransform(scale, 0, 0, scale, (SIDE - LEFT) * scale, (UP - TOP) * scale);
  // Halloween darkens the stage whatever the system is (eggs.js).
  const dark = buddy.closest(".night") || window.matchMedia("(prefers-color-scheme: dark)").matches;
  const ink = dark ? "#dedede" : "#0e0e0e";
  let n = 0;
  const next = () => {
    if (n === act.drawings.length) {
      buddy.classList.remove("acting");
      canvas.remove();
      return false;
    }
    paint(g, act, n++, ink);
    return true;
  };
  next();
  buddy.append(canvas);
  buddy.classList.add("acting");
  return next;
}
