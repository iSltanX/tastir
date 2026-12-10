"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const QuestPlus = require("../questplus.js");

const golden = JSON.parse(fs.readFileSync(path.join(__dirname, "../../golden/questplus-vectors.json"), "utf8"));
const grid = golden.grid;
const appGrid = { stimuli: grid.stimuli, mus: grid.mus, sigmas: grid.sigmas, lambdas: grid.lambdas, tie: grid.tie };

test("the grid built from R1_DATA matches the golden grid", () => {
  global.window = {};
  delete require.cache[require.resolve("../r1-data.js")];
  require("../r1-data.js");
  const g = QuestPlus.gridFrom(global.window.R1_DATA.questplus);
  assert.deepEqual(g.stimuli, grid.stimuli);
  assert.deepEqual(g.mus, grid.mus);
  assert.deepEqual(g.sigmas, grid.sigmas);
  assert.deepEqual(g.lambdas, grid.lambdas);
  assert.equal(g.tie, grid.tie);
  delete global.window;
});

test("Phi matches the golden values to 1e-15", () => {
  for (const [x, v] of golden.cdf) assert.ok(Math.abs(QuestPlus.cdf(x) - v) <= 1e-15, `Phi(${x})`);
});

test("likelihood table matches the golden values", () => {
  const qp = new QuestPlus(appGrid);
  for (const [j, theta, v] of golden.likelihood_down) {
    assert.ok(Math.abs(qp.T.down[j * qp.T.nT + theta] - v) <= 1e-15, `L[${j},${theta}]`);
  }
});

test("first expected entropy and first index", () => {
  const qp = new QuestPlus(appGrid);
  const eh = qp.expectedEntropy();
  golden.initial_expected_entropy.forEach((v, j) => assert.ok(Math.abs(eh[j] - v) <= 1e-12, `EH[${j}]`));
  assert.equal(qp.nextIndex(), golden.initial_index);
});

for (const seq of golden.sequences) {
  test(`sequence ${seq.name}: same index every trial, estimates within 1e-9`, () => {
    const qp = new QuestPlus(appGrid);
    seq.steps.forEach((s, n) => {
      assert.equal(qp.nextIndex(), s.index, `${seq.name} trial ${n}`);
      qp.update(s.index, s.response);
      const e = qp.estimate();
      for (const k of ["mu_mean", "mu_sd", "sigma_mean", "lambda_mean"]) {
        assert.ok(Math.abs(e[k] - s[k]) <= 1e-9, `${seq.name} trial ${n} ${k}: ${e[k]} vs ${s[k]}`);
      }
    });
  });
}

test("tables are shared between instances and nextIndex is fast", () => {
  const a = new QuestPlus(appGrid), b = new QuestPlus(appGrid);
  assert.equal(a.T, b.T);
  a.update(32, "up");
  const t0 = process.hrtime.bigint();
  for (let i = 0; i < 5; i++) a.nextIndex();
  const ms = Number(process.hrtime.bigint() - t0) / 1e6 / 5;
  console.log(`nextIndex: ${ms.toFixed(1)} ms`);
  assert.ok(ms < 150);
});
