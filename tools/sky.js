// The Settings window's background, made once from the wallpaper: node tools/sky.js
// settings/bg.jpg -> settings/sky.jpg: the picture's sky and peaks, blurred here because a page can't
// afford a blur (backdrop-filter does nothing in the app, filter: blur is CPU work: T7, P3), and with the bright parts held
// down (a soft shoulder at KNEE), so light text stays readable on it. A little seeded grain keeps the dark gradient from
// banding. Same input, same file.
const fs = require("fs");
const path = require("path");
const root = path.join(__dirname, "..");
const { chromium } = require(process.env.PLAYWRIGHT || path.join(root, "tests", "node_modules", "playwright"));

const OUT = { w: 960, h: 636 };     // the 1360 x 900 window's shape; only soft shapes, so it needn't be its size
const CROP_X = 0.04;                // of the wallpaper's width off each side: the blur's margin stays in the photo
const BLUR = 56;                    // px at OUT's size
const KNEE = 62, TOP = 88;          // the brightest channel: from KNEE on it eases toward TOP, keeping its hue
const GRAIN = 1.6, QUALITY = 0.88;

(async () => {
  const src = "data:image/jpeg;base64," + fs.readFileSync(path.join(root, "settings", "bg.jpg")).toString("base64");
  const b = await chromium.launch();
  const p = await b.newPage();
  const url = await p.evaluate(async ({ src, OUT, CROP_X, BLUR, KNEE, TOP, GRAIN, QUALITY }) => {
    const img = new Image();
    img.src = src;
    await img.decode();
    const m = BLUR * 3, wide = document.createElement("canvas");
    wide.width = OUT.w + 2 * m; wide.height = OUT.h + 2 * m;
    const sw = Math.min(img.width * (1 - 2 * CROP_X), img.height * OUT.w / (OUT.h + m)), k = sw / OUT.w, sx = (img.width - sw) / 2;   // (a flat picture: its whole height)
    // the photo under its top row stretched upward: the blur's margin over the crop, which starts at the photo's top
    const full = document.createElement("canvas");
    full.width = wide.width; full.height = wide.height;
    const g = full.getContext("2d");
    g.drawImage(img, sx - m * k, 0, sw + 2 * m * k, 4, 0, 0, full.width, m + 1);
    g.drawImage(img, sx - m * k, 0, sw + 2 * m * k, (OUT.h + m) * k, 0, m, full.width, OUT.h + m);
    const w = wide.getContext("2d");
    w.filter = `blur(${BLUR}px)`;
    w.drawImage(full, 0, 0);
    const c = document.createElement("canvas");
    c.width = OUT.w; c.height = OUT.h;
    const x = c.getContext("2d", { willReadFrequently: true });
    x.drawImage(wide, -m, -m);
    const d = x.getImageData(0, 0, OUT.w, OUT.h), a = d.data;
    let seed = 7;
    const rnd = () => ((seed = (seed * 16807) % 2147483647) / 2147483647 - 0.5) * 2 * GRAIN;
    for (let i = 0; i < a.length; i += 4) {
      const hi = Math.max(a[i], a[i + 1], a[i + 2]), n = rnd();
      const f = hi > KNEE ? (KNEE + (TOP - KNEE) * (1 - Math.exp(-(hi - KNEE) / (TOP - KNEE)))) / hi : 1;
      a[i] = a[i] * f + n; a[i + 1] = a[i + 1] * f + n; a[i + 2] = a[i + 2] * f + n;
    }
    x.putImageData(d, 0, 0);
    return c.toDataURL("image/jpeg", QUALITY);
  }, { src, OUT, CROP_X, BLUR, KNEE, TOP, GRAIN, QUALITY });
  const out = path.join(root, "settings", "sky.jpg");
  fs.writeFileSync(out, Buffer.from(url.split(",")[1], "base64"));
  console.log("wrote", path.relative(root, out), fs.statSync(out).size, "bytes");
  await b.close();
})().catch((e) => { console.error(e); process.exit(1); });
