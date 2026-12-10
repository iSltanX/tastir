"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
global.window = {};
require("../r1-data.js");
const DATA = global.window.R1_DATA;
const S = require("../session.js");

function counts(items) {
  const m = {};
  for (const it of items) { const k = it.cell + "|" + it.kind; m[k] = (m[k] || 0) + 1; }
  return m;
}

test("1000 seeds: counts, catch-sign balance, no repeats, blocks cover the list", () => {
  const p = DATA.protocol;
  for (let seed = 1; seed <= 1000; seed++) {
    const { items, blocks } = S.buildTrialList(seed, DATA);
    assert.equal(items.length, DATA.cells.length * (p.trials_per_cell + p.catch_per_cell));
    const c = counts(items);
    for (const cell of DATA.cells) {
      assert.equal(c[cell.id + "|quest"], p.trials_per_cell, `seed ${seed} ${cell.id}`);
      assert.equal(c[cell.id + "|catch"], p.catch_per_cell, `seed ${seed} ${cell.id}`);
    }
    const signs = items.filter((x) => x.kind === "catch").map((x) => x.sign);
    assert.ok(signs.every((s) => s === 1 || s === -1));
    assert.ok(Math.abs(signs.reduce((a, b) => a + b, 0)) <= 1, `seed ${seed} signs`);
    for (let i = 1; i < items.length; i++) assert.notEqual(items[i].cell, items[i - 1].cell, `seed ${seed} at ${i}`);
    assert.equal(blocks.length, p.blocks);
    let pos = 0;
    for (const [a, b] of blocks) { assert.equal(a, pos); assert.ok(b > a); pos = b; }
    assert.equal(pos, items.length);
    const sizes = blocks.map(([a, b]) => b - a);
    assert.ok(Math.max(...sizes) - Math.min(...sizes) <= 1);
    assert.ok(sizes[0] >= sizes[sizes.length - 1]);
    for (const it of items) {
      assert.ok(Math.abs(it.dx) <= p.jitter.x && Math.abs(it.dy) <= p.jitter.y);
      assert.ok(Number.isInteger(it.dx) && Number.isInteger(it.dy));
    }
  }
});

test("same seed gives the same list, a different seed a different one", () => {
  const a = JSON.stringify(S.buildTrialList(42, DATA));
  assert.equal(a, JSON.stringify(S.buildTrialList(42, DATA)));
  assert.notEqual(a, JSON.stringify(S.buildTrialList(43, DATA)));
});

test("overrides: trials per cell and blocks", () => {
  const { items, blocks } = S.buildTrialList(7, DATA, { trialsPerCell: 3, blocks: 4 });
  assert.equal(items.length, 25 * 4);
  assert.equal(blocks.length, 4);
});

test("mulberry32 is deterministic and in [0,1)", () => {
  const a = S.mulberry32(5), b = S.mulberry32(5);
  for (let i = 0; i < 100; i++) { const x = a(); assert.equal(x, b()); assert.ok(x >= 0 && x < 1); }
});

test("device check", () => {
  const p = DATA.protocol, vp = [1400, 800];
  assert.equal(S.deviceCheck({ dpr: 1, viewport: vp }, p), "dpr");
  assert.equal(S.deviceCheck({ dpr: 1.5, viewport: vp }, p), "dpr");
  assert.equal(S.deviceCheck({ dpr: 2, viewport: vp }, p), null);
  assert.equal(S.deviceCheck({ dpr: 2.2, viewport: vp }, p), "dpr");
  assert.equal(S.deviceCheck({ dpr: 3, viewport: vp }, p), null);
  assert.equal(S.deviceCheck({ dpr: 2, viewport: [799, 800] }, p), "viewport");
  assert.equal(S.deviceCheck({ dpr: 2, viewport: [1400, 599] }, p), "viewport");
  assert.equal(S.deviceCheck({ dpr: 2, viewport: [800, 600] }, p), null);
});

test("browser description never carries the full userAgent", () => {
  const ua = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Safari/537.36";
  const r = S.describeBrowser({ userAgent: ua });
  assert.deepEqual(r, { browser: "Chrome 159", os: "macOS" });
  const r2 = S.describeBrowser({ userAgent: ua, userAgentData: { brands: [{ brand: "Not;A=Brand", version: "99" }, { brand: "Chromium", version: "159" }, { brand: "Google Chrome", version: "159" }], platform: "macOS" } });
  assert.deepEqual(r2, { browser: "Google Chrome 159", os: "macOS" });
});

test("participant code alphabet", () => {
  let n = 0;
  const code = S.makeCode(() => n++);
  assert.equal(code.length, 8);
  assert.ok([...code].every((c) => S.CODE_ALPHABET.includes(c)));
});

test("a session replays from its saved trials to the same staircase state", () => {
  const init = { seed: 9, simulation: true, overrides: { trials: 3 }, participant: {}, consent: {}, device: {}, date: "2027-01-01" };
  const s = S.Session.create(DATA, init);
  for (let i = 0; i < 40; i++) {
    const t = s.mainTrial(i);
    s.answerMain(i, t.e > t.cell.predictions_e.ink ? "down" : "up", 500, [0, 0], 2);
  }
  const copy = new S.Session(DATA, JSON.parse(S.Session.serialize(s)));
  assert.deepEqual(copy.estimates(), s.estimates());
  assert.equal(JSON.stringify(copy.mainTrial(40)), JSON.stringify(s.mainTrial(40)));
});
