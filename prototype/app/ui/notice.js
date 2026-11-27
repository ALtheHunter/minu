// The notice before a break. The app passes window.__MINU_NOTICE__:
// endAt (when the break starts, Unix time in ms), total (seconds),
// lang ("en" or "fa"), opacity (0.2 to 1).

const config = window.__MINU_NOTICE__ ?? {
  endAt: Date.now() + 10_000,
  total: 10,
  lang: "en",
  opacity: 0.88,
};

async function main() {
  const strings = await fetch(`i18n/${config.lang}.json`).then((r) => r.json());
  const numbers = new Intl.NumberFormat(config.lang);
  const root = document.documentElement;
  root.lang = config.lang;
  root.dir = strings._dir ?? "ltr";
  root.style.setProperty("--alpha", String(config.opacity));

  const text = document.getElementById("text");
  const fill = document.getElementById("fill");
  const template = strings["notice.text"] ?? "Break in {seconds} s";
  const update = () => {
    const left = Math.max(0, config.endAt - Date.now());
    const seconds = Math.ceil(left / 1000);
    text.textContent = template.replace("{seconds}", numbers.format(seconds));
    fill.style.transform = `scaleX(${Math.min(1, left / (config.total * 1000))})`;
  };
  update();
  setInterval(update, 200);
  document.body.classList.add("visible");
}

main().catch((error) => console.error(error));
