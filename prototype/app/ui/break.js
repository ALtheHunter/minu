// Break window. The app passes its settings in window.__MINU_BREAK__:
// endAt (Unix time in ms), total (seconds), lang ("en" or "fa"), primary (bool).

const { invoke } = window.__TAURI__.core;
const config = window.__MINU_BREAK__ ?? {
  endAt: Date.now() + 20_000,
  total: 20,
  lang: "en",
  primary: true,
};
const RING_LENGTH = 2 * Math.PI * 52; // the circle's radius is 52 in break.html

async function main() {
  const strings = await fetch(`i18n/${config.lang}.json`).then((r) => r.json());
  const numbers = new Intl.NumberFormat(config.lang);
  const t = (key, values = {}) =>
    (strings[key] ?? key).replace(/\{(\w+)\}/g, (_, name) =>
      typeof values[name] === "number" ? numbers.format(values[name]) : (values[name] ?? ""),
    );

  const root = document.documentElement;
  root.lang = config.lang;
  root.dir = strings._dir ?? "ltr";
  document.title = t("brand");
  for (const element of document.querySelectorAll("[data-i18n]")) {
    element.textContent = t(element.dataset.i18n);
  }

  const count = document.getElementById("count");
  const progress = document.getElementById("progress");
  const secondsLeft = document.getElementById("seconds-left");
  progress.style.strokeDasharray = RING_LENGTH;
  const update = () => {
    const left = Math.max(0, config.endAt - Date.now());
    const seconds = Math.ceil(left / 1000);
    count.textContent = numbers.format(seconds);
    secondsLeft.textContent = t("break.seconds_left", { seconds });
    progress.style.strokeDashoffset = RING_LENGTH * (1 - left / (config.total * 1000));
  };
  update();
  setInterval(update, 250);

  document.getElementById("skip").addEventListener("click", () => invoke("skip_break"));
  document.getElementById("postpone").addEventListener("click", () => invoke("postpone_break"));
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape") invoke("skip_break");
  });

  document.querySelector("main").classList.add("visible");
  // The content is in place: the app may show this window now.
  invoke("break_ready");
}

main().catch((error) => {
  console.error(error);
  invoke("break_ready");
});
