// Break window. The app passes its settings in window.__MINU_BREAK__:
// total (seconds), lang ("en" or "fa"), primary (bool), and the look:
// style ("fullscreen" or "window"), transparent (bool: the window is),
// opacity (0 to 1), fade ("none", "fade", or "zoom"), fadeMs, scene
// ("none" or "bubbles"), blur (bool).
//
// The countdown starts only when the app calls window.minuStartCountdown,
// once every break window is on screen and has faded in. Until then the full
// time shows, so a slow start or a fade never shortens the break.

const { invoke } = window.__TAURI__.core;
const config = {
  total: 20,
  lang: "en",
  primary: true,
  style: "fullscreen",
  transparent: false,
  opacity: 1,
  fade: "none",
  fadeMs: 600,
  scene: "none",
  blur: false,
  ...window.__MINU_BREAK__,
};
const RING_LENGTH = 2 * Math.PI * 52; // the circle's radius is 52 in break.html
const BUBBLES = 18;

const root = document.documentElement;
const stage = document.getElementById("screen");
const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");

applyLook();

// The app shows the window, then calls this: fade in and start the scene.
window.minuShow = () => {
  if (root.classList.contains("shown")) return;
  // Read the style first, so a fade starts from fully see-through.
  void getComputedStyle(stage).opacity;
  root.classList.add("shown");
};

// The break is over: fade out. The app closes the window afterwards.
window.minuHide = () => root.classList.add("leaving");

// A safety net: if the call to minuShow ever got lost, the screen must not
// stay invisible once the window is on screen.
document.addEventListener("visibilitychange", () => {
  if (!document.hidden) setTimeout(window.minuShow, 400);
});

function applyLook() {
  root.classList.add(`style-${config.style}`);
  if (config.transparent) {
    root.style.setProperty("--alpha", String(config.opacity));
    if (config.opacity < 1) {
      root.classList.add("see-through");
      // Blur already calms what is behind, so it needs less shade.
      const scrim = Math.min(0.6, Math.max(0, 0.75 - config.opacity)) * (config.blur ? 0.5 : 1);
      root.style.setProperty("--scrim", scrim.toFixed(2));
    }
  }
  if (config.fade !== "none") {
    root.classList.add("fading", `fade-${config.fade}`);
    root.style.setProperty("--fade-ms", `${config.fadeMs}ms`);
  }
  if (config.scene === "bubbles") buildBubbles();
  if (config.style === "window") {
    // Drag the window by its background; the edges resize it.
    stage.addEventListener("mousedown", (event) => {
      if (event.button === 0 && !event.target.closest("button")) invoke("drag_break_window");
    });
  }
}

// Bubbles spread evenly across the screen, with fixed pseudo-random sizes and
// speeds, so every break looks calm and balanced. Negative delays start each
// one partway up, so the screen is never empty.
function buildBubbles() {
  const scene = document.getElementById("scene");
  const random = (i, salt) => {
    const x = Math.sin((i + 1) * 12.9898 + salt * 78.233) * 43758.5453;
    return x - Math.floor(x);
  };
  for (let i = 0; i < BUBBLES; i++) {
    const size = 2.5 + random(i, 1) ** 2 * 10; // vmin: mostly small, a few large
    const duration = 16 + random(i, 2) * 14; // seconds to rise
    const bubble = document.createElement("div");
    bubble.className = "bubble";
    bubble.style.setProperty("--size", `${size.toFixed(2)}vmin`);
    bubble.style.setProperty("--x", `${(((i + 0.5) / BUBBLES) * 100 + (random(i, 3) - 0.5) * 8).toFixed(2)}%`);
    bubble.style.setProperty("--duration", `${duration.toFixed(1)}s`);
    bubble.style.setProperty("--delay", `${(-random(i, 4) * duration).toFixed(1)}s`);
    bubble.style.setProperty("--sway", `${(4 + random(i, 5) * 4).toFixed(1)}s`);
    bubble.style.setProperty("--peak", (0.95 - size / 25).toFixed(2)); // large ones fainter
    const body = document.createElement("div");
    body.className = "bubble-body";
    bubble.append(body);
    scene.append(bubble);
  }
  root.classList.add("scene-on");
}

async function main() {
  const strings = await fetch(`i18n/${config.lang}.json`).then((r) => r.json());
  const numbers = new Intl.NumberFormat(config.lang);
  const t = (key, values = {}) =>
    (strings[key] ?? key).replace(/\{(\w+)\}/g, (_, name) =>
      typeof values[name] === "number" ? numbers.format(values[name]) : (values[name] ?? ""),
    );

  root.lang = config.lang;
  root.dir = strings._dir ?? "ltr";
  document.title = t("brand");
  for (const element of document.querySelectorAll("[data-i18n]")) {
    element.textContent = t(element.dataset.i18n);
  }

  const count = document.getElementById("count");
  const progress = document.getElementById("progress");
  const secondsLeft = document.getElementById("seconds-left");
  const total = config.total * 1000;
  progress.style.strokeDasharray = RING_LENGTH;
  let endAt = null; // Unix time in ms, once the countdown runs
  const update = () => {
    // During a fade in, the end is more than the full time away: hold it.
    const left = endAt === null ? total : Math.min(total, Math.max(0, endAt - Date.now()));
    const seconds = Math.ceil(left / 1000);
    count.textContent = numbers.format(seconds);
    secondsLeft.textContent = t("break.seconds_left", { seconds });
    progress.style.strokeDashoffset = RING_LENGTH * (1 - left / total);
  };
  update();
  setInterval(update, 250);
  window.minuStartCountdown = (at) => {
    if (endAt === null) {
      endAt = at;
      update();
    }
  };

  document.getElementById("skip").addEventListener("click", () => invoke("skip_break"));
  document.getElementById("postpone").addEventListener("click", () => invoke("postpone_break"));
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape") invoke("skip_break");
  });

  document.querySelector("main").classList.add("visible");
  // The content is in place: the app may show this window now.
  invoke("break_ready", { info: pageInfo() });
}

// For the app's log: what this page chose.
function pageInfo() {
  const motion = reducedMotion.matches ? "reduced" : "full";
  const scene = config.scene === "none" ? "none" : `${config.scene}${reducedMotion.matches ? "(off)" : ""}`;
  return `scene=${scene} motion=${motion} viewport=${innerWidth}x${innerHeight}@${devicePixelRatio}`;
}

main().catch((error) => {
  console.error(error);
  invoke("break_ready", { info: `error=${error}` });
});
