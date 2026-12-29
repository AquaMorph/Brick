// The program drawn in HTML on the home page (layouts/_partials/app/): the
// window zoomed to fit, and the parts of each tab that work as they do in
// the program. Playback runs at the film's 12 frames a second.

const RATE = 12;
const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");

/** A frame, one based, as the program's timecode: hours to frames. */
function timecode(frame) {
  const n = Math.max(0, frame - 1);
  const s = Math.floor(n / RATE);
  const pad = (v) => String(v).padStart(2, "0");
  return `${pad(Math.floor(s / 3600))}:${pad(Math.floor(s / 60) % 60)}:${pad(s % 60)}:${pad(n % RATE)}`;
}

// The timing curves of the fades (LT6), as cubic Béziers from (0, 0) to
// (1, 1), with the handles brick-project gives them.
const EASES = {
  linear: [0, 0, 1, 1],
  smooth: [1 / 3, 0, 2 / 3, 1],
  slow_out: [0.42, 0, 1, 1],
  slow_in: [0, 0, 0.58, 1],
};

function ease(fade, t) {
  if (fade === "hold") return 0;
  const [x1, y1, x2, y2] = EASES[fade] || EASES.smooth;
  const at = (a, b, u) => 3 * a * u * (1 - u) ** 2 + 3 * b * u * u * (1 - u) + u ** 3;
  let lo = 0;
  let hi = 1;
  for (let i = 0; i < 24; i++) {
    const mid = (lo + hi) / 2;
    if (at(x1, x2, mid) < t) lo = mid;
    else hi = mid;
  }
  return at(y1, y2, (lo + hi) / 2);
}

/** A white of `kelvin` as [r, g, b] from 0 to 255, after Tanner Helland's fit. */
function kelvinRgb(kelvin) {
  const t = Math.min(Math.max(kelvin, 1000), 40000) / 100;
  const r = t <= 66 ? 255 : 329.69873 * (t - 60) ** -0.13320476;
  const g = t <= 66 ? 99.4708 * Math.log(t) - 161.11957 : 288.12216 * (t - 60) ** -0.07551485;
  const b = t >= 66 ? 255 : t <= 19 ? 0 : 138.51773 * Math.log(t - 10) - 305.0448;
  return [r, g, b].map((c) => Math.round(Math.min(Math.max(c, 0), 255)));
}

const hexRgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
const rgbHex = (rgb) => "#" + rgb.map((c) => Math.round(c).toString(16).padStart(2, "0")).join("").toUpperCase();
const css = (rgb, a = 1) => `rgb(${rgb.map(Math.round).join(" ")} / ${a})`;

const toLight = (v) => (v <= 10.31475 ? v / 3294.6 : ((v / 255 + 0.055) / 1.055) ** 2.4);
const fromLight = (l) => 255 * (l <= 0.0031308 ? l * 12.92 : 1.055 * l ** (1 / 2.4) - 0.055);
const mixLight = (a, b, p) => fromLight(toLight(a) + (toLight(b) - toLight(a)) * p);

/**
 * A lane's look at a frame, which may fall between frames: its intensity,
 * and its kelvin or its color.
 */
function lookAt(keys, frame) {
  if (frame <= keys[0][0]) return keys[0];
  for (let i = 0; i < keys.length - 1; i++) {
    const [f0, v0, c0, fade] = keys[i];
    const [f1, v1, c1] = keys[i + 1];
    if (frame < f1) {
      const p = ease(fade, (frame - f0) / (f1 - f0));
      let color;
      if (typeof c0 === "number" && typeof c1 === "number") color = c0 + (c1 - c0) * p;
      else if (typeof c0 === "string") {
        // Colors mix as light does, not as their sRGB values do.
        const a = hexRgb(c0);
        const b = typeof c1 === "string" ? hexRgb(c1) : a;
        color = rgbHex(a.map((v, j) => mixLight(v, b[j], p)));
      } else color = c0;
      return [frame, v0 + (v1 - v0) * p, color, fade];
    }
  }
  return keys[keys.length - 1];
}

const colorOf = (c) => (typeof c === "string" ? hexRgb(c) : kelvinRgb(c));
const SVG = "http://www.w3.org/2000/svg";

function svgEl(name, attrs, parent) {
  const el = document.createElementNS(SVG, name);
  for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, v);
  parent?.append(el);
  return el;
}

/** A key's mark on its lane: a square holds, a diamond is even, a dot eases. */
function keyMark(svg, x, y, fade, fill, selected) {
  if (selected) {
    svgEl("circle", { cx: x, cy: y, r: 9, fill: "none", stroke: "#ddd", "stroke-width": 1.5 }, svg);
    svgEl("circle", { cx: x, cy: y, r: 5, fill: "#c0402c" }, svg);
  } else if (fade === "hold") {
    svgEl("rect", { x: x - 5, y: y - 5, width: 10, height: 10, fill, stroke: "#111", "stroke-width": 1 }, svg);
  } else if (fade === "linear") {
    svgEl("rect", { x: x - 4.5, y: y - 4.5, width: 9, height: 9, fill, stroke: "#111", transform: `rotate(45 ${x} ${y})` }, svg);
  } else {
    svgEl("circle", { cx: x, cy: y, r: 5.5, fill, stroke: "#111", "stroke-width": 1 }, svg);
  }
}

/** The fitted curve and its frame ruler for the selected pair. */
function drawCurve(lane, start, end, y) {
  const svg = lane.closest(".timeline").querySelector("[data-curve]");
  const [from, a, , fade] = start;
  const [to, b] = end;
  const [x1, y1, x2, y2] = EASES[fade];
  const x = (t) => 52 + 776 * t;
  const height = (t) => 13 + 157 * (a > b ? t : 1 - t);
  const point = (t, v) => `${x(t)} ${height(v)}`;
  const label = (x, y, text, anchor = "middle") => {
    svgEl("text", { x, y, "text-anchor": anchor, "font-size": 11, fill: "#828282" }, svg).textContent = text;
  };
  svgEl("rect", { x: 0, y: 182, width: 850, height: 22, fill: "#0e0e0e" }, svg);
  for (let i = 0; i <= 4; i++) {
    const p = i / 4;
    svgEl("path", { d: `M52 ${height(p)}H828`, stroke: "#262626" }, svg);
    label(42, height(p) + 4, `${Math.round((a + (b - a) * p) * 10) / 10}%`, "end");
  }
  for (let f = from; f <= to; f++) {
    const t = (f - from) / (to - from);
    svgEl("path", { d: `M${x(t)} 13V170`, stroke: "#1a1a1a" }, svg);
    label(x(t), 197, f);
    svgEl("circle", { cx: x(t), cy: height(ease(fade, t)), r: 2.7, fill: "#ddd" }, svg);
  }
  svgEl("path", { d: `M${point(0, 0)}L${point(1, 1)}`, stroke: "#444", "stroke-dasharray": "4 4" }, svg);
  svgEl("path", { d: `M${point(0, 0)}C${point(x1, y1)} ${point(x2, y2)} ${point(1, 1)}`, fill: "none", stroke: "#ddd", "stroke-width": 2 }, svg);
  svgEl("path", { d: "M0 13V182", stroke: "#b23828", "stroke-width": 1.5, "data-curve-head": "", "data-from": from, "data-to": to, transform: "translate(52 0)" }, svg);
  for (const [t, v, anchor] of [[x1, y1, 0], [x2, y2, 1]]) {
    svgEl("path", { d: `M${point(anchor, anchor)}L${point(t, v)}`, stroke: "#b23828" }, svg);
    svgEl("circle", { cx: x(t), cy: height(v), r: 5, stroke: "#ddd", "stroke-width": 2 }, svg);
    const side = (from + anchor * (to - from) - 0.5) * 12;
    const at = (from + t * (to - from) - 0.5) * 12;
    if (Math.abs(side - at) < 14) continue;
    const top = y(a + (b - a) * v);
    svgEl("path", { d: `M${side} ${y(anchor ? b : a)}L${at} ${top}`, stroke: "#b23828" }, lane);
    svgEl("circle", { cx: at, cy: top, r: 4, stroke: "#ddd", "stroke-width": 2 }, lane);
  }
}

/** Draws a lane's fades from its keys, 12 points to a frame. */
function drawLane(svg, { frames, height, scale, colored }) {
  const keys = JSON.parse(svg.dataset.keys);
  const width = frames * 12;
  const selected = Number(svg.dataset.selected || 0);
  svg.setAttribute("viewBox", `0 0 ${width} ${height}`);
  svg.style.width = `${width}px`;
  const base = height - 9;
  const y = (v) => base - (v / 100) * scale;
  let line = "";
  for (let x = 0; x <= width; x += 2) {
    const look = lookAt(keys, x / 12 + 0.5);
    line += `${x ? "L" : "M"}${x} ${y(look[1]).toFixed(1)}`;
  }
  if (colored) {
    const id = `fade-${svg.dataset.lane}`;
    const gradient = svgEl("linearGradient", { id, x1: 0, x2: 1, y1: 0, y2: 0 }, svgEl("defs", {}, svg));
    for (let f = 0; f <= frames; f += 1) {
      const look = lookAt(keys, f + 0.5);
      svgEl("stop", { offset: f / frames, "stop-color": css(colorOf(look[2])) }, gradient);
    }
    svgEl("path", { d: `${line}V${base}H0Z`, fill: `url(#${id})`, opacity: 0.62 }, svg);
  } else {
    svgEl("path", { d: `${line}V${base}H0Z`, fill: "rgb(150 42 30 / 18%)" }, svg);
  }
  svgEl("path", { d: line, fill: "none", stroke: colored ? "rgb(255 255 255 / 45%)" : "#ddd", "stroke-width": 1.5 }, svg);
  keys.forEach(([frame, v, c, fade], i) => {
    if (frame === selected && keys[i + 1]) drawCurve(svg, keys[i], keys[i + 1], y);
    const fill = colored ? (c >= 5600 ? "#f4f4f4" : css(colorOf(c))) : "#9a9a9a";
    keyMark(svg, (frame - 0.5) * 12, y(v), fade, fill, frame === selected);
  });
  return keys;
}

/**
 * Plays a tab's frames: the play button starts and stops it, and each
 * frame is handed to `show`. Stepping frames waits for none to load.
 */
function player(panel, { count, start = 1, show, done, sound, ready }) {
  let frame = start;
  let timer = null;
  let waiting = false;
  const button = panel.querySelector("[data-play]");
  const loop = panel.querySelector("[data-loop]");
  const stop = () => {
    if (!timer) return;
    clearInterval(timer);
    timer = null;
    panel.classList.remove("playing");
    button?.setAttribute("aria-label", "Play");
    sound?.stop();
    done?.();
  };
  const play = async () => {
    if (timer) return stop();
    if (waiting) return;
    // The first play waits for every frame to be decoded, so none shows
    // blank while it loads.
    if (ready) {
      waiting = true;
      button?.setAttribute("aria-busy", "true");
      await ready();
      button?.removeAttribute("aria-busy");
      waiting = false;
    }
    if (frame >= count) frame = 0;
    panel.classList.add("playing");
    button?.setAttribute("aria-label", "Stop");
    sound?.play(frame);
    const tick = () => {
      frame++;
      if (frame > count) {
        if (loop?.getAttribute("aria-pressed") === "true") {
          frame = 1;
          sound?.play(0);
        } else {
          frame = count;
          return stop();
        }
      }
      show(frame, true);
    };
    tick();
    timer = setInterval(tick, 1000 / RATE);
  };
  button?.addEventListener("click", play);
  loop?.addEventListener("click", () => {
    loop.setAttribute("aria-pressed", loop.getAttribute("aria-pressed") !== "true");
    loop.classList.toggle("on", loop.getAttribute("aria-pressed") === "true");
  });
  return { stop, play, set: (f) => (frame = f) };
}

/** The film's tune, read only once something plays it. */
function tune(app) {
  let audio;
  return (fromFrame = 0, untilFrame = Infinity) => ({
    play(at = fromFrame) {
      audio ??= new Audio(app.dataset.tune);
      audio.currentTime = Math.max(0, at) / RATE;
      audio.play().catch(() => {});
      audio.ontimeupdate = () => {
        if (audio.currentTime * RATE >= untilFrame) audio.pause();
      };
    },
    stop() {
      audio?.pause();
    },
  });
}

/**
 * Loads and decodes a list of frames ahead of playing them, once, keeping
 * the decoded pictures so showing each is instant. Resolves when all are
 * ready, or failed to load.
 */
function preloader(urls) {
  let ready;
  return () =>
    (ready ??= Promise.all(
      urls.map((url) => {
        const image = new Image();
        image.src = url;
        return image.decode().then(
          () => image,
          () => null,
        );
      }),
    ));
}

function setFrame(panel, frame, count) {
  panel.querySelectorAll("[data-timecode]").forEach((el) => (el.textContent = timecode(frame)));
  panel.querySelectorAll("[data-frame-of]").forEach((el) => (el.textContent = `Frame ${frame} of ${count}`));
  panel.querySelectorAll("[data-playhead]").forEach((el) => el.style.setProperty("--frame", frame));
  panel.querySelectorAll("[data-at-frame]").forEach((el) => (el.textContent = `Frame ${frame}`));
  const curve = panel.querySelector("[data-curve-head]");
  if (curve) {
    const t = (frame - curve.dataset.from) / (curve.dataset.to - curve.dataset.from);
    curve.setAttribute("visibility", t < 0 || t > 1 ? "hidden" : "visible");
    curve.setAttribute("transform", `translate(${52 + t * 776} 0)`);
  }
  panel.querySelectorAll("[data-frame-tag]").forEach((el) => (el.textContent = frame));
}

function direct(panel) {
  const rows = [...panel.querySelectorAll("[data-scene]")];
  rows.forEach((row) =>
    row.addEventListener("click", () => {
      rows.forEach((r) => r.classList.toggle("on", r === row));
      panel.querySelectorAll("[data-scene-view]").forEach((view) => {
        view.hidden = view.dataset.sceneView !== row.dataset.scene;
      });
    }),
  );
}

// The Ball's mouths, a frame each from frame 13, the last one held.
const MOUTHS = ["CDG", "AI", "CDG", "O", "CDG", "AI", "MBP", "Rest"];

function audio(panel, app) {
  const head = panel.querySelector("[data-overview-head]");
  const mouths = panel.querySelectorAll("[data-mouth]");
  return player(panel, {
    count: 56,
    start: 14,
    sound: tune(app)(),
    show(frame) {
      setFrame(panel, frame, 56);
      head.style.setProperty("--at", (frame - 1) / 56);
      const mouth = MOUTHS[Math.min(frame - 13, MOUTHS.length - 1)];
      mouths.forEach((el) => el.classList.toggle("on", el.dataset.mouth === mouth));
    },
  });
}

function lighting(panel) {
  const lanes = [...panel.querySelectorAll(".light-lane")].map((svg) =>
    drawLane(svg, { frames: 72, height: 58, scale: 40, colored: true }),
  );
  const image = panel.querySelector("[data-lit]");
  const neon = panel.querySelector("[data-neon]");
  const values = panel.querySelectorAll("[data-light-value]");
  const light = (frame) => {
    const [key, sign, fill] = lanes.map((keys) => lookAt(keys, frame));
    const warm = Math.min(0.55, Math.max(0, (5600 - key[2]) / 5600));
    image.style.filter = `brightness(${(0.42 + (0.58 * key[1]) / 100 + (0.25 * fill[1]) / 100).toFixed(3)}) sepia(${warm.toFixed(3)}) saturate(1.15)`;
    neon.style.background = css(hexRgb(sign[2]), (0.7 * sign[1]) / 100);
    [key, sign, fill].forEach((look, i) => {
      const v = Math.round(look[1] * 10) / 10;
      values[i].textContent = typeof look[2] === "string" ? `${Math.round(v)}% · ${look[2].toUpperCase()}` : `${v}% · ${Math.round(look[2])} K`;
    });
  };
  light(16);
  return player(panel, {
    count: 48,
    start: 16,
    show(frame) {
      setFrame(panel, frame, 48);
      light(frame);
    },
  });
}

function cinematography(panel) {
  const shown = panel.querySelector("[data-test-shot]");
  const zoomed = panel.querySelector("[data-zoomed]");
  const canvas = panel.querySelector("[data-scope-canvas]");
  let scope = "histogram";

  const drawScope = () => {
    if (!shown.complete || !shown.naturalWidth) return;
    const w = 240;
    const h = Math.round((w * shown.naturalHeight) / shown.naturalWidth);
    const read = document.createElement("canvas");
    read.width = w;
    read.height = h;
    const rc = read.getContext("2d", { willReadFrequently: true });
    rc.drawImage(shown, 0, 0, w, h);
    const { data } = rc.getImageData(0, 0, w, h);
    const ctx = canvas.getContext("2d");
    const W = canvas.width;
    const H = canvas.height;
    ctx.clearRect(0, 0, W, H);
    ctx.globalCompositeOperation = "lighter";
    const channels = ["rgb(255 64 48)", "rgb(48 220 80)", "rgb(64 120 255)"];
    let crushed = 0;
    let blown = 0;
    for (let i = 0; i < data.length; i += 4) {
      if (data[i] + data[i + 1] + data[i + 2] <= 6) crushed++;
      if (data[i] >= 254 || data[i + 1] >= 254 || data[i + 2] >= 254) blown++;
    }
    if (scope === "histogram") {
      // Three channels' counts, drawn over each other.
      const bins = channels.map(() => new Array(256).fill(0));
      for (let i = 0; i < data.length; i += 4) for (let c = 0; c < 3; c++) bins[c][data[i + c]]++;
      const peak = Math.max(...bins.flatMap((b) => b.slice(2, 254)));
      ctx.lineWidth = 1.6;
      bins.forEach((bin, c) => {
        ctx.strokeStyle = channels[c];
        ctx.beginPath();
        bin.forEach((n, v) => {
          const x = (v / 255) * (W - 4) + 2;
          const y = H - 6 - Math.min(1, n / peak) * (H - 14);
          if (v) ctx.lineTo(x, y);
          else ctx.moveTo(x, y);
        });
        ctx.stroke();
      });
    } else {
      // Each column's brightness, or each channel's side by side.
      const parade = scope === "parade";
      const part = parade ? W / 3 : W;
      for (let c = 0; c < (parade ? 3 : 1); c++) {
        ctx.fillStyle = parade ? channels[c].replace(")", " / 9%)") : "rgb(220 220 220 / 7%)";
        for (let y = 0; y < h; y++) {
          for (let x = 0; x < w; x++) {
            const i = (y * w + x) * 4;
            const v = parade ? data[i + c] : 0.2126 * data[i] + 0.7152 * data[i + 1] + 0.0722 * data[i + 2];
            ctx.fillRect(c * part + (x / w) * part, H - 4 - (v / 255) * (H - 8), 2, 2);
          }
        }
      }
    }
    ctx.globalCompositeOperation = "source-over";
    ctx.strokeStyle = "rgb(255 255 255 / 10%)";
    for (let i = 1; i < 4; i++) {
      ctx.beginPath();
      ctx.moveTo((i * W) / 4, 0);
      ctx.lineTo((i * W) / 4, H);
      ctx.stroke();
    }
    const share = (n) => `${((100 * n) / (w * h)).toFixed(1)}%`;
    panel.querySelector("[data-crushed]").textContent = `Crushed ${share(crushed)}`;
    panel.querySelector("[data-blown]").textContent = `Blown ${share(blown)}`;
  };
  shown.addEventListener("load", drawScope);

  panel.querySelectorAll("[data-scope]").forEach((button, _, all) =>
    button.addEventListener("click", () => {
      scope = button.dataset.scope;
      all.forEach((b) => b.classList.toggle("on", b === button));
      drawScope();
    }),
  );
  panel.querySelectorAll("[data-zoom-to]").forEach((button, _, all) =>
    button.addEventListener("click", () => {
      zoomed.style.scale = button.dataset.zoomTo;
      all.forEach((b) => b.classList.toggle("on", b === button));
    }),
  );
  panel.querySelectorAll("[data-test]").forEach((button, i, all) =>
    button.addEventListener("click", () => {
      shown.src = button.dataset.test;
      all.forEach((b) => b.classList.toggle("on", b === button));
      panel.querySelectorAll("[data-test-no]").forEach((el) => (el.textContent = i + 1));
    }),
  );
  const guides = panel.querySelector("[data-guides]");
  guides.addEventListener("click", () => {
    zoomed.classList.toggle("guides-on");
    guides.classList.toggle("on", zoomed.classList.contains("guides-on"));
  });
  return { stop() {}, shown: drawScope };
}

function moco(panel) {
  const keys = drawLane(panel.querySelector(".axis-lane"), { frames: 72, height: 71, scale: 53, colored: false });
  const image = panel.querySelector("[data-focus]");
  const value = panel.querySelector("[data-focus-value]");
  // The live view sharpens as the focus nears where it was set, at 80%.
  const focus = (frame) => {
    const v = lookAt(keys, frame)[1];
    image.style.filter = `blur(${(Math.abs(v - 80) / 14).toFixed(2)}px)`;
    value.textContent = `${Math.round(v)}%`;
  };
  focus(10);
  return player(panel, {
    count: 16,
    start: 10,
    show(frame) {
      setFrame(panel, frame, 16);
      focus(frame);
    },
  });
}

function animation(panel) {
  const box = panel.querySelector("[data-player]");
  const frames = JSON.parse(box.dataset.sequence);
  const shown = box.querySelector("[data-shown]");
  const thumbs = [...panel.querySelectorAll("[data-thumb]")];
  const liveThumb = panel.querySelector(".thumb.live");
  const rows = [...panel.querySelectorAll("[data-xs-row]")];
  const mark = (frame) => {
    thumbs.forEach((t, i) => t.classList.toggle("now", i === frame - 1));
    liveThumb.classList.toggle("on", !frame);
    rows.forEach((r) => r.classList.toggle("now", Number(r.dataset.xsRow) === frame));
    box.classList.toggle("live", !frame);
  };
  const live = () => {
    shown.src = frames[frames.length - 1];
    mark(0);
    setFrame(panel, frames.length + 1, frames.length);
  };
  const ready = preloader(frames);
  const play = player(panel, {
    count: frames.length,
    ready,
    show(frame) {
      shown.src = frames[frame - 1];
      mark(frame);
      setFrame(panel, frame, frames.length);
    },
    done: () => setTimeout(() => !panel.classList.contains("playing") && live(), 700),
  });
  panel.querySelector("[data-live]").addEventListener("click", () => {
    play.stop();
    live();
  });
  thumbs.forEach((thumb, i) =>
    thumb.addEventListener("click", () => {
      play.stop();
      play.set(i + 1);
      shown.src = frames[i];
      mark(i + 1);
      setFrame(panel, i + 1, frames.length);
    }),
  );
  const toggle = (selector, offClass) => {
    const button = panel.querySelector(selector);
    button.addEventListener("click", () => {
      const on = button.getAttribute("aria-pressed") !== "true";
      button.setAttribute("aria-pressed", on);
      button.classList.toggle("on", on);
      button.classList.toggle("plain", !on);
      box.classList.toggle(offClass, offClass.endsWith("-off") ? !on : on);
    });
  };
  toggle("[data-onion]", "onion-off");
  toggle("[data-drawings]", "drawings-off");
  toggle("[data-guides]", "guides-on");
  const flash = box.querySelector(".flash");
  panel.querySelector("[data-capture]").addEventListener("click", () => {
    if (reducedMotion.matches) return;
    flash.classList.remove("go");
    void flash.offsetWidth;
    flash.classList.add("go");
  });
  live();
  return { stop: play.stop, shown: ready };
}

function exportTab(panel, app) {
  const box = panel.querySelector("[data-player]");
  const frames = JSON.parse(box.dataset.sequence);
  const shown = box.querySelector("[data-shown]");
  const head = panel.querySelector("[data-strip-head]");
  const crumb = panel.querySelector(".crumb");
  const first = crumb.innerHTML;
  const sound = Number(box.dataset.soundFrames);
  const ready = preloader(frames);
  const play = player(panel, {
    count: frames.length,
    ready,
    sound: tune(app)(0, sound),
    show(frame) {
      shown.src = frames[frame - 1];
      setFrame(panel, frame, frames.length);
      head.style.setProperty("--at", (frame - 1) / frames.length);
      crumb.innerHTML =
        frame > sound ? `<span class="dim">2.1</span>&ensp;EXT. NEON CITY - NIGHT&ensp;/&ensp;Hover car&ensp;·&ensp;Take 1` : first;
    },
  });
  panel.querySelectorAll("[data-format]").forEach((button, _, all) =>
    button.addEventListener("click", () => {
      all.forEach((b) => b.classList.toggle("on", b === button));
      const original = button.dataset.format === "original";
      panel.querySelector('[data-format-view="original"]').hidden = !original;
      panel.querySelector('[data-format-view="scaled"]').hidden = original;
    }),
  );
  return { stop: play.stop, shown: ready };
}

/** The window keeps the program's proportions at any width. */
function zoomToFit(app) {
  const frame = app.parentElement;
  const fit = () => app.style.setProperty("--app-scale", frame.clientWidth / 1440);
  new ResizeObserver(fit).observe(frame);
  fit();
}

export function startApp() {
  const app = document.querySelector("[data-app]");
  if (!app) return;
  zoomToFit(app);
  app.querySelectorAll("[data-curve-toggle]").forEach((button) => {
    button.addEventListener("click", () => {
      const minimized = button.closest(".curve-editor").classList.toggle("minimized");
      button.setAttribute("aria-expanded", String(!minimized));
    });
  });
  const tabs = {
    direct: direct,
    audio: audio,
    lighting: lighting,
    cinematography: cinematography,
    moco: moco,
    animation: animation,
    export: exportTab,
  };
  const parts = [];
  for (const [key, start] of Object.entries(tabs)) {
    const panel = app.querySelector(`#panel-${key}`);
    if (!panel) continue;
    const part = start(panel, app) || {};
    parts.push({ panel, part });
  }
  // A tab that is left stops playing, and one that is shown loads its
  // frames ahead of playing them.
  const seen = new Set();
  const update = () =>
    parts.forEach(({ panel, part }) => {
      if (panel.hidden) part.stop?.();
      else if (!seen.has(panel)) {
        seen.add(panel);
        part.shown?.();
      }
    });
  new MutationObserver(update).observe(app, { attributes: true, attributeFilter: ["hidden"], subtree: true });
  const visible = new IntersectionObserver((entries) => {
    if (entries.some((e) => e.isIntersecting)) {
      update();
      visible.disconnect();
      warmOtherTabs(app);
    }
  });
  visible.observe(app);
}

/**
 * Fetches the pictures of the tabs not shown yet, once the page has
 * loaded and the browser is idle, so a tab picked later shows at once
 * rather than blank while its pictures load. Their frames for playing are
 * still only decoded when their tab is shown.
 */
function warmOtherTabs(app) {
  const idle = window.requestIdleCallback || ((run) => setTimeout(run, 200));
  const warm = () =>
    idle(() =>
      app.querySelectorAll('img[loading="lazy"]').forEach((image) => {
        image.loading = "eager";
      }),
    );
  if (document.readyState === "complete") warm();
  else window.addEventListener("load", warm, { once: true });
}
