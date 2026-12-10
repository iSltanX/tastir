"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { pathToFileURL } = require("node:url");

const APP = path.resolve(__dirname, "..");
const INDEX = pathToFileURL(path.join(APP, "index.html")).href;
const FIXTURE = path.resolve(APP, "../tests/fixtures/app-simulated-session.json");

let pw = null, skipReason = null;
try {
  pw = require(process.env.TASTIR_PLAYWRIGHT_CORE || path.resolve(APP, "../../../probe/node_modules/playwright-core"));
} catch (e) { skipReason = "playwright-core not found (set TASTIR_PLAYWRIGHT_CORE): e2e skipped"; }

global.window = {};
require("../texts.js"); require("../r1-data.js");
const T = global.window.R1_TEXTS, D = global.window.R1_DATA;

async function launch() {
  return pw.chromium.launch({ headless: true, args: ["--allow-file-access-from-files"] });
}

async function newPage(browser, errors, requests) {
  const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 }, deviceScaleFactor: 2, acceptDownloads: true });
  const page = await ctx.newPage();
  page.on("console", (m) => { if (m.type() === "error") errors.push("console: " + m.text()); });
  page.on("pageerror", (e) => errors.push("pageerror: " + e.message));
  page.on("request", (r) => requests.push(r.url()));
  return { ctx, page };
}

test("the gate shows `closed` without simulation", { skip: skipReason || false }, async () => {
  const browser = await launch();
  try {
    const errors = [], requests = [];
    const { ctx, page } = await newPage(browser, errors, requests);
    await page.goto(INDEX);
    const body = await page.locator("#app").innerText();
    assert.ok(body.includes(T.closed.heading) && body.includes(T.closed.body));
    assert.equal(await page.locator("button").count(), 0, "no way in");
    assert.equal(await page.evaluate(() => localStorage.getItem("r1-session")), null);
    // simulation parameters are ignored without ?simulation=1
    await page.goto(INDEX + "?seed=7&trials=3");
    assert.ok((await page.locator("#app").innerText()).includes(T.closed.heading));
    assert.deepEqual(errors, []);
    assert.ok(requests.every((u) => u.startsWith("file:")), requests.join("\n"));
    await ctx.close();
  } finally { await browser.close(); }
});

test("full simulated session", { skip: skipReason || false, timeout: 240000 }, async () => {
  const shotDir = fs.mkdtempSync(path.join(os.tmpdir(), "r1-shots-"));
  const browser = await launch();
  try {
    const errors = [], requests = [];
    const { ctx, page } = await newPage(browser, errors, requests);
    await page.goto(INDEX + "?simulation=1&seed=7&trials=3&iti=0");
    assert.equal(await page.locator("#banner").innerText(), T.simulationBanner);

    // consent
    const text = await page.locator("#app").innerText();
    assert.ok(text.includes(T.consent.heading));
    assert.ok(text.includes("106"), "total trials in consent text (practice included, 25 cells x 4 + 6)");
    assert.equal(await page.locator("#accept").isDisabled(), true);
    await page.check("#adult");
    assert.equal(await page.locator("#accept").isDisabled(), true);
    await page.check("#agree");
    await page.click("#accept");

    // questions: required, arabic=other ends, uncorrected vision blocks
    await page.click("#next");
    assert.ok((await page.locator(".msg").innerText()).includes(T.questions.missing));
    const pick = (q, v) => page.click(`button[data-q="${q}"][data-v="${v}"]`);
    await pick("age", "25-34"); await pick("arabic", "first"); await pick("design", "none");
    await pick("vision", "uncorrected"); await pick("distance", "40-60");
    assert.ok((await page.locator(".msg").innerText()).includes(T.questions.wearCorrection));
    await page.click("#next");
    assert.ok((await page.locator("#app").innerText()).includes(T.questions.heading), "still on questions");
    await pick("vision", "normal");
    await page.click("#next");

    // instructions with two examples
    assert.ok((await page.locator("#app").innerText()).includes(T.instructions.heading));
    assert.equal(await page.locator(".example svg").count(), 2);
    assert.ok((await page.locator("body").innerText()).includes(T.instructions.exampleUp));
    await page.click("#start");

    const predictedInk = {};
    for (const c of D.cells) predictedInk[c.id] = c.predictions_e.ink;
    for (const c of D.practice_cells) predictedInk[c.id] = c.predictions_e.ink;

    const shots = {};
    let answered = 0, pausedOnce = false, blocksSeen = 0;
    const total = 6 + 25 * 4;
    const deadline = Date.now() + 200000;
    while (Date.now() < deadline) {
      const state = await page.evaluate(() => {
        const s = document.querySelector("svg.stim[data-ready]");
        if (s) return { kind: "stim", cell: s.getAttribute("data-cell"), e: parseFloat(s.getAttribute("data-e")) };
        for (const id of ["block-next", "start-main", "download"]) if (document.getElementById(id)) return { kind: id };
        return { kind: "wait" };
      });
      if (state.kind === "wait") { await page.waitForTimeout(15); continue; }
      if (state.kind === "stim") {
        const bodyClass = await page.evaluate(() => ({
          trial: document.body.classList.contains("trial"),
          cursor: getComputedStyle(document.body).cursor,
          bannerShown: getComputedStyle(document.getElementById("banner")).display !== "none",
          visibleText: document.getElementById("app").innerText.trim(),
          rects: document.querySelector("svg.stim").getBoundingClientRect().toJSON(),
        }));
        assert.ok(bodyClass.trial && bodyClass.cursor === "none" && !bodyClass.bannerShown && bodyClass.visibleText === "");
        assert.ok(Number.isInteger(bodyClass.rects.left) && Number.isInteger(bodyClass.rects.top), "integer CSS coordinates");
        const kind = state.cell === "bar" ? "bar" : "label";
        if (!shots[kind] && answered >= 6) {
          const r = bodyClass.rects, f = path.join(shotDir, `stimulus-${kind}-${state.cell}.png`);
          await page.screenshot({ path: f, clip: { x: Math.max(0, r.left - 30), y: Math.max(0, r.top - 30), width: r.width + 60, height: r.height + 60 } });
          shots[kind] = f;
        }
        if (answered === 3 && !pausedOnce) {
          pausedOnce = true;
          await page.keyboard.press("Escape");
          assert.ok((await page.locator("#app").innerText()).includes(T.pause.heading));
          await page.click("#pause-stop");
          assert.ok((await page.locator("#app").innerText()).includes(T.pause.confirmHeading));
          await page.click("#cancel-stop");
          assert.ok((await page.locator("#app").innerText()).includes(T.pause.heading));
          await page.click("#pause-resume");
          continue;
        }
        const key = state.e > predictedInk[state.cell] + 0.3 ? "ArrowDown" : "ArrowUp";
        await page.keyboard.press(key);
        answered++;
        continue;
      }
      if (state.kind === "start-main") {
        assert.equal(answered, 6);
        assert.ok((await page.locator("#app").innerText()).includes(T.practice.done));
        await page.click("#start-main");
      } else if (state.kind === "block-next") {
        blocksSeen++;
        assert.ok((await page.locator("#app").innerText()).includes(`انتهى الجزء ${blocksSeen} من 4`));
        await page.click("#block-next");
      } else if (state.kind === "download") break;
    }
    assert.equal(answered, total);
    assert.equal(blocksSeen, 3);

    // end screen, download, textarea
    assert.ok((await page.locator("#app").innerText()).includes(T.end.heading));
    const [dl] = await Promise.all([page.waitForEvent("download"), page.click("#download")]);
    const dlPath = path.join(shotDir, "downloaded.json");
    await dl.saveAs(dlPath);
    const raw = fs.readFileSync(dlPath, "utf8");
    const exp = JSON.parse(raw);
    assert.equal(dl.suggestedFilename(), `r1-${exp.participant.code}.json`);
    assert.equal(await page.locator("#export-text").inputValue(), raw);
    assert.equal(raw, JSON.stringify(exp, null, 1));
    validate(exp);

    // erase
    assert.notEqual(await page.evaluate(() => localStorage.getItem("r1-session")), null);
    await page.click("#erase");
    assert.equal(await page.evaluate(() => localStorage.getItem("r1-session")), null);

    assert.deepEqual(errors, []);
    assert.ok(requests.every((u) => u.startsWith("file:")), "non-file requests: " + requests.filter((u) => !u.startsWith("file:")).join(", "));
    assert.ok(shots.label && shots.bar, "two screenshots");

    // the tracked fixture changes on every run (random code, times): rewrite it only when asked
    if (process.env.R1_UPDATE_FIXTURE === "1") fs.writeFileSync(FIXTURE, raw);
    else fs.writeFileSync(path.join(shotDir, "session.json"), raw);
    console.log("SCREENSHOTS:", shotDir);
    console.log("  " + shots.label + "\n  " + shots.bar);
    await ctx.close();
  } finally { await browser.close(); }
});

test("resume: reload mid-session continues from the saved trials", { skip: skipReason || false, timeout: 120000 }, async () => {
  const browser = await launch();
  try {
    const errors = [], requests = [];
    const { ctx, page } = await newPage(browser, errors, requests);
    await page.goto(INDEX + "?simulation=1&seed=11&trials=3&iti=0");
    await page.check("#adult"); await page.check("#agree"); await page.click("#accept");
    for (const [q, v] of [["age", "18-24"], ["arabic", "fluent"], ["design", "some"], ["vision", "corrected"], ["distance", "60-80"]])
      await page.click(`button[data-q="${q}"][data-v="${v}"]`);
    await page.click("#next"); await page.click("#start");
    for (let n = 0; n < 6 + 5; n++) {
      if (n === 6) await page.click("#start-main");
      await page.waitForSelector("svg.stim[data-ready]");
      await page.keyboard.press("ArrowDown");
      if (n < 6) await page.waitForSelector("#feedback");
      else await page.waitForFunction((k) => JSON.parse(localStorage.getItem("r1-session")).trials.length >= k, n - 5);
    }
    // the practice feedback phase may still be running; saved state has 6 practice + 5 main
    await page.reload();
    assert.ok((await page.locator("#app").innerText()).includes(T.resume.heading));
    assert.ok((await page.locator("#app").innerText()).includes("11 من 106".replace("106", String(6 + 100))));
    await page.click("#resume-continue");
    await page.waitForSelector("svg.stim[data-ready]");
    const saved = await page.evaluate(() => JSON.parse(localStorage.getItem("r1-session")));
    assert.equal(saved.resumed, 1);
    assert.equal(saved.trials.length, 5);
    assert.deepEqual(errors, []);
    await ctx.close();
  } finally { await browser.close(); }
});

function validate(x) {
  const keys = (o, ks, what) => assert.deepEqual(Object.keys(o).sort(), ks.slice().sort(), what);
  keys(x, ["format", "simulation", "app", "collection", "participant", "consent", "device", "session", "practice", "trials", "estimates"], "top level");
  assert.equal(x.format, "tastir.r1.session/0.1");
  assert.equal(x.simulation, true);
  assert.deepEqual(x.app, { version: "r1-app/0.1", protocol: D.protocol.version, data_format: D.format, stimuli_sha256: D.stimuli_sha256, consent_version: T.CONSENT_VERSION });
  keys(x.collection, ["approved", "preregistration"], "collection");
  assert.equal(x.collection.approved, false);
  keys(x.participant, ["code", "age_band", "arabic", "design", "vision", "distance"], "participant");
  assert.match(x.participant.code, /^[ABCDEFGHJKLMNPQRSTUVWXYZ23456789]{8}$/);
  assert.deepEqual([x.participant.age_band, x.participant.arabic, x.participant.design, x.participant.vision, x.participant.distance], ["25-34", "first", "none", "normal", "40-60"]);
  assert.deepEqual(x.consent, { adult: true, participate: true, publish: false });
  keys(x.device, ["dpr", "screen", "viewport", "browser", "os", "fullscreen", "dpr_changes"], "device");
  assert.equal(x.device.dpr, 2);
  assert.ok(x.device.screen.length === 2 && x.device.screen.every(Number.isInteger));
  assert.deepEqual(x.device.viewport, [1280, 800]);
  assert.match(x.device.browser, /^\S.* \d+$/);
  assert.ok(typeof x.device.os === "string" && x.device.os.length > 0);
  assert.ok(!/Mozilla|AppleWebKit|KHTML/.test(JSON.stringify(x.device)), "no userAgent text");
  assert.equal(typeof x.device.fullscreen, "boolean");
  assert.deepEqual(x.device.dpr_changes, []);
  keys(x.session, ["seed", "date", "completed", "resumed", "duration_s", "blocks", "trials_planned", "overrides"], "session");
  assert.equal(x.session.seed, 7);
  assert.match(x.session.date, /^\d{4}-\d{2}-\d{2}$/);
  assert.equal(x.session.completed, true);
  assert.equal(x.session.resumed, 0);
  assert.ok(typeof x.session.duration_s === "number" && x.session.duration_s > 0);
  assert.equal(x.session.blocks, 4);
  assert.equal(x.session.trials_planned, 100);
  assert.deepEqual(x.session.overrides, { seed: 7, trials: 3, iti: 0 });
  assert.equal(x.practice.length, 6);
  x.practice.forEach((p, n) => {
    keys(p, ["cell", "sign", "e", "response", "correct", "rt_ms"], "practice " + n);
    const spec = D.protocol.practice[n], cell = [...D.practice_cells, ...D.cells].find((c) => c.id === spec.cell);
    assert.equal(p.cell, spec.cell); assert.equal(p.sign, spec.sign);
    assert.equal(p.e, spec.sign * cell.catch_e);
    assert.equal(p.correct, p.response === (p.sign > 0 ? "down" : "up"));
    assert.ok(Number.isInteger(p.rt_ms) && p.rt_ms >= 0);
  });
  assert.equal(x.trials.length, 100);
  const cells = Object.fromEntries(D.cells.map((c) => [c.id, c]));
  const perCell = {};
  x.trials.forEach((t, i) => {
    keys(t, ["i", "block", "cell", "kind", "j", "u", "e", "sign", "response", "rt_ms", "pos", "dpr"], "trial " + i);
    assert.equal(t.i, i);
    assert.ok(t.block >= 0 && t.block < 4);
    const c = cells[t.cell];
    assert.ok(c, "cell " + t.cell);
    if (t.kind === "quest") {
      assert.ok(Number.isInteger(t.j) && t.j >= 0 && t.j < 65);
      assert.equal(t.u, -8 + 0.25 * t.j);
      assert.equal(t.e, c.anchor + t.u);
      assert.equal(t.sign, null);
    } else {
      assert.equal(t.kind, "catch");
      assert.equal(t.j, null); assert.equal(t.u, null);
      assert.ok(t.sign === 1 || t.sign === -1);
      assert.equal(t.e, t.sign * c.catch_e);
    }
    assert.ok(t.response === "up" || t.response === "down");
    assert.ok(Number.isInteger(t.rt_ms) && t.rt_ms >= 0);
    assert.ok(t.pos.length === 2 && t.pos.every(Number.isInteger));
    assert.equal(t.dpr, 2);
    const k = (perCell[t.cell] = perCell[t.cell] || { quest: 0, catch: 0 }); k[t.kind]++;
  });
  for (const c of D.cells) assert.deepEqual(perCell[c.id], { quest: 3, catch: 1 }, c.id);
  assert.deepEqual(Object.keys(x.estimates), D.cells.map((c) => c.id));
  for (const c of D.cells) {
    const e = x.estimates[c.id];
    keys(e, ["anchor", "trials", "mu_mean", "mu_sd", "sigma_mean", "lambda_mean", "pse_e"], "estimate " + c.id);
    assert.equal(e.anchor, c.anchor); assert.equal(e.trials, 3);
    assert.equal(e.pse_e, c.anchor + e.mu_mean);
    assert.ok(e.mu_sd > 0 && e.sigma_mean > 0 && e.lambda_mean >= 0);
  }
}
