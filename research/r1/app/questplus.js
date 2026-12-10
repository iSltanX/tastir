// QUEST+ for R1: a literal port of research/r1/r1/questplus.py and r1/normal.py.
// Works as a browser global (window.QuestPlus) and under Node (require).
(function (root, factory) {
  if (typeof module === "object" && module.exports) module.exports = factory();
  else root.QuestPlus = factory();
})(typeof self !== "undefined" ? self : this, function () {
  "use strict";

  var SQRT_2PI = 2.506628274631;

  // Hart (1968) as in West (2005), the same operations in the same order as normal.py.
  function cdf(x) {
    var ax = Math.abs(x), c;
    if (ax > 37.0) {
      c = 0.0;
    } else {
      var e = Math.exp(-ax * ax / 2.0);
      if (ax < 7.07106781186547) {
        var n = 3.52624965998911e-02 * ax + 0.700383064443688;
        n = n * ax + 6.37396220353165;
        n = n * ax + 33.912866078383;
        n = n * ax + 112.079291497871;
        n = n * ax + 221.213596169931;
        n = n * ax + 220.206867912376;
        var d = 8.83883476483184e-02 * ax + 1.75566716318264;
        d = d * ax + 16.064177579207;
        d = d * ax + 86.7807322029461;
        d = d * ax + 296.564248779674;
        d = d * ax + 637.333633378831;
        d = d * ax + 793.826512519948;
        d = d * ax + 440.413735824752;
        c = e * n / d;
      } else {
        var f = ax + 0.65;
        f = ax + 4.0 / f;
        f = ax + 3.0 / f;
        f = ax + 2.0 / f;
        f = ax + 1.0 / f;
        c = e / f / SQRT_2PI;
      }
    }
    return x > 0 ? 1.0 - c : c;
  }

  // Grid from R1_DATA.questplus (or the golden file's `grid`).
  function gridFrom(q) {
    var stimuli = [], mus = [], i, j;
    if (q.stimuli && !Array.isArray(q.stimuli)) {
      for (j = 0; j < q.stimuli.count; j++) stimuli.push(q.stimuli.start + q.stimuli.step * j);
    } else {
      stimuli = q.stimuli.slice();
    }
    var nMu = q.mus && !Array.isArray(q.mus) ? q.mus.count : q.mus.length;
    for (i = 0; i < nMu; i++) mus.push((i - 80) / 10);
    return { stimuli: stimuli, mus: mus, sigmas: q.sigmas.slice(), lambdas: q.lambdas.slice(), tie: q.tie };
  }

  var tableCache = [];

  // Tables shared by every QuestPlus built on the same grid (computed once).
  function tablesFor(grid) {
    var key = JSON.stringify([grid.stimuli, grid.mus, grid.sigmas, grid.lambdas]);
    for (var t = 0; t < tableCache.length; t++) if (tableCache[t].key === key) return tableCache[t].tables;
    var nS = grid.stimuli.length, nM = grid.mus.length, nG = grid.sigmas.length, nL = grid.lambdas.length;
    var nT = nM * nG * nL;
    var pmu = new Float64Array(nT), psig = new Float64Array(nT), plam = new Float64Array(nT);
    for (var i = 0; i < nM; i++) for (var k = 0; k < nG; k++) for (var l = 0; l < nL; l++) {
      var th = (i * nG + k) * nL + l;
      pmu[th] = grid.mus[i]; psig[th] = grid.sigmas[k]; plam[th] = grid.lambdas[l];
    }
    var down = new Float64Array(nS * nT), up = new Float64Array(nS * nT);
    for (var j = 0; j < nS; j++) for (var q = 0; q < nT; q++) {
      var phi = cdf((grid.stimuli[j] - pmu[q]) / psig[q]);
      var v = plam[q] / 2 + (1 - plam[q]) * phi;
      down[j * nT + q] = v;
      up[j * nT + q] = 1.0 - v;
    }
    var logPsig = new Float64Array(nT);
    for (var r = 0; r < nT; r++) logPsig[r] = Math.log(psig[r]);
    var tables = { nS: nS, nT: nT, mu: pmu, sigma: psig, lambda: plam, logSigma: logPsig, down: down, up: up };
    tableCache.push({ key: key, tables: tables });
    return tables;
  }

  function xlogx(a) { return a > 0 ? a * Math.log(a) : 0; }

  function QuestPlus(grid) {
    this.grid = grid;
    this.tie = grid.tie;
    this.T = tablesFor(grid);
    this.post = new Float64Array(this.T.nT).fill(1.0 / this.T.nT);
    this.trials = 0;
  }

  QuestPlus.cdf = cdf;
  QuestPlus.gridFrom = gridFrom;

  QuestPlus.prototype.expectedEntropy = function () {
    var T = this.T, nT = T.nT, post = this.post, out = new Float64Array(T.nS);
    for (var j = 0; j < T.nS; j++) {
      var total = 0.0, off = j * nT;
      for (var w = 0; w < 2; w++) {
        var L = w === 0 ? T.down : T.up, pr = 0.0, s = 0.0;
        for (var q = 0; q < nT; q++) {
          var joint = L[off + q] * post[q];
          pr += joint;
          if (joint > 0) s += joint * Math.log(joint);
        }
        if (pr > 0) total += pr * Math.log(pr) - s;
      }
      out[j] = total;
    }
    return out;
  };

  QuestPlus.prototype.nextIndex = function () {
    var eh = this.expectedEntropy(), min = Infinity, j;
    for (j = 0; j < eh.length; j++) if (eh[j] < min) min = eh[j];
    for (j = 0; j < eh.length; j++) if (eh[j] <= min + this.tie) return j;
    return 0;
  };

  QuestPlus.prototype.update = function (j, response) {
    var L;
    if (response === "down") L = this.T.down;
    else if (response === "up") L = this.T.up;
    else throw new Error("response " + JSON.stringify(response));
    var nT = this.T.nT, off = j * nT, post = this.post, sum = 0.0, q;
    for (q = 0; q < nT; q++) { post[q] = post[q] * L[off + q]; sum += post[q]; }
    for (q = 0; q < nT; q++) post[q] = post[q] / sum;
    this.trials += 1;
  };

  QuestPlus.prototype.estimate = function () {
    var T = this.T, nT = T.nT, post = this.post, q, muMean = 0, sg = 0, lg = 0, lam = 0;
    for (q = 0; q < nT; q++) {
      muMean += post[q] * T.mu[q];
      sg += post[q] * T.sigma[q];
      lg += post[q] * T.logSigma[q];
      lam += post[q] * T.lambda[q];
    }
    var v = 0;
    for (q = 0; q < nT; q++) v += post[q] * Math.pow(T.mu[q] - muMean, 2);
    return {
      mu_mean: muMean,
      mu_sd: Math.sqrt(Math.max(v, 0.0)),
      sigma_mean: sg,
      log_sigma_mean: lg,
      lambda_mean: lam,
    };
  };

  QuestPlus.tablesFor = tablesFor;
  return QuestPlus;
});
