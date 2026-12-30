// Settings on the mock host, a ring's look in the Edit ring pane: the layouts (the sphere's ball), the open/close
// animation's stage, chips and Duration, the pills' size, Between pills, Sound, Cursor and Picking, each ring its own
// (older files migrated), the pane's layout, and Settings → Theme node tests/settings-ring-look.test.js [out dir]
const path = require("path");
const fs = require("fs");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const { launch } = require("./lib/browser");
const { until, poll, settled, pause, flushSave, answerLeave } = require("./lib/wait");
const settingsPage = require("./lib/settings-page");
const { goSection, editTab, stock } = settingsPage;
// The stock settings as a file where no ring has its own look, sound, pick or cursor: every ring reads the globals'
const flat = () => { const s = stock(); for (const r of s.rings) { delete r.look; delete r.sound; delete r.pick; delete r.hideCursor; } return s; };
const out = process.argv[2] || path.join(__dirname, "out");
const root = path.join(__dirname, "..");
let n = 0;
const ok = (c, m) => { if (!c) { console.error("FAIL: " + m); process.exit(1); } n++; };
const js = require("./lib/settings-source")();
const { sphereRest: jsSphere } = new Function(js.slice(js.indexOf("let sphereMemo"), js.indexOf("/* How the ring opens and closes")) + "; return { sphereRest };")();

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await launch(chromium, { fast: true });
  const errors = [];
  const { open, saved } = settingsPage(browser, errors, out);
  const { page } = settingsPage;
  // For the save an action makes: call it before the action; the function it gives is saved() over the saves made since, so a
  // save from before the action (one that already satisfies the test) can't pass for it. A pending edit is saved first: a flush
  // after the action would carry the action's change in it.
  const savedAfter = async (pg) => {
    await flushSave(pg);
    await poll(() => !pg.__reading, { what: "the logged saves read" });
    const old = new Set(pg.__saves);
    return (test) => saved(pg, (x) => !old.has(x) && test(x));
  };
  let p, s;

  // Rings → Edit ring: the look in the right pane's second tab (no button), as wide as the pill editor's pane; each ring has its own
  p = await open({ settings: flat() });
  await p.setViewportSize({ width: 1360, height: 900 });   // the window's size
  await settled(p);   // the ring refits to it
  await p.waitForSelector(".rb.has-pane > .insp .pane-tabs");
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  await p.waitForSelector(".rb.has-pane > .insp .lk");
  const PANE = ".rb.has-pane > .insp";
  ok(!(await p.$(".look-btn")) && !(await p.$("text=Look of every ring")), "no Look button, no 'Look of every ring'");
  ok((await p.isVisible(`${PANE} .lk`)) && (await p.isVisible(`${PANE} .pane-tabs`)) && !(await p.$(`${PANE} .ins-head, ${PANE} [aria-label='Close']`)), "the pane is open without a button: the tabs on top, no header of its own, no close X");
  const paneText = await p.$eval(`${PANE} .lk`, (e) => e.innerText);
  ok(!/With 7 or 8 pills|Up to 6/.test(paneText) && !(await p.$(`${PANE} .lk .hint, ${PANE} .lk p`)), "no 'With 7 or 8 pills' title and no hint lines in the pane");
  ok((await p.$$eval(`${PANE} .lk-forms .mode-card b`, (e) => e.map((x) => x.textContent))).join() === "Circle,Row,Column,Hexagon,Square,Sphere" && !/Today|Open and close/.test(paneText), "the layout cards stay, untitled; no 'Today' or 'Open and close'");
  const geo = () => p.evaluate(() => {
    const r = (s) => { const b = document.querySelector(s).getBoundingClientRect(); return { l: b.left, t: b.top, r: b.right, b: b.bottom, w: b.width }; };
    const cs = getComputedStyle(document.querySelector(".rb > .insp"));
    return { pane: r(".rb > .insp"), title: r(".rb-title"), fit: r(".ring-fit"), agent: r(".agent"), close: r("#closeBtn"), pad: cs.paddingLeft + " " + cs.paddingTop, gap: cs.rowGap, bl: cs.borderLeftWidth };
  });
  const g0 = await geo();
  ok(g0.pane.w === 348, "the pane is the inspector's 348 px wide: " + g0.pane.w);
  ok(!(await p.$(".rb-top button")) && (await p.$$eval(`${PANE} .lk-foot > button`, (e) => e.map((x) => x.textContent))).join() === "Reset" && await p.isVisible(`${PANE} .lk > .lk-ring:first-child`), "the ring's own controls open the pane, its foot holds only Reset; nothing but the title in the top bar");
  ok(g0.pane.t >= g0.close.b + 4, "and the pane starts below the window's close button");
  ok(g0.fit.r <= g0.pane.l && g0.agent.r <= g0.pane.l, "the ring and the pill builder bar sit left of the pane");
  // The ring is drawn at the real ring's size (never blown up, whatever its widest layout would need), smaller only where its real
  // pills (and 12 px round them, app.rs MARGIN) don't fit between the nav and the pane; every pill stays inside the fit
  const fitNow = () => p.$eval(".ring-fit", (f) => { const st = f.querySelector(".ring-stage"), m = /scale\(([\d.]+)\)/.exec(st.style.transform), b = f.getBoundingClientRect();
    const out = [...st.querySelectorAll(".rpill")].map((e) => e.getBoundingClientRect()).filter((a) => a.left < b.left - 0.5 || a.right > b.right + 0.5 || a.top < b.top - 0.5 || a.bottom > b.bottom + 0.5).length;
    const r = ringReach(ringOrder(curRing()));
    return { s: +m[1], want: Math.max(0.45, Math.min(1, f.clientWidth / (2 * r.x), (f.clientHeight - 20) / (r.up + r.down))), out, stage: st.offsetWidth, wide: f.clientWidth, tall: f.clientHeight, reach: r }; });
  const fit = await fitNow();
  ok(Math.abs(fit.s - fit.want) < 1e-4 && fit.s <= 1 && fit.out === 0, "the ring is drawn at its real size, as far as it fits, and doesn't clip: " + JSON.stringify(fit));
  await p.setViewportSize({ width: 1360, height: 900 });
  await settled(p, ".ring-fit");
  const roomy = await fitNow();
  ok(roomy.s === 1 && roomy.out === 0, "a ring that fits a normal stage is at scale 1: " + JSON.stringify(roomy));
  await p.setViewportSize({ width: 860, height: 760 });
  await settled(p, ".ring-fit");
  const tight = await fitNow();
  ok(tight.s < 1 && Math.abs(tight.s - tight.want) < 1e-4 && tight.out === 0, "too narrow for its real pills, the ring shrinks just enough: " + JSON.stringify(tight));
  await p.setViewportSize({ width: 1160, height: 760 });
  await settled(p, ".ring-fit");
  // Each look's pill edge and shadow, sheen and rim are the native glass's (pure.rs Theme::glass, comp.rs): Clear and Acrylic no
  // edge or shadow, Liquid 5 % and 25 % with its rim and sheen, Flat 0 and 30 %; a hovered pill keeps its inset ring on any of them
  const glassOf = (name) => p.evaluate((name) => {
    const st = document.querySelector(".ring-stage"), el = st.querySelector(".rpill:not(.only)");
    ringGlass(st, false, { name, [name]: themeDefaults(name) });
    const c = getComputedStyle(el), a = getComputedStyle(el, "::after"), hover = document.createElement("div");
    hover.style.boxShadow = st.style.getPropertyValue("--pill-sh") + ", inset 0 0 0 1px red";
    return { edge: c.borderTopColor, shadow: c.boxShadow, sheen: a.backgroundImage, list: !!hover.style.boxShadow };
  }, name);
  const none = "rgba(255, 255, 255, 0)";
  const clearG = await glassOf("clear"), acrylicG = await glassOf("acrylic"), liquidG = await glassOf("liquid"), flatG = await glassOf("flat");
  ok(clearG.edge === none && /^rgba\(0, 0, 0, 0\) 0px 0px 0px/.test(clearG.shadow) && clearG.sheen === "none", "Clear's pills: no edge, shadow or sheen: " + JSON.stringify(clearG));
  ok(acrylicG.edge === none && /^rgba\(0, 0, 0, 0\) 0px 0px 0px/.test(acrylicG.shadow) && acrylicG.sheen === "none", "Acrylic's pills: no edge, shadow or sheen: " + JSON.stringify(acrylicG));
  ok(liquidG.edge === "rgba(255, 255, 255, 0.05)" && /0\.45\) 1px 1px 0px 0px inset/.test(liquidG.shadow) && /rgba\(0, 0, 0, 0\.25\) 0px 10px 30px/.test(liquidG.shadow) && /^linear-gradient\(170deg/.test(liquidG.sheen), "Liquid's pills: 5 % edge, rim, 25 % shadow (sigma 15), the 170° sheen: " + JSON.stringify(liquidG));
  ok(flatG.edge === none && /rgba\(0, 0, 0, 0\.3\) 0px 10px 30px/.test(flatG.shadow) && flatG.sheen === "none", "Flat's pills: no edge, 30 % shadow: " + JSON.stringify(flatG));
  ok([clearG, acrylicG, liquidG, flatG].every((g) => g.list), "--pill-sh stays a list the hovered pill's ring can join");
  // A name cuts where native cuts it: 16 px off each end of the pill (overlay.slint row-in), past the icon and its 8 px
  const cut = await p.evaluate(() => { const el = document.querySelector(".ring-stage .rpill:not(.only)"), t = el.querySelector(".rl"), was = t.textContent;
    t.textContent = "A name far too long for any pill to hold on one line of text"; const w = t.getBoundingClientRect().width / (el.getBoundingClientRect().width / el.offsetWidth); t.textContent = was;
    return [el.offsetWidth, el.querySelector("svg, img").getBoundingClientRect().width, w, getComputedStyle(el).columnGap]; });
  ok(Math.abs(cut[2] - (cut[0] - 56)) < 0.6 && cut[3] === "8px", "a long name fills the pill less 2 x 16, the icon and its gap: " + cut);
  await p.evaluate(() => paintRing());
  const rings = await p.$$eval(".nav-rings .nav-ring", (e) => e.map((x) => x.textContent.trim()));
  ok(rings.length >= 2, "the mock has rings: " + rings);
  const L = (s) => s.rings.map((r) => r.look);
  ok((await p.$$eval(`${PANE} .lk-forms .mode-card b`, (e) => e.map((x) => x.textContent))).join() === "Circle,Row,Column,Hexagon,Square,Sphere", "six layouts");
  ok((await p.textContent(`${PANE} .lk-forms .mode-card[aria-checked='true'] b`)) === "Circle", "Circle by default");
  // Sphere: the same cards, two rows of three; its art is the ball at rest (every pill a disc lying on
  // it, the empty slots dashed ghosts); picked, it is saved as the ring's look.formation and the ring editor keeps the circle
  const forms = await p.$$eval(`${PANE} .lk-forms .mode-card`, (e) => e.map((x) => x.getBoundingClientRect()).map((r) => [Math.round(r.top), Math.round(r.width)]));
  ok(forms.every(([t, w], i) => t === forms[i < 3 ? 0 : 3][0] && w >= 60) && forms[3][0] > forms[0][0], "the six layout cards sit in two rows of three: " + JSON.stringify(forms));
  const spots = () => p.$$eval(".ring-stage .rpill", (e) => e.map((x) => { const r = x.getBoundingClientRect(); return [Math.round(r.left), Math.round(r.top)]; }).join(" "));
  const circleSpots = await spots();
  const art = await p.$eval(`${PANE} .lk-forms .mode-card:has-text('Sphere') svg.art`, (g) => {
    const tilt = (e) => e.getAttribute("transform").match(/[-\d.]+/g).slice(0, 4).map(Number);
    const discs = [...g.querySelectorAll("rect")].map(tilt), ghosts = [...g.querySelectorAll("circle")];
    return [ghosts.length, discs.length, discs.filter((m) => Math.abs(m[0] * m[3] - m[1] * m[2]) < 0.9).length, ghosts.every((c) => c.getAttribute("stroke-dasharray"))];
  });
  const ringN = (await p.$$(".ring-stage .rpill")).length;
  ok(art[1] === 10 && art[0] >= 1 && art[0] === jsSphere(10).filter((d) => d.o > 0).length - 10 && art[2] > 0 && art[3],
    "the Sphere card draws the ball: 10 pills as discs lying on it (some foreshortened) and dashed ghosts on the empty slots it shows: " + art);
  await p.click(`${PANE} .lk-forms .mode-card:has-text('Sphere')`);
  s = await saved(p, (x) => x.rings[0].look && x.rings[0].look.formation === "sphere");
  ok(!!s && s.ringLook.formation === "circle" && (await p.textContent(`${PANE} .lk-forms .mode-card[aria-checked='true'] b`)) === "Sphere", "Sphere is saved as the ring's look.formation");
  // the ring preview draws the ball: the visible slots of the 32, the ring's pills as discs (real icons, the ball's affine on
  // the glass), the rest dashed ghosts; a disc is clickable and opens its pill; the name shows under the ball on hover
  ok((await spots()) !== circleSpots && jsSphere(ringN).length === 32, "the ring preview draws no circle for a sphere");
  const ball = await p.evaluate(() => {
    const st = document.querySelector(".ring-stage"), discs = [...st.querySelectorAll(".rpill.disc")], ghosts = [...st.querySelectorAll(".ghost")];
    return { discs: discs.length, ghosts: ghosts.length, dashed: ghosts.every((g) => getComputedStyle(g).borderTopStyle === "dashed"), icons: discs.filter((d) => d.querySelector("svg, img")).length,
      skew: discs.map((d) => d.querySelector(".dk").style.transform).filter((t) => /matrix/.test(t)).length, labels: discs.some((d) => d.querySelector(".rl")), only: discs.some((d) => d.classList.contains("only")),
      names: discs.map((d) => d.getAttribute("aria-label")), tabs: discs.map((d) => d.tabIndex) };
  });
  const visible = jsSphere(ringN).filter((d) => d.o > 0).length;
  ok(ball.discs === ringN && ball.ghosts === visible - ringN && ball.ghosts >= 10 && ball.dashed && ball.skew === ball.discs && ball.icons === ball.discs && !ball.labels && ball.tabs.every((t) => t === 0),
    "the preview: " + ringN + " real discs among " + (visible - ringN) + " dashed ghosts (the " + visible + " slots in front of the outline), each with its icon and no label: " + JSON.stringify(ball));
  ok(!(await p.$eval(".sph-cap", (c) => c.classList.contains("show"))), "no name under the ball at rest");
  await p.hover(".ring-stage .rpill.disc >> nth=1");
  await p.waitForSelector(".sph-cap.show");
  ok((await p.$eval(".sph-cap", (c) => c.textContent)) === ball.names[1].split(",")[0] && (await p.locator(".ring-stage .rpill.disc").nth(1).evaluate((d) => getComputedStyle(d).scale)) === "1.14", "hovering a disc names it under the ball and makes it 14 % bigger");
  await p.mouse.move(0, 0);
  // Icons only: the sphere is always icons only: the switch is on and locked; the ring's own saved choice stays
  const onlySw = `${PANE} .switch-row:has-text('Icons only') .switch`;
  ok((await p.getAttribute(onlySw, "aria-checked")) === "true" && (await p.$eval(onlySw, (e) => e.disabled)), "on a sphere Icons only shows on and disabled");
  await p.click(".ring-stage .rpill.disc >> nth=0");
  await p.waitForSelector(".ed-back");
  ok((await p.textContent(".ed-top .ed-name")) === ball.names[0].split(",")[0], "clicking a disc opens that pill's editor");
  await p.click(".ed-back");
  await p.waitForSelector(".ring-stage .rpill.disc");
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  await p.waitForSelector(`${PANE} .lk`);
  const sizes = () => p.isVisible(`${PANE} .lk h4:text-is('Pills')`);
  ok(!(await sizes()) && await p.isVisible(`${PANE} .lk h4:text-is('Spacing')`), "a sphere hides the pills' Width and Height (they do nothing there), keeps the distance");
  const notSphere = () => Promise.all([`${PANE} .lk h4:text-is('Open/close animation')`, `${PANE} .lk-motion`, `${PANE} .lk-stage`, `${PANE} .rl-field:has-text('Duration')`,
    `${PANE} .switch-row:has-text('Pick by dragging past')`].map((s) => p.isVisible(s)));
  ok((await notSphere()).every((v) => !v), "a sphere hides the Open/close animation, its Duration and Pick by dragging past (it opens, closes and picks on its own)");
  await p.locator(`${PANE} .lk`).screenshot({ path: path.join(out, "settings-ring-sphere-look.png") });
  await p.locator(`${PANE} .lk-forms`).screenshot({ path: path.join(out, "settings-ring-sphere-card.png") });
  const ps = await open({ settings: s });
  await ps.setViewportSize({ width: 1360, height: 900 });
  await ps.waitForSelector(`${PANE} .pane-tabs`);
  await ps.click(".pane-tabs .seg-b:has-text('Edit ring')");
  await ps.waitForSelector(`${PANE} .lk`);
  ok((await ps.textContent(`${PANE} .lk-forms .mode-card[aria-checked='true'] b`)) === "Sphere", "a saved sphere loads as a sphere");
  await ps.close();
  await p.click(`${PANE} .lk-forms .mode-card:has-text('Column')`);
  s = await saved(p, (x) => x.rings[0].look && x.rings[0].look.formation === "column");
  ok(!!s && s.ringLook.formation === "circle", "a layout is saved on the ring (rg.look), not on the global ringLook");
  ok(await sizes(), "and another layout shows Width and Height again");
  ok(!(await p.$eval(onlySw, (e) => e.disabled)) && (await p.getAttribute(onlySw, "aria-checked")) === "false" && !(await p.$(".ring-stage .rpill.disc, .ring-stage .ghost")),
    "and another layout frees Icons only again, off as the ring had it, and the preview is no ball");
  ok((await notSphere()).every(Boolean), "and the Open/close animation, its Duration and Pick by dragging past again");
  // Open and close: one stage that plays the picked style, a replay button (icon only) and five chips (radios), Spring by default
  const MC = `${PANE} .lk-motion .chip`, CV = `${PANE} .lk-stage .lk-anim`;
  ok((await p.$$eval(MC, (e) => e.map((x) => x.textContent))).join() === "Fade,Spring,Liquid,Frost,Orbit", "five motion chips");
  ok((await p.getAttribute(`${PANE} .lk-motion`, "role")) === "radiogroup" && (await p.$$eval(MC, (e) => e.every((x) => x.getAttribute("role") === "radio"))), "radio semantics");
  ok((await p.textContent(`${MC}[aria-checked='true']`)) === "Spring" && (await p.$$eval(MC, (e) => e.map((x) => x.tabIndex).join())) === "-1,0,-1,-1,-1", "Spring by default, the only tab stop");
  ok(!(await p.$(`${PANE} .lk-motion .mode-card, ${PANE} .lk-motion svg.art`)), "no motion cards");
  const rp = await p.$eval(`${PANE} .lk-stage .icon-btn`, (e) => [e.getAttribute("aria-label"), e.textContent.trim(), e.querySelectorAll("svg").length].join());
  ok((await p.$$(CV)).length === 1 && rp === "Replay,,1", "one stage and an icon-only Replay button: " + rp);
  const lit = (pg) => pg.$$eval(`${CV} .rpill`, (e) => e.filter((x) => +getComputedStyle(x).opacity > 0).length);
  ok((await lit(p)) === 6, "the stage draws the ring: six ring pills");
  ok((await p.getAttribute(CV, "aria-label")) === "Preview of Spring", "the stage names what it shows");
  // hovering or keyboard-focusing a chip previews it without picking; leaving returns to the picked one
  await p.hover(`${MC}:has-text('Frost')`);
  ok((await p.getAttribute(CV, "aria-label")) === "Preview of Frost" && (await p.textContent(`${MC}[aria-checked='true']`)) === "Spring", "hover previews a style, picks nothing");
  await p.mouse.move(0, 0);
  ok((await p.getAttribute(CV, "aria-label")) === "Preview of Spring", "leaving the chips shows the picked style again");
  // keyboard: arrows pick the next chip (saved, as a click does) and move focus to it
  await p.focus(`${MC}[aria-checked='true']`);
  await p.keyboard.press("ArrowRight");
  s = await saved(p, (x) => x.rings[0].look && x.rings[0].look.motion === "liquid");
  ok(!!s && (await p.evaluate(() => document.activeElement.textContent)) === "Liquid" && (await p.getAttribute(CV, "aria-label")) === "Preview of Liquid", "ArrowRight picks Liquid, focus follows, the stage shows it");
  await p.click(`${MC}:has-text('Orbit')`);
  s = await saved(p, (x) => x.rings[0].look && x.rings[0].look.motion === "orbit");
  ok(!!s && s.rings[0].look.formation === "column" && s.ringLook.motion === "spring" && (await p.textContent(`${MC}[aria-checked='true']`)) === "Orbit", "a motion is saved as the ring's look.motion, not the global one");
  // Its Duration: a slider row under the chips, as the Pills rows are; how long the open takes in ms whatever the style
  // (Spring's own for 6 pills by default), 100–1500 in 10s; saved as the ring's look.ms
  const spd = p.locator(`${PANE} .lk-motion + .rl-fields .rl-field`);
  const spdRow = await spd.evaluate((e) => { const i = e.querySelector("input"); return [e.querySelector("label").textContent, i.min, i.max, i.step, e.querySelector("output").textContent, e.querySelector("label").getBoundingClientRect().width + "px"].join(); });
  ok(spdRow === "Duration,100,1500,10,740 ms,104px", "a Duration slider under the motions, 740 ms by default, 100–1500 in 10s: " + spdRow);
  await spd.locator("input").fill("500");
  s = await saved(p, (x) => x.rings[0].look.ms === 500);
  ok(!!s && (await spd.locator("output").textContent()) === "500 ms" && s.ringLook.ms === 740 && s.rings.slice(1).every((r) => r.look.ms === 740) && L(s).every((l) => !("speed" in l)), "the duration is saved as this ring's look.ms only");
  await p.click(`${MC}:has-text('Fade')`);
  ok((await spd.locator("output").textContent()) === "500 ms" && (await spd.locator("input").inputValue()) === "500", "another style keeps the duration");
  await p.click(`${MC}:has-text('Orbit')`);
  s = await saved(p, (x) => x.rings[0].look.motion === "orbit" && x.rings[0].look.ms === 500);
  const p2 = await open({ settings: s });
  await p2.setViewportSize({ width: 1360, height: 900 });
  await editTab(p2);
  await p2.waitForSelector(`${PANE} .lk`);
  ok((await p2.$eval(`${PANE} .lk-motion + .rl-fields input`, (e) => e.value)) === "500", "a saved duration reads back");
  await p2.close();
  // The stage with animations on: it plays once as it comes on screen (open, hold, close, back to the ring held open) and
  // then runs no frames; Replay, a chip and letting go of the Duration play it again, the open as long as the Duration;
  // another ring shown in place doesn't replay it; it stops when the pane goes; under reduced motion it fades in place, as the
  // ring does then. No progress line.
  ok(!(await p.$(`${PANE} .lk-line`)), "no progress line");
  // (the page's clock is held from before the stage first shows, and each wait below runs it for that many ms: every
  // sample is that far into a play, however busy the PC; the stage's frames come from requestAnimationFrame on that clock)
  const countTicks = () => { window.__ticks = 0; const r = window.requestAnimationFrame.bind(window); window.requestAnimationFrame = (f) => { if (f.name === "tick") window.__ticks++; return r(f); }; };
  const pl = await open({ settings: s }, true, { clock: true });
  await pl.addInitScript(countTicks);
  await pl.reload();
  await pl.waitForSelector(".nav-rings");
  await pause(pl);
  await editTab(pl);
  await pl.setViewportSize({ width: 1360, height: 900 });
  await pl.waitForSelector(CV);
  const snap = () => pl.$eval(CV, (c) => [c.firstChild.style.cssText, ...[...c.querySelectorAll(".rpill")].map((e) => e.style.cssText + "/" + e.firstChild.style.cssText)].join("|"));
  const ticks = () => pl.evaluate(() => window.__ticks);
  await until(pl, () => window.__ticks > 0, null, { what: "the stage to start playing as it comes on screen" });
  await pl.clock.runFor(40);
  const a1 = await snap(); await pl.clock.runFor(160); const a2 = await snap();
  ok(a1 !== a2, "the stage's pills change between frames");
  await pl.clock.runFor(2000);   // 500 ms open, 650 held, Orbit's close at that pace, 280 back
  const k1 = await ticks(), still1 = await snap();
  await pl.clock.runFor(300);
  ok(k1 > 10 && (await ticks()) === k1 && (await snap()) === still1, "it plays once, then rests: no more frames, the pills still: " + k1);
  await pl.click(`${PANE} .lk-stage .icon-btn`);
  await pl.clock.runFor(120);
  ok((await ticks()) > k1 && (await snap()) !== still1, "Replay plays it again");
  await pl.clock.runFor(2000);
  ok((await snap()) === still1, "and it comes back to the same still frame");
  const after = async (ms) => { await pl.locator(`${PANE} .lk-motion + .rl-fields input`).fill(String(ms)); await pl.clock.runFor(220); return snap(); };
  const k2 = await ticks();
  const fast = await after(100);
  ok((await ticks()) > k2 && fast === still1, "letting go of the Duration plays it: at 100 ms the ring is open and held 220 ms in");
  await pl.clock.runFor(1200);
  ok((await after(1500)) !== still1, "at 1500 ms it's still opening");
  await pl.clock.runFor(3000);
  const k3 = await ticks();
  await pl.hover(`${PANE} .lk-motion .chip:has-text('Frost')`);
  await pl.clock.runFor(120);
  ok((await ticks()) > k3, "hovering a chip plays that style");
  // another ring from the nav with Edit ring open: its stage shows the ring held open at once and plays nothing
  await pl.mouse.move(0, 0);
  await pl.clock.runFor(3000);
  const k4 = await ticks(), name0 = await pl.textContent(".rb-title");
  await pl.click(".nav-rings .nav-ring:not(.on) >> nth=0");
  await pl.clock.runFor(16);
  if (await answerLeave(pl, "Save")) await pl.clock.runFor(16);   // (the Duration edits above ask first)
  ok((await pl.textContent(".rb-title")) !== name0, "the nav shows another ring");
  const r1 = await snap(), drawn = await lit(pl);
  await pl.clock.runFor(300);
  ok((await ticks()) === k4 && drawn === 6 && (await snap()) === r1, "a ring switch: the stage is at rest, no frames run: " + [k4, await ticks(), drawn]);
  await pl.click("#nav .nav-b:has-text('Settings')");
  await pl.clock.runFor(150);
  const t0 = await pl.evaluate(() => window.__ticks);
  await pl.clock.runFor(300);
  ok((await pl.evaluate(() => window.__ticks)) === t0, "the stage stops animating when its pane is gone");
  await pl.close();
  const rm = await browser.newPage({ viewport: { width: 1360, height: 900 } });
  await rm.clock.install();
  await rm.addInitScript((o) => { window.rondellMock = o; }, { settings: { ...s, reduceMotion: true } });
  await rm.addInitScript(countTicks);
  await rm.goto(page.replace("#still=1", ""));
  await rm.waitForSelector(".nav-rings");
  await pause(rm);
  await editTab(rm);
  await rm.waitForSelector(CV);
  await until(rm, () => window.__ticks > 0, null, { what: "the stage to start playing as it comes on screen" });
  // reduced motion plays what the ring does then: a fade in place, whatever the style (no shown pill but at its still place)
  const alpha = () => rm.$eval(CV, (c) => [...c.querySelectorAll(".rpill")].map((e) => ({ o: +e.style.opacity, at: e.style.transform + e.style.width + e.style.height })));
  await rm.clock.runFor(60);
  const fin = await alpha(); await rm.clock.runFor(860); const fout = await alpha(); await rm.clock.runFor(1500); const rest = await alpha();
  const outside = (f) => f.filter((q, i) => q.o > 0 && q.at !== rest[i].at).length, differs = (f) => f.some((q, i) => q.o !== rest[i].o);
  ok(differs(fin) && differs(fout) && !outside(fin) && !outside(fout) && !(await rm.isDisabled(`${PANE} .lk-stage .icon-btn`)),
    "reduced motion: the stage plays a fade in place: " + [outside(fin), outside(fout)]);
  await rm.close();
  await p.$eval(`${PANE} .lk-motion`, (e) => e.scrollIntoView({ block: "center" }));
  await p.screenshot({ path: path.join(out, "settings-ring-motion.png") });
  await p.$eval(PANE, (e) => (e.scrollTop = 0));
  const w = p.locator(`${PANE} .rl-field:has-text('Width') input`);
  await w.fill("180");
  s = await saved(p, (x) => x.rings[0].look && x.rings[0].look.w === 180);
  ok(!!s && (await p.$eval(".ring-stage .rpill", (e) => e.style.width)) === "180px", "the pill width is saved and drawn on the ring");
  ok(L(s).slice(1).every((l) => !l || (l.w === 150 && l.formation === "circle" && l.motion === "spring")) && s.ringLook.w === 150, "another ring keeps its own look: " + JSON.stringify(L(s)));
  // The pills' glass isn't the ring look's (geometry): it is the ring's named look, here Global (stock Clear)
  const glass = () => p.$eval(".ring-stage .rpill", (e) => { const c = getComputedStyle(e); return c.backgroundColor + " " + c.backdropFilter; });
  ok((await p.$$eval(`${PANE} .lk h4`, (e) => e.map((x) => x.textContent))).join() === "Open/close animation,Pills,Spacing,Picking,Sound,Cursor" && !(await p.$(`${PANE} .rl-field:has-text('Opacity'), ${PANE} .rl-field:has-text('Blur')`)), "no Glass group in Look");
  ok((await glass()) === "rgba(0, 0, 0, 0.55) blur(30px)", "the ring's pills wear Global's glass: " + (await glass()));
  // the Open/close animation's pills are ring pills in that glass too: what the ring above wears, at full opacity at rest
  const face = (sel) => p.$eval(sel, (e) => { const c = getComputedStyle(e), l = getComputedStyle(e.querySelector(".rl")); return [c.backgroundColor, c.backgroundImage, c.borderTopColor, c.boxShadow, c.backdropFilter, c.opacity, l.color, l.fontSize, l.fontWeight, l.opacity].join(" | "); });
  const animFace = await face(`${CV} .rpill`), ringFace = await face(".ring-stage .rpill:has(.rl)");
  ok(animFace === ringFace && animFace.startsWith("rgba(0, 0, 0, 0.55) | none | ") && animFace.includes(" | 1 | "), "the animation's pills look like the ring's pills: " + JSON.stringify([animFace, ringFace]));
  // at rest each sits on its place (M_PLACES), as big as M_PW × M_PH, all scaled to the stage, its name in its middle
  const placed = await p.$eval(CV, (c) => {
    const b = c.getBoundingClientRect(), k = Math.min(c.clientWidth / 380, c.clientHeight / 180) * .92, near = (x, y) => Math.abs(x - y) < 0.5;
    return [...c.querySelectorAll(".rpill")].filter((e, i) => {
      const r = e.getBoundingClientRect(), l = e.firstChild.getBoundingClientRect(), [px, py] = M_PLACES[i];
      return near(r.left + r.width / 2, b.left + b.width / 2 + px * k) && near(r.top + r.height / 2, b.top + b.height / 2 + py * k) && near(r.width, M_PW * k) && near(r.height, M_PH * k)
        && Math.abs(l.left + l.width / 2 - (r.left + r.width / 2)) < 1;
    }).length;
  });
  ok(placed === 6, "at rest the six pills sit on their places at the stage's scale, names centred: " + placed);
  await p.mouse.move(0, 0);
  await p.screenshot({ path: path.join(out, "settings-ring-look.png") });
  // Sound: Off and the six sounds, Clink by default; one volume for all, with ▶; picking a sound plays it; per ring
  ok((await p.$$eval(`${PANE} .lk-snd .chip`, (e) => e.map((x) => x.textContent))).join() === "Off,Tock,Click,Klonk,Clink,Tick,Deep", "Off and six sounds");
  ok((await p.textContent(`${PANE} .lk-snd .chip[aria-checked='true']`)) === "Clink", "Clink by default");
  // the sound buttons stand bare: no tinted box or border round them, even gaps, flush with the pane's content edge
  const snd = await p.$eval(`${PANE} .lk-snd`, (e) => {
    const c = getComputedStyle(e), bs = [...e.children].map((b) => b.getBoundingClientRect()), z = (v) => v === "rgba(0, 0, 0, 0)" || v === "transparent";
    const rows = [...new Set(bs.map((b) => Math.round(b.top)))], hs = [], vs = [];
    bs.forEach((b, i) => { if (i && Math.round(bs[i - 1].top) === Math.round(b.top)) hs.push(+(b.left - bs[i - 1].right).toFixed(1)); });
    rows.forEach((t, i) => { if (i) vs.push(+(bs.find((b) => Math.round(b.top) === t).top - bs.find((b) => Math.round(b.top) === rows[i - 1]).bottom).toFixed(1)); });
    return { bg: z(c.backgroundColor), border: c.borderTopWidth === "0px", pad: c.paddingLeft === "0px", seg: e.classList.contains("seg"), hs, vs, left: Math.abs(bs[0].left - document.querySelector(".lk h4").getBoundingClientRect().left) < 1, role: e.getAttribute("role"), label: e.getAttribute("aria-label") };
  });
  ok(snd.bg && snd.border && snd.pad && !snd.seg && snd.left && snd.role === "radiogroup" && snd.label === "Sound", "the sound buttons have no container background, border or padding, aligned to the pane's left edge: " + JSON.stringify(snd));
  ok(snd.hs.length > 3 && new Set(snd.hs).size === 1 && snd.vs.length >= 1 && new Set(snd.vs.concat(snd.hs)).size === 1, "equal gaps between the sound buttons, across and down: " + JSON.stringify(snd));
  ok((await p.$$eval(`${PANE} .lk-vol`, (e) => e.map((x) => x.querySelector("label").textContent + " " + x.querySelector("output").textContent + " " + !!x.querySelector("button[aria-label='Play']")))).join() === "Volume 50% true", "one volume, 50%, with a play button");
  // under the chips one run of rows (Volume, On open, On choose), each 44 px with a hairline above it
  const sr = await p.$eval(`${PANE} .lk-snd + .rl-fields`, (e) => [...e.children].map((r) => Math.round(r.getBoundingClientRect().height) + ":" + getComputedStyle(r).borderTopWidth));
  ok(sr.join() === "44:1px,44:1px,44:1px", "Volume, On open and On choose: 44 px rows, a hairline above each: " + sr);
  // the ring's own rows: every control 30 px (the Name field, the buttons, Look's dropdown), on one right edge
  const rr = await p.$eval(`${PANE} .lk-ring`, (e) => { const cs = [...e.querySelectorAll(".c > *")].map((c) => c.getBoundingClientRect());
    return { hs: [...new Set(cs.map((b) => Math.round(b.height)))], rights: [...new Set([...e.querySelectorAll(".c")].map((c) => Math.round(c.lastElementChild.getBoundingClientRect().right)))] }; });
  ok(rr.hs.join() === "30" && rr.rights.length === 1, "Name, Paste…, Duplicate, Delete, Save to library and Look: 30 px, one right edge: " + JSON.stringify(rr));
  await p.click(`${PANE} .lk-snd .chip:has-text('Deep')`);
  s = await saved(p, (x) => x.rings[0].sound && x.rings[0].sound.sound === "deep");
  const played = () => p.__logs.filter((l) => l.startsWith("[mock host] soundPlay"));
  ok(!!s && played().join() === "[mock host] soundPlay deep 50", "a picked sound is saved on the ring and played: " + played());
  ok(s.ringSound.sound === "clink" && s.rings.slice(1).every((r) => !r.sound || r.sound.sound === "clink"), "another ring keeps its sound");
  await p.locator(`${PANE} .lk-vol input`).fill("80");
  s = await saved(p, (x) => x.rings[0].sound.volume === 80);
  ok(!!s && s.rings[0].sound.sound === "deep", "the volume is saved");
  await p.click(`${PANE} .lk-vol button[aria-label='Play']`);
  await poll(() => played().at(-1) === "[mock host] soundPlay deep 80", { what: "the sound played at 80" }).catch(() => {});
  ok(played().at(-1) === "[mock host] soundPlay deep 80", "▶ plays the sound at the volume as set: " + played());
  await p.click(`${PANE} .lk-snd .chip:has-text('Off')`);
  s = await saved(p, (x) => x.rings[0].sound.sound === "off");
  ok(!!s && s.rings[0].sound.volume === 80 && (await p.isDisabled(`${PANE} .lk-vol button[aria-label='Play']`)), "Off keeps the volume; nothing to play");
  await p.click(`${PANE} .lk-snd .chip:has-text('Clink')`);
  await p.keyboard.press("ArrowRight");
  ok((await p.textContent(`${PANE} .lk-snd .chip[aria-checked='true']`)) === "Tick", "arrow keys move through the sound radios");
  await p.keyboard.press("ArrowLeft");
  ok((await p.textContent(`${PANE} .lk-snd .chip[aria-checked='true']`)) === "Clink", "and back");
  // On open and On choose: off by default, each with its ? help; turned on, saved on this ring only and played once at
  // its volume (80, as set above)
  for (const [label, k] of [["On open", "open"], ["On choose", "choose"]]) {
    const sw = p.locator(`${PANE} .switch-row:has-text('${label}') .switch`);
    ok((await sw.getAttribute("aria-checked")) === "false" && !!(await sw.getAttribute("aria-describedby")), label + " is off by default, with its ? help (N86)");
    await sw.click();
    s = await saved(p, (x) => x.rings[0].sound[k] === true);
    ok(!!s && s.rings.slice(1).every((r) => r.sound[k] === false) && s.ringSound[k] === false && played().at(-1) === `[mock host] soundPlay ${k} 80`, `${label} is saved on this ring only and played: ` + played());
  }
  await p.$eval(`${PANE} .lk-vol`, (e) => e.scrollIntoView({ block: "end" }));
  await p.screenshot({ path: path.join(out, "settings-ring-sound.png") });
  // Cursor: off by default; on, the ring hides it (the ring's hideCursor)
  const hide = p.locator(`${PANE} .switch-row:has-text('Hide while a ring is open') .switch`);
  ok((await hide.getAttribute("aria-checked")) === "false", "the cursor shows by default");
  await hide.click();
  s = await saved(p, (x) => x.rings[0].hideCursor === true);
  ok(!!s && !s.hideCursor && s.rings.slice(1).every((r) => !r.hideCursor), "Hide while a ring is open is saved on this ring only");
  // Picking on a ring no folder pill opens: only Pick by dragging past, off, with its Distance only when on; saved on the
  // shown ring's pick only (Sub ring opening and Hover time are a sub ring's: tests/settings-subrings.test.js)
  const hoverTime = p.locator(`${PANE} .rl-field:has-text('Hover time')`), dist = p.locator(`${PANE} .rl-field:has-text('Distance')`);
  const pastSw = p.locator(`${PANE} .switch-row:has-text('Pick by dragging past') .switch`);
  ok(!(await p.$(`${PANE} .seg[aria-label='Sub ring opening']`)) && !(await hoverTime.count()), "a top-level ring has no Sub ring opening and no Hover time");
  ok((await pastSw.getAttribute("aria-checked")) === "false" && !(await dist.isVisible()), "dragging past is off, its Distance hidden");
  await pastSw.click();
  s = await saved(p, (x) => x.rings[0].pick.past === 40);
  ok(!!s && (await dist.isVisible()) && (await dist.locator("output").textContent()) === "40 px", "on: 40 px past the pill, its Distance shown");
  await dist.locator("input").fill("80");
  s = await saved(p, (x) => x.rings[0].pick.past === 80);
  ok(!!s && s.rings.slice(1).every((r) => r.pick.past === 0) && s.ringPick.past === 0, "the distance is saved on this ring only");
  let next = await savedAfter(p);
  await pastSw.click();
  s = await next((x) => x.rings[0].pick.past === 0);
  ok(!!s && !(await dist.isVisible()), "off again: past 0, the Distance hidden");
  await p.$eval(PANE, (e) => (e.scrollTop = 0));
  next = await savedAfter(p);
  await p.click(`${PANE} .lk-foot button:has-text('Reset')`);   // (has-text is a substring: scoped to the footer, so no other Reset matches)
  s = await next((x) => x.rings[0].look.w === 150 && x.rings[0].look.formation === "column" && x.rings[0].look.motion === "orbit" && x.rings[0].look.ms === 500 && !("opacity" in x.rings[0].look) && !("blur" in x.rings[0].look));
  ok(!!s, "Reset keeps the layout, the motion and the duration; the look has no glass of its own");
  await p.fill(`${PANE} .rl-field:has-text('Width') input`, "180");
  await saved(p, (x) => x.rings[0].look.w === 180);
  // Another ring shows and edits its own look; the first keeps its
  const first = await p.$eval(".rb-title", (e) => e.textContent);
  await p.click(`.nav-rings .nav-ring >> nth=1`);
  ok((await p.$eval(".rb-title", (e) => e.textContent)) !== first, "the second ring is shown");
  ok((await p.$eval(`${PANE} .rl-field:has-text('Width') input`, (e) => e.value)) === "150" && (await p.textContent(`${PANE} .lk-forms .mode-card[aria-checked='true'] b`)) === "Circle"
    && (await p.textContent(`${PANE} .lk-motion .chip[aria-checked='true']`)) === "Spring" , "its own look: 150 px, Circle, Spring");
  ok((await p.$eval(`${PANE} .switch-row:has-text('Hide while a ring is open') .switch`, (e) => e.getAttribute("aria-checked"))) === "false", "and the cursor shown");
  ok((await pastSw.getAttribute("aria-checked")) === "false" && !(await dist.isVisible()), "and its own pick: no dragging past");
  const pw = () => p.$$eval(".ring-stage .rpill", (e) => [...new Set(e.map((x) => x.style.width))].join());
  ok((await pw()) === "150px", "the preview draws this ring's pill size: " + (await pw()));
  await p.fill(`${PANE} .rl-field:has-text('Width') input`, "120");
  s = await saved(p, (x) => x.rings[1].look && x.rings[1].look.w === 120);
  ok(!!s && s.rings[0].look.w === 180 && s.rings[0].look.formation === "column" && (await pw()) === "120px", "an edit changes only the shown ring: " + JSON.stringify(L(s)));
  await p.click(`.nav-rings .nav-ring >> nth=0`);
  ok((await p.$eval(`${PANE} .rl-field:has-text('Width') input`, (e) => e.value)) === "180" && (await pw()) === "180px", "back on the first ring: its 180 px");
  // The Add pill tab is the same pane: as wide, then the tab brings the look back
  await p.click(".pane-tabs .seg-b:has-text('Add pill')");
  const gs = await p.evaluate(() => { const a = document.querySelector(".rb > .insp"); return [a.classList.contains("shelf"), a.getBoundingClientRect().width, !!a.querySelector(".search"), !!a.querySelector(".lk")]; });
  ok(gs.join() === "true,348,true,false", "Add pill takes the pane's place, as wide: " + gs);
  await p.screenshot({ path: path.join(out, "settings-ring-look-shelf.png") });
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  ok((await p.isVisible(`${PANE} .lk`)) && !(await p.$(`${PANE} .search`)), "Edit ring: the look is back");
  // The pill editor's inspector is the same pane: width, padding, hairline
  const pane = await geo();
  await p.click(".rpill >> nth=0");
  await p.waitForSelector("#edInsp");
  const insp = await p.$eval("#edInsp", (e) => { const c = getComputedStyle(e); return { w: e.getBoundingClientRect().width, pad: c.paddingLeft + " " + c.paddingTop, bl: c.borderLeftWidth }; });
  ok(insp.w === pane.pane.w && insp.pad === pane.pad && insp.bl === pane.bl, "the pane and the pill editor's inspector share one layout: " + JSON.stringify([insp, pane.pane.w, pane.pad, pane.bl]));
  await p.click(".ed-back");
  await goSection(p, "Chat panel");
  ok(!(await p.$(".lk, .ring-look, .lk-forms")), "Settings has no ring card");
  await p.close();
  // A file with one look, sound and cursor for every ring; each ring starts from them
  const old0 = flat();
  old0.ringLook.w = 170; old0.ringSound = { sound: "tick", volume: 30 }; old0.hideCursor = true;
  p = await open({ settings: old0 });
  await editTab(p);
  ok((await p.$eval(`${PANE} .rl-field:has-text('Width') input`, (e) => e.value)) === "170" && (await p.textContent(`${PANE} .lk-snd .chip[aria-checked='true']`)) === "Tick"
    && (await p.$eval(`${PANE} .switch-row:has-text('Hide while a ring is open') .switch`, (e) => e.getAttribute("aria-checked"))) === "true", "an older file's look, sound and cursor show on every ring");
  await p.close();
  // A look saved as "classic" (Close in) reads as Circle and is saved back as circle
  const closeIn = flat();
  closeIn.ringLook.formation = "classic";
  closeIn.rings[0].look = { ...closeIn.ringLook };
  p = await open({ settings: closeIn });
  await editTab(p);
  ok((await p.textContent(`${PANE} .lk-forms .mode-card[aria-checked='true'] b`)) === "Circle", "a look saved with Close in shows Circle");
  await p.fill(`${PANE} .rl-field:has-text('Width') input`, "160");
  s = await saved(p, (x) => x.rings[0].look.w === 160);
  ok(!!s && [s.ringLook, ...L(s)].every((l) => l.formation === "circle"), "and is saved back as circle: " + (s && JSON.stringify([s.ringLook, ...L(s)].map((l) => l.formation))));
  await p.close();

  // Settings → Theme: Clear (the default), Acrylic, Liquid glass, Flat; the chosen one's values; Reset; only the preview wears it
  const pureRs = fs.readFileSync(path.join(root, "src", "pure.rs"), "utf8");
  const themes = new Function(js.slice(js.indexOf("const THEMES = {"), js.indexOf("const THEME_LATER")) + "; return THEMES;")();
  const f1 = (x) => (Number.isInteger(x) ? x + ".0" : String(x));
  const rsRows = Object.entries(themes).flatMap(([t, T]) => T.rows.map(([k, , lo, hi, , def]) => `("${k}", ${f1(lo)}, ${f1(hi)}, ${f1(def)})`));
  ok(rsRows.every((r) => pureRs.includes(r)) && Object.keys(themes).every((t) => pureRs.includes(`("${t}",`)), "pure.rs THEMES has the same keys, limits and defaults: " + rsRows.filter((r) => !pureRs.includes(r)).join(" "));
  const defaultsFile = JSON.parse(fs.readFileSync(path.join(root, "Rondell.defaults.json"), "utf8"));
  ok(Object.entries(themes).every(([t, T]) => JSON.stringify({ ...Object.fromEntries(T.rows.map((r) => [r[0], r[5]])), pillsInherit: false }) === JSON.stringify(defaultsFile.theme[t])) && defaultsFile.theme.name === "clear",
    "THEMES' defaults are Rondell.defaults.json's theme");
  p = await open();
  await goSection(p, "Theme");
  const card = ".th-card";
  ok((await p.$$eval(`${card} .mode-card b`, (e) => e.map((x) => x.textContent))).join() === "Clear,Acrylic,Liquid glass,Flat", "four themes");
  ok((await p.textContent(`${card} .mode-card[aria-checked='true'] b`)) === "Clear", "Clear by default");
  const grid = await p.$$eval(`${card} .mode-card`, (e) => e.map((x) => { const b = x.getBoundingClientRect(); return Math.round(b.top) + "/" + Math.round(b.left); }));
  ok(new Set(grid.map((g) => g.split("/")[0])).size === 2 && new Set(grid.map((g) => g.split("/")[1])).size === 2, "the four cards in two rows of two: " + grid);
  const rows = () => p.$$eval(`${card} .rl-field`, (e) => e.map((x) => x.querySelector("label").textContent + "=" + x.querySelector("output").textContent + (x.classList.contains("off") ? "(off)" : "")));
  ok((await rows()).join() === "Panel tint=20%,Blur=30 px,Pill tint=55%", "Clear's values: " + (await rows()));
  // Clear: panels black at 20 %, pills at 55 %, under a blur, no saturation, border or shadow
  const prevGlass = () => p.$eval(".th-prev", (e) => { const c = (q) => getComputedStyle(e.querySelector(q)); return [c(".rpill").backgroundColor + " " + c(".rpill").backdropFilter, c(".tp-bar").backgroundColor + " " + c(".tp-bar").backdropFilter, c(".tp-bar").borderTopColor, c(".tp-bar").boxShadow].join(" | "); });
  ok((await prevGlass()) === "rgba(0, 0, 0, 0.55) blur(30px) | rgba(0, 0, 0, 0.2) blur(30px) | rgba(255, 255, 255, 0) | none", "Clear: the preview's pills are black at 55 %, its bar at 20 %, blur only: " + (await prevGlass()));
  await p.locator(`${card} .rl-field:has-text('Pill tint') input`).fill("50");
  s = await saved(p, (x) => x.theme && x.theme.name === "clear" && x.theme.clear.pillTint === 50);
  ok(!!s && (await prevGlass()).startsWith("rgba(0, 0, 0, 0.5) blur(30px) | rgba(0, 0, 0, 0.2)"), "Clear's pill tint is saved and worn by the pills only");
  next = await savedAfter(p);
  await p.click(`${card} button:has-text('Reset')`);
  ok(!!(await next((x) => x.theme.name === "clear" && x.theme.clear.pillTint === 55)) && (await rows()).join() === "Panel tint=20%,Blur=30 px,Pill tint=55%", "Reset puts Clear's values back");
  await p.click(`${card} .mode-card:has-text('Acrylic')`);
  ok(!!(await saved(p, (x) => x.theme.name === "acrylic")), "Acrylic is saved");
  ok((await rows()).join() === "Panel tint=70%,Blur=30 px,Saturation=110%,Border=0%,Pill tint=35%", "Acrylic's values: " + (await rows()));
  // Pills: a section of its own under the look's sliders: Same as panels (off by default, its help behind a ?), then the
  // pills' own slider; on hides it and the preview's pills wear the panel tint; kept per look; Reset turns it off
  const pillsSec = `${card} section.grp:has(> h3.gh:text-is('Pills'))`;
  const pillsView = () => p.$eval(pillsSec, (sec) => [...sec.querySelectorAll(".switch-row, .rl-field")].map((r) => r.matches(".switch-row")
    ? r.querySelector(".sw-text").textContent + ":" + r.querySelector(".switch").getAttribute("aria-checked") : (r.hidden ? "hidden " : "") + r.querySelector("label").textContent).join());
  ok((await p.$$eval(`${card} section.grp > h3.gh`, (e) => e.map((x) => x.textContent))).join() === "Acrylic,Pills" && (await pillsView()) === "Same as panels:false,Pill tint" && !!(await p.$(`${pillsSec} .help`)),
    "the Pills section after the look's group: Same as panels off with a ?, then Pill tint: " + (await pillsView()));
  ok((await prevGlass()).startsWith("rgba(30, 29, 28, 0.35)"), "off: the preview's pills wear their own tint");
  await p.click(`${pillsSec} .switch`);
  s = await saved(p, (x) => x.theme.name === "acrylic" && x.theme.acrylic.pillsInherit === true);
  ok(!!s && s.theme.clear.pillsInherit === false && s.theme.acrylic.pillTint === 35, "Same as panels is saved for this look only, its pill tint kept");
  ok((await pillsView()) === "Same as panels:true,hidden Pill tint" && (await prevGlass()).startsWith("rgba(30, 29, 28, 0.7) blur(30px) saturate(1.1) | rgba(30, 29, 28, 0.7)"),
    "on: Pill tint hidden, the preview's pills wear the panel's tint: " + (await prevGlass()));
  await p.click(`${card} .mode-card:has-text('Clear')`);
  ok((await pillsView()) === "Same as panels:false,Pill tint", "another look keeps its own switch");
  await p.click(`${card} .mode-card:has-text('Acrylic')`);
  ok((await pillsView()) === "Same as panels:true,hidden Pill tint", "and Acrylic's stays on");
  next = await savedAfter(p);
  await p.click(`${card} button:has-text('Reset')`);
  ok(!!(await next((x) => x.theme.name === "acrylic" && x.theme.acrylic.pillsInherit === false)) && (await pillsView()) === "Same as panels:false,Pill tint", "Reset turns Same as panels off");
  // then the look's Colour (Auto: Theme) and Hover colour (Auto: Model), saved at the theme's root, shown whatever the switch says
  const pillsRows = () => p.$eval(`${pillsSec} .th-pills`, (g) => [...g.children].map((r) => r.matches(".pp-row")
    ? r.querySelector(".pp-l").textContent + ":" + r.querySelector(".seg-b.on").textContent + (r.offsetParent ? "" : "(hidden)")
    : r.matches(".switch-row") ? "switch" : r.querySelector("label").textContent).join());
  ok((await pillsRows()) === "switch,Pill tint,Colour:Theme,Hover colour:Model", "Colour and Hover colour after Pill tint, Theme and Model picked: " + (await pillsRows()));
  ok((await p.$eval(`${pillsSec} .pp-row:nth-child(4) .seg-b`, (e) => e.getAttribute("aria-label"))) === "Model colours"
    && (await p.$eval(`${pillsSec} .pp-row:nth-child(4) .pc-dot`, (e) => getComputedStyle(e).backgroundImage)).startsWith("conic-gradient("), "Model's dot: the model colours");
  ok((await p.$$eval(`${pillsSec} .pp-row input.pc-in`, (e) => e.map((x) => x.value))).join() === "#1e1d1c,#4285f4", "on Auto the wheels open on the dark base and Gemini's blue, not black");
  const pickColor = (i, c) => p.locator(`${pillsSec} .pp-row`).nth(i).locator("input.pc-in").evaluate((e, c) => { e.value = c; e.dispatchEvent(new Event("input", { bubbles: true })); }, c);
  const pillTintVar = () => p.$eval(".th-prev", (e) => e.style.getPropertyValue("--pill-tint"));
  await pickColor(0, "#3a5f8a");
  s = await saved(p, (x) => x.theme.pillColor === "#3a5f8a");
  ok(!!s && !("pillColor" in s.theme.acrylic) && (await pillTintVar()) === "rgb(58 95 138 / 0.35)" && (await prevGlass()).startsWith("rgba(58, 95, 138, 0.35)"),
    "a colour is saved at the theme's root and the preview's pills wear it at the pill tint: " + (await pillTintVar()));
  await p.click(`${pillsSec} .switch`);
  await saved(p, (x) => x.theme.acrylic.pillsInherit === true);
  ok((await pillsRows()) === "switch,Pill tint,Colour:,Hover colour:Model" &&(await pillTintVar()) === "rgb(58 95 138 / 0.7)",
    "Same as panels on: both rows stay, the colour at the panels' tint: " + (await pillsRows()) + " " + (await pillTintVar()));
  await p.click(`${pillsSec} .switch`);
  await saved(p, (x) => x.theme.acrylic.pillsInherit === false);
  await p.click(`${card} .mode-card:has-text('Flat')`);
  await saved(p, (x) => x.theme.name === "flat");
  ok((await pillTintVar()) === "hsl(212.25 40.82% 15%)" && (await pillsRows()).includes("Colour:,"), "Flat: the colour's hue and saturation at the pill lightness: " + (await pillTintVar()));
  await p.click(`${card} .mode-card:has-text('Acrylic')`);
  await saved(p, (x) => x.theme.name === "acrylic");
  await p.click(`${pillsSec} .pp-row:nth-child(3) button.seg-b`);
  s = await saved(p, (x) => x.theme.name === "acrylic" && !("pillColor" in x.theme));
  ok(!!s && (await pillTintVar()) === "rgb(30 29 28 / 0.35)" && (await pillsRows()).includes("Colour:Theme"), "Theme (Auto) removes it: the dark base again");
  const hotPc = () => p.$eval(".th-prev .rpill.hot", (e) => e.style.getPropertyValue("--pc"));
  ok((await hotPc()) === "#4285f4", "the preview's hot pill: its model's colour");
  await pickColor(1, "#e8a33d");
  s = await saved(p, (x) => x.theme.hoverColor === "#e8a33d");
  ok(!!s && (await hotPc()) === "#e8a33d", "a hover colour is saved at the root and the hot pill wears it");
  await p.locator(`${card} .rl-field:has-text('Pill tint') input`).fill("50");
  await saved(p, (x) => x.theme.acrylic.pillTint === 50);
  next = await savedAfter(p);
  await p.click(`${card} button:has-text('Reset')`);
  s = await next((x) => x.theme.acrylic.pillTint === 35);
  ok(!!s && s.theme.hoverColor === "#e8a33d" && (await hotPc()) === "#e8a33d" && (await pillsRows()).endsWith("Hover colour:"), "Reset leaves the colours alone");
  await p.click(`${pillsSec} .pp-row:nth-child(4) button.seg-b`);
  s = await saved(p, (x) => x.theme.name === "acrylic" && !("hoverColor" in x.theme));
  ok(!!s && (await hotPc()) === "#4285f4", "Model (Auto) removes it");
  const backdrop = await p.$eval(".canvas.pv-desk", (e) => getComputedStyle(e).backgroundImage);
  const photo = await p.evaluate((u) => new Promise((r) => { const i = new Image(); i.onload = () => r(i.naturalWidth); i.onerror = () => r(0); i.src = u; }), backdrop.replace(/^url\("?|"?\)$/g, ""));
  ok(/\/bg\.jpg/.test(backdrop) && photo > 0, "the preview's wallpaper is the photo, and it loads: " + backdrop.slice(-60));
  // the four cards show the same photo (an SVG <image>, no colour gradient), and it loads
  const cardArt = await p.$$eval(`${card} .mode-card svg.art`, (l) => l.map((s) => { const i = s.querySelector("image"); return (i && i.getAttribute("href")) + "|" + s.querySelectorAll("stop[stop-color^='#']").length; }));
  const cardPhoto = await p.evaluate(() => new Promise((r) => { const i = new Image(); i.onload = () => r(i.naturalWidth); i.onerror = () => r(0); i.src = document.querySelector(".th-card .mode-card svg.art image").href.baseVal; }));
  ok(cardArt.join() === "bg.jpg|0,bg.jpg|0,bg.jpg|0,bg.jpg|0" && cardPhoto > 0, "the theme cards' art is the photo, no coloured stops, and it loads: " + cardArt + " " + cardPhoto);
  // the preview's pieces never overlap and stay inside the canvas: at the default window, smaller ones and stacked
  const vp = p.viewportSize();
  for (const [w, ht] of [[1360, 900], [1160, 760], [900, 552], [700, 700]]) {
    await p.setViewportSize({ width: w, height: ht });
    await settled(p);
    const bad = await p.evaluate(() => {
      const box = (e) => { const b = e.getBoundingClientRect(); return { l: b.left, t: b.top, r: b.right, b: b.bottom }; };
      const cv = box(document.querySelector(".canvas.pv-desk"));
      const parts = [...document.querySelectorAll(".tp-pills .rpill, .tp-bar, .tp-ans, .th-prev .np-panel, .pv-chip")].map((e) => [e.className.split(" ")[0] + ":" + e.textContent.slice(0, 9), box(e)]);
      const r1 = (b) => [b.l, b.t, b.r, b.b].map(Math.round).join(",");
      const out = parts.filter(([, b]) => b.l < cv.l - 0.5 || b.t < cv.t - 0.5 || b.r > cv.r + 0.5 || b.b > cv.b + 0.5).map(([n, b]) => `${n} [${r1(b)}] outside [${r1(cv)}]`);
      parts.forEach(([n, a], i) => parts.slice(i + 1).forEach(([m, b]) => { if (a.l < b.r && b.l < a.r && a.t < b.b && b.t < a.b) out.push(`${n} [${r1(a)}] x ${m} [${r1(b)}]`); }));
      return parts.length === 8 ? out : ["found " + parts.length + " pieces"];
    });
    ok(!bad.length, `the Theme preview's pieces don't overlap and stay in the canvas at ${w}×${ht}: ` + bad.join("; "));
  }
  await p.setViewportSize(vp);
  await settled(p);
  ok(!(await p.$("section.card h3:text-is('Theme') ~ .mode-row .mode-card:has-text('System')")) && !(await p.$("h3:text-is('Light or dark')")), "the answer page's light / dark is not on the Theme page");
  await goSection(p, "Chat panel");
  ok(await p.isVisible(".insp h3:text-is('Light or dark')"), "the answer page's light / dark keeps its own group");
  await goSection(p, "Theme");
  await p.click(`${card} .mode-card:has-text('Liquid glass')`);
  s = await saved(p, (x) => x.theme && x.theme.name === "liquid");
  ok(!!s && s.theme.acrylic.tint === 70, "a theme is saved; each keeps its values");
  ok((await rows()).join() === "Panel tint=35%,Blur=30 px,Saturation=171%,Bend=30(off),Bend width=16 px(off),Rim light=45%,Highlight=18%,Border=5%,Shadow=25%,Pill tint=30%", "Liquid glass's values, Bend and Bend width off: " + (await rows()));
  const later = await p.$eval(`${card} .rl-field.off`, (e) => [getComputedStyle(e).opacity, e.querySelector("input").disabled, e.querySelector("input").getAttribute("aria-description") + "/" + e.title]);
  ok(later.join() === "0.4,true,Not in the app yet/Not in the app yet", "not in the app yet: 40 %, disabled, said: " + later);
  const ptint = p.locator(`${card} .rl-field:has-text('Pill tint') input`);
  await ptint.fill("50");
  s = await saved(p, (x) => x.theme.liquid.pillTint === 50);
  ok(!!s && s.theme.liquid.bend === 30, "a value is saved; Bend is kept");
  // Blur starts at the system's 30 px (a lighter one showed the sharp desktop); an older, lighter one is lifted to it
  ok((await p.$eval(`${card} .rl-field:has-text('Blur') input`, (e) => e.min + "-" + e.max)) === "30-60", "Blur: 30 to 60 px");
  await p.mouse.move(0, 0);
  await p.$eval(card, (e) => e.scrollIntoView({ block: "center" }));
  await p.screenshot({ path: path.join(out, "settings-theme.png") });
  next = await savedAfter(p);
  await p.click(`${card} button:has-text('Reset')`);
  s = await next((x) => x.theme.name === "liquid" && x.theme.liquid.pillTint === 30);
  ok(!!s, "Reset puts the chosen theme's values back");
  await p.click(`${card} .mode-card:has-text('Flat')`);
  ok((await rows()).join() === "Panel lightness=10%,Border=0%,Shadow=30%,Pill lightness=15%", "Flat's values");
  ok(!!(await saved(p, (x) => x.theme.name === "flat")), "Flat is saved");
  const prevPill = await p.$eval(".th-prev .rpill", (e) => { const c = getComputedStyle(e); return c.backgroundColor + " " + c.backdropFilter; });
  ok(prevPill === "rgb(39, 38, 37) none", "Flat: the preview's pills are opaque, no backdrop: " + prevPill);
  await p.click("#nav >> text=Rings");
  ok((await glass()) === "rgb(39, 38, 37) none", "Flat: the Rings page's pills wear the ring's look, Global's Flat: " + (await glass()));
  await p.close();
  // An older file: the look's opacity / blur become Acrylic's pill tint / blur where they were changed, else the defaults
  const older = flat();
  delete older.theme;
  older.ringLook = { formation: "rows", w: 150, h: 40, gap: 12, distance: 0, opacity: 45, blur: 30 };
  older.theme = { name: "liquid", liquid: { blur: 4 } };
  p = await open({ settings: older });
  await goSection(p, "Theme");
  ok((await rows()).includes("Blur=30 px"), "a lighter blur from before is lifted to 30 px: " + (await rows()));
  await p.close();
  delete older.theme;
  p = await open({ settings: older });
  await editTab(p);
  ok((await p.textContent(".rb > .insp .lk-motion .chip[aria-checked='true']")) === "Spring", "an older look without a motion opens with Spring");
  await goSection(p, "Theme");
  ok((await rows()).join() === "Panel tint=70%,Blur=30 px,Saturation=110%,Border=0%,Pill tint=45%", "the changed opacity is the pill tint, the default blur the new one: " + (await rows()));
  await p.close();

  // Each ring its own look, sound and cursor (rings[].look / sound / hideCursor): an older file gives every ring
  // the globals', field by field (store.rs normalize does the same); saves keep them; a new ring starts from the globals
  const perRing = flat();
  perRing.ringLook = { formation: "column", motion: "orbit", w: 180, h: 44, gap: 10, distance: 0 };
  perRing.ringSound = { sound: "deep", volume: 70, open: true };
  perRing.hideCursor = true;
  perRing.rings[1].look = { w: 999, motion: "frost" };
  perRing.rings[1].sound = { volume: 30 };
  perRing.rings[1].hideCursor = false;
  p = await open({ settings: perRing });
  const style = (g) => JSON.stringify([g.look, g.sound, g.hideCursor]);
  const globals = JSON.stringify([{ ...perRing.ringLook, ms: 740, middle: "roomy", magnet: true, iconBg: true, hoverName: true, magnetIcons: false, hoverEdge: 1 }, { ...perRing.ringSound, choose: false }, true]);   // a look from before the duration: 740 ms
  const own = perRing.rings[1];
  await p.click("button[aria-label='New ring']");
  await p.fill(".modal input", "Mine");
  await p.click(".modal .btn.primary");
  s = await saved(p, (x) => x.rings.some((g) => g.name === "Mine"));
  ok(!!s && s.rings.length === perRing.rings.length + 1 && s.rings.every((g) => g.id === own.id || style(g) === globals), "an older file: every ring gets the globals, kept by the save; a new ring starts from them: " + (s && JSON.stringify(s.rings.map(style))));
  const ownStyle = JSON.stringify([{ ...perRing.ringLook, w: 220, motion: "frost", ms: 740, middle: "roomy", magnet: true, iconBg: true, hoverName: true, magnetIcons: false, hoverEdge: 1 }, { sound: "deep", volume: 30, open: true, choose: false }, false]);
  ok(style(s.rings.find((g) => g.id === own.id)) === ownStyle, "a partial look and sound are filled in from the globals', out of range clamped: " + style(s.rings.find((g) => g.id === own.id)));
  await p.click(`.nav-rings .nav-ring:has-text('${own.name}')`);
  await p.click(".pane-tabs .seg-b:has-text('Edit ring')");
  await p.click(".lk-ring button:has-text('Duplicate')");
  s = await saved(p, (x) => x.rings.some((g) => g.name === own.name + " copy"));
  ok(!!s && style(s.rings.find((g) => g.name === own.name + " copy")) === ownStyle, "a copy keeps its source's");
  await p.close();
  // A look with a speed (%, before the duration): its style's open for 6 pills at that pace, in 10s, as store.rs reads it;
  // a ring's look without a style has the globals'; the speed is gone from the save
  const sped = flat();
  sped.ringLook = { formation: "circle", motion: "orbit", w: 150, h: 40, gap: 12, distance: 0, speed: 140 };
  sped.rings[0].look = { motion: "today", speed: 200 };
  sped.rings[1].look = { speed: 50 };
  p = await open({ settings: sped });
  await p.setViewportSize({ width: 1360, height: 900 });
  await p.click(`.nav-rings .nav-ring:has-text('${sped.rings[0].name}')`);
  await editTab(p);
  await p.waitForSelector(`${PANE} .lk`);
  ok((await p.textContent(`${PANE} .lk-motion + .rl-fields output`)) === "150 ms", "Fade at 200 % is 150 ms");
  await p.fill(`${PANE} .rl-field:has-text('Width') input`, "180");
  const lookOf = (x, i) => x.rings.find((g) => g.id === sped.rings[i].id).look;
  s = await saved(p, (x) => lookOf(x, 0).w === 180);
  ok(!!s && s.ringLook.ms === 530 && lookOf(s, 0).ms === 150 && lookOf(s, 1).ms === 1480 && lookOf(s, 2).ms === 530 && [s.ringLook, ...L(s)].every((l) => !("speed" in l)),
    "speeds become ms (Orbit at 140 % 530, at 50 % 1480), the speed dropped: " + (s && JSON.stringify([s.ringLook, ...L(s)].map((l) => l.ms))));
  await p.close();

  // A round ring (Icons only, or Row): the Pills group is one Size slider, the circle's look.h (30-56); its
  // output the diameter, h × 1.15; Icons only off brings Width and Height back, Reset the default
  const roundS = JSON.parse(JSON.stringify(defaultsFile));
  const runPill = (id, slot) => ({ id, label: id, slot, icon: "app-window", input: "none", hint: "", steps: [{ type: "run", command: "photocraft.exe" }] });
  roundS.rings.push({ id: "round", name: "Round", iconsOnly: true, look: { ...roundS.ringLook, formation: "circle" }, pills: [runPill("p_r1", "top"), runPill("p_r2", "right"), runPill("p_r3", "bottom")] });
  p = await open({ settings: roundS, defaults: JSON.parse(JSON.stringify(defaultsFile)) });
  await p.setViewportSize({ width: 1360, height: 900 });
  await p.click(".nav-rings .nav-ring:has-text('Round')");
  await editTab(p);
  await p.waitForSelector(`${PANE} .lk`);
  const ACT = `${PANE} .lk h4:text-is('Pills')`;
  const actFields = () => p.$eval(ACT, (h4) => { const g = h4.parentElement; return [...g.querySelectorAll(".rl-field")].filter((f) => f.offsetParent !== null && !f.closest("[hidden]")).map((f) => f.querySelector("label").textContent); });
  const sizeF = p.locator(`${PANE} .rl-field:has(label:text-is('Size'))`);
  ok((await actFields()).join() === "Size,Hover border", "a round ring's Pills group shows one Size slider (then Hover border): " + (await actFields()));
  ok(!(await p.isVisible(`${PANE} .rl-field:has(label:text-is('Width'))`)) && !(await p.isVisible(`${PANE} .rl-field:has(label:text-is('Height'))`)) && (await p.$$(`${PANE} .rl-field:has(label:text-is('Width')), ${PANE} .rl-field:has(label:text-is('Height'))`)).length === 2,
    "Width and Height are there but hidden");
  const sizeRow = await sizeF.evaluate((e) => { const i = e.querySelector("input"); return [i.type, i.min, i.max, i.step, i.value, e.querySelector("output").textContent].join(); });
  ok(sizeRow === "range,30,56,1,40,46 px", "Size: 30-56 in 1s, h 40 reads as its 46 px circle: " + sizeRow);
  const lookOfRound = (x) => x.rings.find((g) => g.id === "round").look;
  next = await savedAfter(p);
  await p.evaluate(() => { window.__pill0 = document.querySelector(".ring-stage .rpill"); });
  await sizeF.locator("input").evaluate((i) => { i.value = "52"; i.dispatchEvent(new Event("input", { bubbles: true })); });
  ok(await p.evaluate(() => window.__pill0 === document.querySelector(".ring-stage .rpill")), "a slider moves the ring's pills in place: the same nodes (reflowRing), no stage rebuilt");
  s = await next((x) => lookOfRound(x).h === 52);
  ok(!!s && (await sizeF.locator("output").textContent()) === "60 px", "Size 52 is saved as the ring's look.h and reads its 60 px circle (round(52 x 1.15)): " + (await sizeF.locator("output").textContent()));
  const iconW = await p.$eval(".ring-stage .rpill", (e) => e.offsetWidth);
  ok(iconW === 60, "and the ring's icon pills are 60 px across: " + iconW);
  next = await savedAfter(p);
  await p.click(`${PANE} .lk-forms + .switch-row .switch`);
  s = await next((x) => !x.rings.find((g) => g.id === "round").iconsOnly);
  const heightOut = await p.textContent(`${PANE} .rl-field:has(label:text-is('Height')) output`);
  ok(!!s && (await actFields()).join() === "Width,Height,Hover border" && !(await sizeF.isVisible()) && heightOut === "52 px", "Icons only off: Width and Height again (Height 52 px), Size hidden: " + (await actFields()) + " " + heightOut);
  next = await savedAfter(p);
  await p.click(`${PANE} .lk-foot button:has-text('Reset')`);
  s = await next((x) => lookOfRound(x).h === 40);
  ok(!!s && (await p.textContent(`${PANE} .rl-field:has(label:text-is('Height')) output`)) === "40 px", "Reset puts Height back to 40 px");
  await p.click(`${PANE} .lk-forms + .switch-row .switch`);
  ok((await actFields()).join() === "Size,Hover border" && (await sizeF.locator("output").textContent()) === "46 px" && (await sizeF.locator("input").inputValue()) === "40", "and Size reads the default 46 px when round again");
  await p.close();

  // Between pills (look.middle): Snug / Medium / Roomy in Spacing, above From the centre, Roomy by default; only
  // the circle has it (hidden on Row, Column, Hexagon, Square and Sphere); a pick is saved on the shown ring and moves the preview's pills
  // and the Circle card's art; Reset puts Roomy back
  p = await open({ settings: flat() });
  await p.setViewportSize({ width: 1360, height: 900 });
  await p.click(".nav-rings .nav-ring:has-text('Text selected')");   // (5 pills: two sit at the least middle anyway)
  await editTab(p);
  await p.waitForSelector(`${PANE} .lk`);
  const middleOf = (x) => x.rings.find((r) => r.id === "text").look.middle;
  const BETWEEN = `${PANE} .lk-row:has(> .sw-text:text-is('Between pills'))`;
  const betweenRow = await p.$eval(BETWEEN, (e) => ({ group: e.closest(".rl-fields").previousElementSibling.textContent, next: e.nextElementSibling.querySelector("label").textContent,
    seg: e.querySelector(".seg").getAttribute("aria-label"), options: [...e.querySelectorAll(".seg-b")].map((b) => b.textContent).join(), on: e.querySelector(".seg-b[aria-checked='true']").textContent }));
  ok(JSON.stringify(betweenRow) === JSON.stringify({ group: "Spacing", next: "From the centre", seg: "Between pills", options: "Snug,Medium,Roomy", on: "Roomy" }),
    "Between pills: a segmented Snug / Medium / Roomy in Spacing above From the centre, Roomy picked: " + JSON.stringify(betweenRow));
  const circleArt = () => p.$eval(`${PANE} .lk-forms .mode-card:has-text('Circle') svg.art`, (e) => e.innerHTML);
  const roomySpots = await spots(), roomyArt = await circleArt();
  await p.click(`${BETWEEN} .seg-b:has-text('Snug')`);
  s = await saved(p, (x) => middleOf(x) === "snug");
  ok(!!s && s.ringLook.middle === "roomy" && s.rings.every((r) => r.id === "text" || r.look.middle === "roomy"),"Snug is saved as the shown ring's look.middle only");
  const snugSpots = await spots();
  ok(snugSpots !== roomySpots && (await circleArt()) !== roomyArt, "Snug moves the preview's pills and redraws the Circle card: " + roomySpots + " → " + snugSpots);
  await p.click(`${BETWEEN} .seg-b:has-text('Medium')`);
  s = await saved(p, (x) => middleOf(x) === "medium");
  ok(!!s && ![roomySpots, snugSpots].includes(await spots()), "Medium puts them between: " + (await spots()));
  for (const name of ["Row", "Column", "Hexagon", "Square", "Sphere"]) {
    await p.click(`${PANE} .lk-forms .mode-card:has-text('${name}')`);
    ok(!(await p.isVisible(BETWEEN)), `${name} hides Between pills`);
  }
  await p.click(`${PANE} .lk-forms .mode-card:has-text('Circle')`);
  ok(await p.isVisible(BETWEEN), "and the circle shows it again");
  next = await savedAfter(p);
  await p.click(`${PANE} .lk-foot button:has-text('Reset')`);
  s = await next((x) => middleOf(x) === "roomy");
  ok(!!s && (await p.textContent(`${BETWEEN} .seg-b[aria-checked='true']`)) === "Roomy", "Reset puts Roomy back");

  // Row and Column: Between pills is the gap's slider (look.gap 4-40, 12) where the circle has its segmented,
  // and From the centre is hidden (they ignore the distance); dragging it spaces the preview's pills; Reset puts 12 back
  const GAP = `${PANE} .rl-field:has(label:text-is('Between pills'))`, DIST = `${PANE} .rl-field:has(label:text-is('From the centre'))`;
  const gapOf = (x) => x.rings.find((r) => r.id === "text").look.gap;
  const spacing = () => p.$$eval(".ring-stage .rpill[data-id]", (e) => {
    const c = e.map((x) => ({ x: parseFloat(x.style.left) + parseFloat(x.style.width) / 2, y: parseFloat(x.style.top) + parseFloat(x.style.height) / 2, w: parseFloat(x.style.width), h: parseFloat(x.style.height) }));
    const row = c.every((q) => Math.abs(q.y - c[0].y) < 0.01), along = c.map((q) => (row ? q.x : q.y)).sort((a, b) => a - b), len = row ? c[0].w : c[0].h;
    return { line: row ? "row" : c.every((q) => Math.abs(q.x - c[0].x) < 0.01) ? "column" : "", gaps: along.slice(1).map((v, i) => Math.round((v - along[i] - len) * 10) / 10) };
  });
  const shown = () => Promise.all([BETWEEN, GAP, DIST].map((sel) => p.isVisible(sel)));
  ok((await shown()).join() === "true,false,true", "the circle shows its Between pills (Snug / Medium / Roomy) and From the centre, no gap slider");
  for (const [name, gap] of [["Row", 30], ["Column", 4]]) {
    await p.click(`${PANE} .lk-forms .mode-card:has-text('${name}')`);
    ok((await shown()).join() === "false,true,false", `${name}: Between pills is a slider, From the centre is hidden: ` + (await shown()));
    const g = await p.$eval(GAP, (e) => ({ group: e.closest(".rl-fields").previousElementSibling.textContent, first: [...e.parentElement.children].find((c) => !c.hidden) === e,
      input: (({ type, min, max, step, value }) => [type, min, max, step, value].join())(e.querySelector("input")), out: e.querySelector("output").textContent }));
    ok(JSON.stringify(g) === JSON.stringify({ group: "Spacing", first: true, input: `range,4,40,1,${name === "Row" ? 12 : 30}`, out: `${name === "Row" ? 12 : 30} px` }),
      `${name}: the slider is the first row shown in Spacing, 4-40 px in 1s at the ring's gap: ` + JSON.stringify(g));
    const was = await spacing();
    ok(was.line === name.toLowerCase() && was.gaps.length === 4 && was.gaps.every((v) => v === (name === "Row" ? 12 : 30)), `${name}: the preview is a ${name.toLowerCase()} the gap apart: ` + JSON.stringify(was));
    next = await savedAfter(p);
    await p.locator(`${GAP} input`).evaluate((i, v) => { i.value = String(v); i.dispatchEvent(new Event("input", { bubbles: true })); i.dispatchEvent(new Event("change", { bubbles: true })); }, gap);
    s = await next((x) => gapOf(x) === gap);
    const now = await spacing();
    ok(!!s && now.line === was.line && now.gaps.every((v) => v === gap) && (await p.textContent(`${GAP} output`)) === gap + " px",
      `${name}: dragging the slider to ${gap} saves the ring's look.gap and spaces the preview's pills ${gap} px apart: ` + JSON.stringify(now));
  }
  // a saved distance doesn't spread a row (the twins ignore it there)
  const spreadRow = await p.evaluate(() => JSON.stringify(ringLayout([46, 46, 46], { formation: "row", w: 150, h: 40, gap: 12, distance: 60 })) === JSON.stringify(ringLayout([46, 46, 46], { formation: "row", w: 150, h: 40, gap: 12, distance: 0 })));
  ok(spreadRow, "a row's layout ignores look.distance");
  await p.click(`${PANE} .lk-forms .mode-card:has-text('Sphere')`);
  ok((await shown()).join() === "false,false,true", "Sphere keeps From the centre (its ball's size) and has no gap slider");
  await p.click(`${PANE} .lk-forms .mode-card:has-text('Row')`);
  next = await savedAfter(p);
  await p.click(`${PANE} .lk-foot button:has-text('Reset')`);
  s = await next((x) => gapOf(x) === 12);
  ok(!!s && (await p.textContent(`${GAP} output`)) === "12 px" && (await spacing()).gaps.every((v) => v === 12), "Reset puts Between pills back to 12 px");
  await p.setViewportSize({ width: 1200, height: 900 });
  for (const name of ["Row", "Column"]) {
    await p.click(`${PANE} .lk-forms .mode-card:has-text('${name}')`);
    await p.$eval(`${PANE} .lk h4:text-is('Spacing')`, (e) => e.scrollIntoView({ block: "center" }));
    await settled(p);
    await p.screenshot({ path: path.join(out, `ring-spacing-${name.toLowerCase()}.png`) });
  }
  await p.close();

  // Hexagon and Square: icons only (picking one shows Icons only on and locked, the saved choice untouched), the
  // pills in cells round an empty middle where ringLayout (pure.rs ring_layout) puts them; Size and Between pills (the
  // gap) apply, From the centre and the circle's middle don't; the cards draw the honeycomb and the grid
  const gridS = JSON.parse(JSON.stringify(defaultsFile));
  const ICONS10 = ["app-window", "globe", "mail", "calendar", "folder", "camera", "music-double-note", "chat-bubble", "search", "settings"];
  const gridRing = (id, name, count) => ({ id, name, look: { ...gridS.ringLook, formation: "circle" },
    pills: ICONS10.slice(0, count).map((icon, i) => ({ id: `${id}_${i}`, label: icon, slot: ["top", "top-right", "right", "bottom-right", "bottom", "bottom-left", "left", "top-left", "ninth", "tenth"][i], icon, input: "none", hint: "", steps: [{ type: "run", command: "photocraft.exe" }] })) });
  gridS.rings.push(gridRing("six", "Six", 6), gridRing("ten", "Ten", 10));
  const gridLook = (x, id) => x.rings.find((r) => r.id === id);
  for (const [name, id, count] of [["Hexagon", "six", 6], ["Square", "ten", 10], ["Hexagon", "ten", 10], ["Square", "six", 6]]) {
    p = await open({ settings: JSON.parse(JSON.stringify(gridS)), defaults: JSON.parse(JSON.stringify(defaultsFile)) });
    await p.setViewportSize({ width: 1200, height: 900 });
    await p.click(`.nav-rings .nav-ring:has-text('${id === "six" ? "Six" : "Ten"}')`);
    await editTab(p);
    await p.waitForSelector(`${PANE} .lk`);
    const at = `${name}, ${count}`;
    next = await savedAfter(p);
    await p.click(`${PANE} .lk-forms .mode-card:has-text('${name}')`);
    s = await next((x) => gridLook(x, id).look.formation === name.toLowerCase());
    ok(!!s && !("iconsOnly" in gridLook(s, id)) && (await p.getAttribute(onlySw, "aria-checked")) === "true" && (await p.$eval(onlySw, (e) => e.disabled)), `${at}: picking it shows Icons only on and locked, the ring's own choice untouched`);
    ok((await shown()).join() === "false,true,false" && (await actFields()).join() === "Size,Hover border", `${at}: Size (then Hover border) and Between pills (the gap) show, not From the centre or the circle's middle: ` + (await shown()));
    const cells = () => p.evaluate(() => {
      const st = document.querySelector(".ring-stage"), L = ringLook(), d = iconD(L);
      const got = [...st.querySelectorAll(".rpill[data-id]")].map((e) => ({ x: parseFloat(e.style.left) + parseFloat(e.style.width) / 2 - STAGE_W / 2, y: parseFloat(e.style.top) + parseFloat(e.style.height) / 2 - STAGE_CY, w: e.offsetWidth, only: e.classList.contains("only") }));
      const want = ringLayout(Array(got.length).fill(d), L);
      const apart = got.flatMap((a, i) => got.slice(i + 1).map((b) => Math.hypot(a.x - b.x, a.y - b.y)));
      return { d, gap: L.gap, n: got.length, round: got.every((q) => q.only && q.w === d), off: got.filter((q, i) => Math.abs(q.x - want[i].x) > 0.01 || Math.abs(q.y - want[i].y) > 0.01).length,
        middle: Math.min(...got.map((q) => Math.hypot(q.x, q.y))), least: Math.min(...apart) };
    });
    let c = await cells();
    ok(c.n === count && c.round && !c.off && Math.abs(c.middle - (c.d + c.gap)) < 0.01 && Math.abs(c.least - (c.d + c.gap)) < 0.01,
      `${at}: round pills in ringLayout's cells, the middle cell empty, neighbours the gap apart: ` + JSON.stringify(c));
    next = await savedAfter(p);
    await p.locator(`${GAP} input`).evaluate((i) => { i.value = "30"; i.dispatchEvent(new Event("input", { bubbles: true })); i.dispatchEvent(new Event("change", { bubbles: true })); });
    s = await next((x) => gridLook(x, id).look.gap === 30);
    c = await cells();
    ok(!!s && !c.off && Math.abs(c.least - (c.d + 30)) < 0.01, `${at}: Between pills 30 spreads the cells 30 px apart: ` + JSON.stringify(c));
    const art = await p.$eval(`${PANE} .lk-forms .mode-card:has-text('${name}') svg.art`, (g) => [g.querySelectorAll("rect").length, g.querySelectorAll("circle[stroke-dasharray]").length]);
    ok(art.join() === "10,0", `${at}: its card draws 10 pills, whatever the ring holds, and no dashed cells: ` + art);
    // the pictures: Hexagon with 6, Square with 10, at the default gap
    if ((name === "Hexagon") === (id === "six")) {
      await p.locator(`${GAP} input`).evaluate((i) => { i.value = "12"; i.dispatchEvent(new Event("input", { bubbles: true })); i.dispatchEvent(new Event("change", { bubbles: true })); });
      await p.$eval(`${PANE} .lk-forms`, (e) => e.scrollIntoView({ block: "start" }));
      await settled(p);
      await p.screenshot({ path: path.join(out, `ring-${name.toLowerCase()}.png`) });
    }
    // back to the circle: Icons only free again and the ring's own choice (off: its labels back), its own spacing back
    await p.click(`${PANE} .lk-forms .mode-card:has-text('Circle')`);
    ok(!(await p.$eval(onlySw, (e) => e.disabled)) && (await p.getAttribute(onlySw, "aria-checked")) === "false" && !(await p.$(".ring-stage .rpill.only")) && (await shown()).join() === "true,false,true",
      `${at}: Circle frees Icons only (off again, the labels back) and brings its own spacing back`);
    await p.close();
  }

  ok(errors.length === 0, "no page errors: " + errors.join(" | "));
  await browser.close();
  console.log(n + " checks passed");
})();
