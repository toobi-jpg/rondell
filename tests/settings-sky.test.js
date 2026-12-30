// Settings' window on the blurred sky: opaque in both appearances, the picture real and small, the Rings canvas on the
// sharp photo, inks readable on the sky's brightest part. node tests/settings-sky.test.js
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const settingsPage = require("./lib/settings-page");
const root = path.join(__dirname, "..");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };

(async () => {
  const sky = path.join(root, "settings", "sky.jpg");
  ok(fs.existsSync(sky) && fs.statSync(sky).size < 150 * 1024, "sky.jpg is there and under 150 KB");
  ok(/"html", "js", "css", "woff2", "jpg"/.test(fs.readFileSync(path.join(root, "build.rs"), "utf8")), "build.rs builds .jpg files of settings into the exe");
  const css = fs.readFileSync(path.join(root, "settings", "settings.css"), "utf8");
  ok(!/--mock-glass/.test(css), "no faked glass");
  ok(!/\.app[^{}]*\{[^}]*(animation|backdrop-filter|[^-]filter:)/.test(css), "no blur or animation on the window's background");

  const browser = await launch(chromium);
  const errors = [];
  const { open } = settingsPage(browser, errors, path.join(__dirname, "out"));
  for (const mode of ["dark", "light"]) {
    const p = await open({ settings: { ...settingsPage.stock(), appearance: mode } });
    const got = await p.evaluate(async (data) => {
      const app = getComputedStyle(document.querySelector(".app")), main = getComputedStyle(document.querySelector(".rb-main"));
      const served = new Image(); served.src = "sky.jpg"; await served.decode();
      const img = new Image(); img.src = data; await img.decode();   // (from file:// the served one taints the canvas)
      const r = document.querySelector(".app").getBoundingClientRect();
      // the sky's brightest row under the veil, then the inks on it
      const c = document.createElement("canvas"); c.width = img.width; c.height = img.height;
      const x = c.getContext("2d"); x.drawImage(img, 0, 0);
      const d = x.getImageData(0, 0, c.width, c.height).data;
      const parse = (s) => s.match(/[\d.]+/g).map(Number);
      const lin = (v) => (v /= 255) <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
      const lum = ([a, b, cc]) => 0.2126 * lin(a) + 0.7152 * lin(b) + 0.0722 * lin(cc);
      const cr = (u, w) => (Math.max(lum(u), lum(w)) + 0.05) / (Math.min(lum(u), lum(w)) + 0.05);
      const probe = document.createElement("i"); document.querySelector(".side").append(probe);
      const ink = (t) => { probe.style.color = `var(${t})`; return parse(getComputedStyle(probe).color); };
      probe.style.background = "var(--sky-veil)"; const veil = parse(getComputedStyle(probe).backgroundColor); probe.style.background = "";
      const inks = { t1: ink("--t1"), t2: ink("--t2"), t3: ink("--t3") };
      let least = { t1: 99, t2: 99, t3: 99 };
      for (let i = 0; i < d.length; i += 4 * 97) {
        const under = [0, 1, 2].map((k) => veil[k] * veil[3] + d[i + k] * (1 - veil[3]));
        for (const t in inks) least[t] = Math.min(least[t], cr(inks[t], under));
      }
      probe.remove();
      return { image: app.backgroundImage, color: app.backgroundColor, covers: r.width === innerWidth || document.body.classList.contains("mock"), natural: served.naturalWidth, least, sideColor: getComputedStyle(document.querySelector(".side")).backgroundColor,
        main: main.backgroundImage, scheme: main.colorScheme, mainColor: main.backgroundColor, photo: /bg\.jpg/.test(main.backgroundImage),
        pill: getComputedStyle(document.querySelector(".ring-stage .rpill")).backgroundImage };
    }, "data:image/jpeg;base64," + fs.readFileSync(sky).toString("base64"));
    ok(/linear-gradient/.test(got.image) && /sky\.jpg/.test(got.image), `${mode}: the window is the veil over sky.jpg: ` + got.image);
    ok(got.color === "rgb(29, 59, 63)", `${mode}: opaque while the picture loads, nothing shows through: ` + got.color);
    ok(got.natural > 0, `${mode}: the mock serves sky.jpg`);
    ok(got.photo && got.scheme === "dark" && got.mainColor === "rgb(29, 59, 63)", `${mode}: the Rings canvas is the sharp photo, dark, its teal until it loads: ` + JSON.stringify([got.main, got.mainColor]));
    ok(got.pill === "none", `${mode}: a pill is only its tint, so the photo shows through: ` + got.pill);
    ok(got.least.t1 >= 7 && got.least.t2 >= 4.5 && got.least.t3 >= 4.5, `${mode}: the inks hold 4.5:1 on the veiled sky's worst pixel: ` + JSON.stringify(got.least));
    // the gesture recorder hides the page, so its own background is all there is above the desktop
    const full = await p.evaluate(() => {
      openModal({ title: "x", body: h("div"), full: true });
      const b = getComputedStyle(document.querySelector(".backdrop.full"));
      return { image: b.backgroundImage, color: b.backgroundColor, animation: b.animationName, hidden: getComputedStyle(document.querySelector(".app")).visibility };
    });
    ok(full.hidden === "hidden" && /sky\.jpg/.test(full.image) && full.color === "rgb(29, 59, 63)" && full.animation === "none", `${mode}: the full-screen dialog is opaque on the sky from its first frame: ` + JSON.stringify(full));
    await p.close();
  }
  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})();
