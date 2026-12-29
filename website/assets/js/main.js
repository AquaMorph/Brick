// The website's small delights (B21): Buddy hops as on About Brick, the
// home page's drawing of the program works, screenshots open full size,
// the download page finds the visitor's computer, and the footer counts
// the frames spent on the page.

import { startApp } from "./app.js";
import { IDLE, POKED, startAct } from "./buddy.js";
import { startEgg } from "./eggs.js";
import { startFlasher } from "./flasher.js";

const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");

// Buddy hops a drawing at a time at 12 drawings a second, with the two
// drawings before as onion skins (F16). Now and then it does a surprise
// instead: one of the moves below, which move the logo whole, or an act
// that moves its parts (buddy.js). Either way it ends as the logo
// (docs/branding.md).
const DRAWING = 1000 / 12;

/** A hop as [x, y] places in fractions of Buddy's size, one a drawing. */
function hop(height = 0.32, drawings = 8, side = 0) {
  const path = [];
  for (let i = 0; i <= drawings; i++) {
    const t = i / drawings;
    path.push([side * Math.sin(Math.PI * t) * 0.5, -height * 4 * t * (1 - t)]);
  }
  return path;
}

const MOVES = {
  HopHop: () => [...hop(0.12, 4), ...hop(0.12, 4), ...hop(0.4, 10)],
  Shuffle: () => [...hop(0.22, 6, 0.3), ...hop(0.22, 6, -0.3)],
  Shiver: () => [0.02, -0.02, 0.02, -0.02, 0.015, -0.015, 0.01, -0.01, 0].map((x) => [x, 0]),
};

/** Does one of the surprises `names`, other than the last this Buddy did. */
function surprise(buddy, names) {
  if (buddy.dataset.busy) return;
  const fresh = names.filter((name) => name !== buddy.dataset.surprise);
  const name = fresh[Math.floor(Math.random() * fresh.length)];
  buddy.dataset.surprise = name;
  if (MOVES[name]) animate(buddy, MOVES[name]());
  else perform(buddy, name);
}

/** Does the act `name`, a drawing at a time. */
function perform(buddy, name) {
  if (buddy.dataset.busy) return;
  buddy.dataset.busy = "1";
  const next = startAct(buddy, name);
  const timer = setInterval(() => {
    if (next()) return;
    clearInterval(timer);
    delete buddy.dataset.busy;
    buddy.dispatchEvent(new Event("landed"));
  }, DRAWING);
}

function animate(buddy, path) {
  if (buddy.dataset.busy) return;
  buddy.dataset.busy = "1";
  buddy.classList.add("hopping");
  const layers = [
    buddy.querySelector(".buddy-now"),
    buddy.querySelector(".buddy-skin-1"),
    buddy.querySelector(".buddy-skin-2"),
  ];
  const size = buddy.offsetWidth;
  let frame = 0;
  const place = (layer, [x, y]) => {
    layer.style.setProperty("--x", `${(x * size).toFixed(1)}px`);
    layer.style.setProperty("--y", `${(y * size).toFixed(1)}px`);
  };
  const timer = setInterval(() => {
    // The onion skins trail behind, and every layer rests on the last
    // drawing once it is reached.
    const at = (back) => path[Math.min(path.length - 1, Math.max(0, frame - back))];
    layers.forEach((layer, back) => place(layer, at(back)));
    frame++;
    if (frame >= path.length + 2) {
      clearInterval(timer);
      layers.forEach((layer) => place(layer, [0, 0]));
      buddy.classList.remove("hopping");
      delete buddy.dataset.busy;
      buddy.dispatchEvent(new Event("landed"));
    }
  }, DRAWING);
}

function startBuddies() {
  document.querySelectorAll("[data-buddy]").forEach((buddy) => {
    let clicks = 0;
    let landed = 0;
    buddy.addEventListener("landed", () => (landed = Date.now()));
    buddy.addEventListener("click", () => {
      // On the 404 page, looking for the missing frame works without a hop.
      if (reducedMotion.matches && buddy.closest("[data-outtakes]")) return;
      if (buddy.dataset.busy) return;
      // Clicks count as in a row until a while after Buddy lands.
      clicks = Date.now() - landed < 1600 ? clicks + 1 : 1;
      // Every fourth is a surprise, and every twelfth makes Buddy dizzy.
      if (clicks % 12 === 0) surprise(buddy, ["Dizzy"]);
      else if (clicks % 4 === 0) surprise(buddy, POKED);
      else animate(buddy, hop());
    });
    // The docs search tells its Buddy what to do.
    if (reducedMotion.matches || buddy.closest(".search-buddy")) return;
    // Hops when it comes into view, and does a surprise after standing
    // still a while.
    const seen = new IntersectionObserver((entries) => {
      if (entries.some((e) => e.isIntersecting)) {
        setTimeout(() => animate(buddy, hop()), 350);
        seen.disconnect();
      }
    });
    seen.observe(buddy);
    const idle = () => {
      setTimeout(() => {
        if (!document.hidden) surprise(buddy, IDLE);
        idle();
      }, 25000 + Math.random() * 35000);
    };
    idle();
  });
}

// A click on the dotted trail cuts to the simulated camera's Moon Base.
// The footer and 404 Buddies advance their lines one click at a time.
// On a holiday its scene has the trail's place (eggs.js).
function startOuttakes() {
  const trail = startEgg(DRAWING, reducedMotion.matches) ? null : document.querySelector(".hop-trail");
  trail?.addEventListener("click", () => {
    if (trail.classList.contains("playing")) return;
    trail.classList.add("playing");
    setTimeout(() => trail.classList.remove("playing"), 2000);
  });

  document.querySelectorAll("[data-outtakes]").forEach((root) => {
    const takes = root.querySelector(".takes");
    root.querySelector("button").addEventListener("click", () => {
      takes.append(takes.firstElementChild);
    });
  });
}

// The home page's tabs, picked with the tab bar of its drawing of the
// program, as the program's tab bar picks them.
function startTabs() {
  document.querySelectorAll("[data-tabs]").forEach((root) => {
    const tabs = [...root.querySelectorAll('[role="tab"]')];
    const pick = (tab, focus, from = 0) => {
      tabs.forEach((t) => {
        const on = t === tab;
        t.setAttribute("aria-selected", on);
        t.tabIndex = on ? 0 : -1;
        const panel = t.getAttribute("aria-controls");
        const shown = document.getElementById(panel);
        shown.hidden = !on;
        // The new tab slides in from the side it was stepped to.
        if (on && from && !reducedMotion.matches) {
          shown.style.setProperty("--from", `${from * 28}px`);
          shown.classList.remove("sliding");
          void shown.offsetWidth;
          shown.classList.add("sliding");
        }
        const caption = root.querySelector(`[data-caption="${panel}"]`);
        if (caption) caption.hidden = !on;
      });
      if (focus) tab.focus();
    };
    const current = () => tabs.findIndex((t) => t.getAttribute("aria-selected") === "true");
    const step = (by) => {
      root.classList.add("picked");
      pick(tabs[(current() + by + tabs.length) % tabs.length], false, by);
    };
    root.querySelectorAll("[data-step]").forEach((button) =>
      button.addEventListener("click", () => step(Number(button.dataset.step))),
    );
    // Sliding the drawing sideways, by touch or by dragging, steps a tab.
    const stage = root.querySelector(".app-stage");
    if (stage) {
      let start = null;
      let slid = false;
      stage.addEventListener("pointerdown", (e) => {
        // The program's own controls take their clicks.
        if (e.button || e.target.closest("button, input")) return;
        start = { x: e.clientX, y: e.clientY };
        slid = false;
      });
      stage.addEventListener("pointermove", (e) => {
        if (!start || slid) return;
        const dx = e.clientX - start.x;
        if (Math.abs(dx) > 48 && Math.abs(dx) > Math.abs(e.clientY - start.y) * 1.5) {
          slid = true;
          step(dx < 0 ? 1 : -1);
        }
      });
      const end = () => (start = null);
      stage.addEventListener("pointerup", end);
      stage.addEventListener("pointercancel", end);
      stage.addEventListener("pointerleave", end);
      // A slide that ends on a tab is not a click on it.
      stage.addEventListener(
        "click",
        (e) => {
          if (slid) {
            e.stopPropagation();
            e.preventDefault();
            slid = false;
          }
        },
        true,
      );
    }
    tabs.forEach((tab, i) => {
      tab.addEventListener("click", () => {
        root.classList.add("picked");
        pick(tab);
      });
      tab.addEventListener("pointerenter", () => root.classList.add("picked"));
      tab.addEventListener("keydown", (e) => {
        const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key];
        if (step) {
          e.preventDefault();
          pick(tabs[(i + step + tabs.length) % tabs.length], true, step);
        }
      });
    });
  });
}

// Until a tab of the drawing is picked, a highlight steps across the
// tab bar now and then, two drawings a tab at 12 drawings a second, and
// Buddy hops when it reaches the end, to show the tabs can be clicked.
function startTabHints() {
  if (reducedMotion.matches) return;
  document.querySelectorAll(".hero-shot[data-tabs]").forEach((root) => {
    const tabs = [...root.querySelectorAll('[role="tab"]')];
    const buddy = root.querySelector("[data-buddy]");
    let tours = 0;
    const tour = () => {
      if (root.classList.contains("picked") || document.hidden) return;
      let step = 0;
      const timer = setInterval(() => {
        const at = Math.floor(step / 2);
        tabs.forEach((t, i) => t.classList.toggle("stepped", i === at && !root.classList.contains("picked")));
        step++;
        if (at >= tabs.length) {
          clearInterval(timer);
          if (buddy && !root.classList.contains("picked")) animate(buddy, hop(0.2, 6));
        }
      }, DRAWING);
    };
    const seen = new IntersectionObserver((entries) => {
      if (!entries.some((e) => e.isIntersecting)) return;
      seen.disconnect();
      setTimeout(tour, 1600);
      const again = setInterval(() => {
        if (++tours >= 3 || root.classList.contains("picked")) clearInterval(again);
        else tour();
      }, 9000);
    });
    seen.observe(root);
  });
}

// Screenshots open full size.
function startLightbox() {
  const dialog = document.querySelector(".lightbox");
  if (!dialog || !dialog.showModal) return;
  const image = dialog.querySelector("img");
  document.addEventListener("click", (e) => {
    const link = e.target.closest("[data-zoom]");
    if (!link) return;
    e.preventDefault();
    const shown = link.querySelector("img");
    image.src = link.href;
    image.alt = shown ? shown.alt : "";
    dialog.showModal();
  });
  dialog.addEventListener("click", (e) => {
    if (e.target === dialog || e.target === image) dialog.close();
  });
}

// The download page marks the visitor's computer.
function startDownloads() {
  const platforms = document.querySelectorAll("[data-platform]");
  if (!platforms.length) return;
  const ua = navigator.userAgent;
  const os = /Mac/.test(ua) ? "macos" : /Win/.test(ua) ? "windows" : /Linux|X11/.test(ua) && !/Android/.test(ua) ? "linux" : "";
  platforms.forEach((p) => {
    if (p.dataset.platform === os) {
      p.classList.add("yours");
      p.parentElement.prepend(p);
    }
  });
}

// Copy buttons for commands.
function startCopy() {
  document.querySelectorAll(".copy").forEach((block) => {
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = "Copy";
    button.addEventListener("click", async () => {
      try {
        await navigator.clipboard.writeText(block.querySelector("code").innerText.trim());
        button.textContent = "Copied!";
      } catch {
        button.textContent = "Select it";
      }
      setTimeout(() => (button.textContent = "Copy"), 1600);
    });
    block.append(button);
  });
}

// A click on a heading copies a link to its section.
function startAnchors() {
  document.querySelectorAll(".prose :is(h1, h2, h3)[id]").forEach((heading) => {
    const anchor = heading.querySelector(".anchor");
    if (!anchor) return;
    heading.addEventListener("click", async (event) => {
      if (event.target.closest("a") && event.target !== anchor) return;
      if (String(window.getSelection())) return;
      event.preventDefault();
      const url = new URL(`#${heading.id}`, location.href).href;
      history.replaceState(null, "", url);
      try {
        await navigator.clipboard.writeText(url);
        anchor.dataset.copied = "Link copied";
      } catch {
        anchor.dataset.copied = "Link in address bar";
      }
      clearTimeout(anchor.copiedTimer);
      anchor.copiedTimer = setTimeout(() => delete anchor.dataset.copied, 1600);
    });
  });
}

// The footer's timecode of the time spent on the page, at 24 fps until the
// frame rate is clicked, which steps through the rates Brick supports.
const CLOCK_RATES = [8, 12, 15, 24, 30];
function startClock() {
  const clock = document.querySelector("[data-clock]");
  const frames = document.querySelector("[data-frames]");
  const rate = document.querySelector("[data-fps]");
  if (!clock) return;
  const started = performance.now();
  const pad = (n) => String(n).padStart(2, "0");
  let fps = 24;
  let timer;
  const tick = () => {
    const total = Math.floor(((performance.now() - started) / 1000) * fps);
    const s = Math.floor(total / fps);
    clock.textContent = `${pad(Math.floor(s / 3600))}:${pad(Math.floor(s / 60) % 60)}:${pad(s % 60)}:${pad(total % fps)}`;
    frames.textContent = `${total.toLocaleString("en-US")} frame${total === 1 ? "" : "s"}`;
  };
  const run = () => {
    clearInterval(timer);
    tick();
    timer = setInterval(tick, reducedMotion.matches ? 1000 : 1000 / fps);
  };
  rate?.addEventListener("click", () => {
    fps = CLOCK_RATES[(CLOCK_RATES.indexOf(fps) + 1) % CLOCK_RATES.length];
    rate.textContent = `${fps} fps`;
    run();
  });
  run();
}

// The table of contents marks the section being read.
function startToc() {
  const links = [...document.querySelectorAll(".toc a")];
  if (!links.length) return;
  const byId = new Map(links.map((a) => [decodeURIComponent(a.hash.slice(1)), a]));
  const seen = new IntersectionObserver(
    (entries) => {
      entries.forEach((e) => {
        if (e.isIntersecting) {
          links.forEach((a) => a.classList.remove("current"));
          byId.get(e.target.id)?.classList.add("current");
        }
      });
    },
    { rootMargin: "-80px 0px -70% 0px" },
  );
  document.querySelectorAll(".prose h2[id], .prose h3[id]").forEach((h) => seen.observe(h));
}

startApp();
startBuddies();
startOuttakes();
startTabs();
startTabHints();
startLightbox();
startDownloads();
startCopy();
startAnchors();
startClock();
startToc();

// Fetch only when opened. Keep the index in memory for repeat searches.
function startDocsSearch() {
  const dialog = document.querySelector(".docs-search");
  if (!dialog) return;
  const button = document.querySelector(".search-open");
  const input = dialog.querySelector("input");
  const status = dialog.querySelector('[role="status"]');
  const results = dialog.querySelector(".search-results");
  let index;

  // Buddy looks around while the search loads, and shakes its head once
  // when nothing is found.
  const helper = dialog.querySelector(".search-buddy");
  const buddy = helper.querySelector("[data-buddy]");
  let asked = null;
  let shook = false;
  const act = () => {
    if (!asked || shook || reducedMotion.matches || !buddy.offsetWidth || buddy.dataset.busy) return;
    shook = asked === "ShakeNo";
    perform(buddy, asked);
  };
  const ask = (name) => {
    helper.hidden = !name;
    if (name === asked) return;
    asked = name;
    shook = false;
    act();
  };
  buddy.addEventListener("landed", act);
  dialog.addEventListener("close", () => ask(null));

  const normalize = (s) => s.toLowerCase().replace(/[-–\s]+/g, " ").trim();

  function search() {
    if (!index) return;
    const query = normalize(input.value);
    const terms = query.split(" ");
    const matches = [];
    for (const entry of index) {
      if (!query && entry.heading) continue;
      const title = normalize(entry.heading || entry.page);
      const text = normalize(entry.page + " " + entry.heading + " " + entry.body);
      if (!terms.every((term) => text.includes(term))) continue;
      const score = title === query ? 4 : title.includes(query) ? 3 :
        terms.every((term) => title.includes(term)) ? 2 : text.includes(query) ? 1 : 0;
      matches.push({ entry, score });
    }
    matches.sort((a, b) => b.score - a.score);
    results.replaceChildren();
    status.textContent = !query ? "Browse documentation" : matches.length ?
      `${matches.length} result${matches.length === 1 ? "" : "s"}` : "No results. Try another term.";
    for (const { entry } of matches) {
      const link = document.createElement("a");
      link.href = entry.url;
      const title = document.createElement("strong");
      title.textContent = entry.heading ? entry.page + " › " + entry.heading : entry.page;
      const start = Math.max(0, normalize(entry.body).indexOf(terms[0]) - 36);
      const snippet = entry.body.slice(start, start + 145);
      link.append(title, (start ? "…" : "") + snippet + (start + snippet.length < entry.body.length ? "…" : ""));
      results.append(link);
    }
    results.scrollTop = 0;
    ask(matches.length ? null : "ShakeNo");
  }

  async function open() {
    dialog.showModal();
    input.select();
    if (!index) {
      status.textContent = "Loading documentation…";
      // Most loads are over before Buddy could turn its head.
      const slow = setTimeout(() => dialog.open && ask("LookAround"), 250);
      try {
        const response = await fetch(dialog.dataset.index);
        if (!response.ok) throw new Error();
        index = await response.json();
      } catch {
        status.textContent = "Couldn’t load the docs. Close and reopen search to retry.";
        ask("ShakeNo");
        return;
      } finally {
        clearTimeout(slow);
      }
    }
    search();
  }

  button.hidden = false;
  button.title = /Mac/.test(navigator.platform) ? "Search docs (⌘ K)" : "Search docs (Ctrl K)";
  button.addEventListener("click", open);
  document.addEventListener("keydown", (event) => {
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
      event.preventDefault();
      if (dialog.open) input.select();
      else open();
    }
  });
  input.addEventListener("input", search);
  input.addEventListener("keydown", (event) => {
    if (event.key === "Enter") {
      event.preventDefault();
      results.firstElementChild?.click();
    }
  });
  dialog.addEventListener("keydown", (event) => {
    if (!["ArrowDown", "ArrowUp"].includes(event.key)) return;
    event.preventDefault();
    const down = event.key === "ArrowDown";
    const next = event.target === input ? (down ? results.firstElementChild : results.lastElementChild)
      : (down ? event.target.nextElementSibling : event.target.previousElementSibling);
    (next || input).focus();
  });
  results.addEventListener("click", () => dialog.close());
}

function startCameraChecker() {
  const checker = document.querySelector("#camera-checker");
  if (!checker) return;
  const input = checker.querySelector("input");
  const list = checker.querySelector("details");
  const models = list.querySelector("ul");
  const status = checker.querySelector('[role="status"]');
  const model = (name) => name.toLowerCase().replace(/canon|eos|[^a-z0-9]/g, "").replace("mk", "mark");
  const rows = [...models.children].map((row) => ({
    row,
    names: row.querySelector("strong").textContent.split(" / ").map(model),
  }));
  checker.querySelector("label").hidden = false;
  list.open = false;
  input.addEventListener("input", () => {
    const query = model(input.value);
    let count = 0;
    // Keep exact matches ahead of similarly named models with different limits.
    for (const { row, names } of rows) {
      row.hidden = !names.some((name) => name.includes(query));
      if (names.includes(query)) models.prepend(row);
      else models.append(row);
      if (!row.hidden) count++;
    }
    models.scrollTop = 0;
    list.hidden = count === 0;
    list.open = input.value.trim() !== "";
    status.textContent = !list.open ? "" : count ? `${count} matching model${count === 1 ? "" : "s"}` :
      "No Canon match. Check the model number or a regional name. Support is unknown.";
  });
}

/** The drawing of a controller says what each key does, and its own Fn
 *  and number pad keys change the layer it shows. */
function startPads() {
  for (const pad of document.querySelectorAll("[data-pad]")) {
    const readout = pad.querySelector(".pad-readout");
    const hint = "Point at a key to see what it does.";
    const radio = (name) => pad.querySelector(`input[value="${name}"]`);
    // The tab Fn was pressed on, to go back to.
    let tab = pad.querySelector("input:checked").value;
    const show = (key) => {
      pad.querySelector(".current")?.classList.remove("current");
      key?.classList.add("current");
      readout.textContent = key ? key.dataset.text : hint;
    };
    const changed = () => {
      const { value } = pad.querySelector("input:checked");
      if (value !== "fn") tab = value;
      show(null);
    };
    pad.addEventListener("change", changed);
    pad.addEventListener("pointerover", (event) => {
      const key = event.target.closest(".pad-key");
      if (key) show(key);
    });
    pad.addEventListener("click", (event) => {
      const key = event.target.closest(".pad-key");
      if (!key) return;
      show(key);
      const { go } = key.dataset;
      if (!go) return;
      radio(go === "fn" && radio("fn").checked ? tab : go).checked = true;
      changed();
    });
    show(null);
  }
}

startDocsSearch();
startCameraChecker();
startPads();
startFlasher();
