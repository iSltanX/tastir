// R1 session logic: pure, no DOM. Browser global (window.R1Session) and Node (require).
(function (root, factory) {
  if (typeof module === "object" && module.exports) module.exports = factory(require("./questplus.js"));
  else root.R1Session = factory(root.QuestPlus);
})(typeof self !== "undefined" ? self : this, function (QuestPlus) {
  "use strict";

  var APP_VERSION = "r1-app/0.1";
  var FORMAT = "tastir.r1.session/0.1";
  var CODE_ALPHABET = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

  function mulberry32(seed) {
    var a = seed >>> 0;
    return function () {
      a = a + 0x6D2B79F5 | 0;
      var t = Math.imul(a ^ a >>> 15, 1 | a);
      t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t;
      return ((t ^ t >>> 14) >>> 0) / 4294967296;
    };
  }

  function shuffle(arr, rng) {
    for (var i = arr.length - 1; i >= 1; i--) {
      var j = Math.floor(rng() * (i + 1));
      var t = arr[i]; arr[i] = arr[j]; arr[j] = t;
    }
  }

  // opts: {trialsPerCell, blocks}. Returns {items, blocks:[[start,end),...]}.
  function buildTrialList(seed, data, opts) {
    opts = opts || {};
    var proto = data.protocol;
    var tpc = opts.trialsPerCell != null ? opts.trialsPerCell : proto.trials_per_cell;
    var nBlocks = opts.blocks != null ? opts.blocks : proto.blocks;
    var rng = mulberry32(seed);
    var items = [], c, k;
    for (c = 0; c < data.cells.length; c++) {
      var id = data.cells[c].id;
      for (k = 0; k < tpc; k++) items.push({ cell: id, kind: "quest" });
      for (k = 0; k < proto.catch_per_cell; k++) items.push({ cell: id, kind: "catch" });
    }
    shuffle(items, rng);
    var signs = [], catchPos = [];
    items.forEach(function (it, i) { if (it.kind === "catch") catchPos.push(i); });
    for (k = 0; k < catchPos.length; k++) signs.push(k % 2 === 0 ? 1 : -1);
    shuffle(signs, rng);
    for (k = 0; k < catchPos.length; k++) items[catchPos[k]].sign = signs[k];
    // no immediate repeat of a cell
    for (var i = 1; i < items.length; i++) {
      if (items[i].cell === items[i - 1].cell) {
        var swapped = false;
        for (var m = i + 1; m < items.length; m++) {
          if (items[m].cell !== items[i - 1].cell) {
            var t = items[i]; items[i] = items[m]; items[m] = t;
            swapped = true;
            break;
          }
        }
        // Tail case (nothing later to swap in): swap with an earlier item that breaks no adjacency.
        for (var q = i - 2; !swapped && q >= 0; q--) {
          var a = items[i].cell, b = items[q].cell;
          if (b !== items[i - 1].cell && (i + 1 >= items.length || b !== items[i + 1].cell) &&
              (q === 0 || a !== items[q - 1].cell) && a !== items[q + 1].cell) {
            var t2 = items[i]; items[i] = items[q]; items[q] = t2;
            swapped = true;
          }
        }
      }
    }
    var jx = proto.jitter.x, jy = proto.jitter.y;
    items.forEach(function (it) {
      it.dx = Math.floor(rng() * (2 * jx + 1)) - jx;
      it.dy = Math.floor(rng() * (2 * jy + 1)) - jy;
    });
    var n = items.length, base = Math.floor(n / nBlocks), extra = n % nBlocks, blocks = [], s = 0;
    for (var b = 0; b < nBlocks; b++) {
      var len = base + (b < extra ? 1 : 0);
      blocks.push([s, s + len]);
      s += len;
    }
    items.forEach(function (it, idx) {
      for (var bb = 0; bb < blocks.length; bb++) if (idx >= blocks[bb][0] && idx < blocks[bb][1]) it.block = bb;
    });
    return { items: items, blocks: blocks };
  }

  // Returns the reason a device is refused ("dpr" | "viewport") or null.
  function deviceCheck(env, protocol) {
    var dpr = env.dpr;
    if (!(typeof dpr === "number" && isFinite(dpr) && Math.floor(dpr) === dpr && dpr >= protocol.min_dpr)) return "dpr";
    var vp = env.viewport || [0, 0];
    if (!(vp[0] >= protocol.min_viewport[0] && vp[1] >= protocol.min_viewport[1])) return "viewport";
    return null;
  }

  // Browser name and major version and OS, never the full userAgent string.
  function describeBrowser(nav) {
    var browser = "unknown", os = "unknown", ud = nav && nav.userAgentData, ua = (nav && nav.userAgent) || "";
    if (ud && ud.brands && ud.brands.length) {
      var real = ud.brands.filter(function (b) { return !/not.{0,3}a.{0,3}brand/i.test(b.brand); });
      var pick = real.filter(function (b) { return !/^chromium$/i.test(b.brand); })[0] || real[0] || ud.brands[0];
      browser = pick.brand + " " + String(pick.version).split(".")[0];
      if (ud.platform) os = ud.platform;
    }
    if (browser === "unknown") {
      var m;
      if ((m = /Edg\/(\d+)/.exec(ua))) browser = "Edge " + m[1];
      else if ((m = /Firefox\/(\d+)/.exec(ua))) browser = "Firefox " + m[1];
      else if ((m = /Chrome\/(\d+)/.exec(ua))) browser = "Chrome " + m[1];
      else if ((m = /Version\/(\d+).*Safari/.exec(ua))) browser = "Safari " + m[1];
    }
    if (os === "unknown") {
      if (/Android/i.test(ua)) os = "Android";
      else if (/iPhone|iPad|iPod/i.test(ua)) os = "iOS";
      else if (/Windows/i.test(ua)) os = "Windows";
      else if (/Mac OS X|Macintosh/i.test(ua)) os = "macOS";
      else if (/CrOS/i.test(ua)) os = "ChromeOS";
      else if (/Linux|X11/i.test(ua)) os = "Linux";
    }
    return { browser: browser, os: os };
  }

  function makeCode(randomUint32) {
    var s = "";
    for (var i = 0; i < 8; i++) s += CODE_ALPHABET[randomUint32() % CODE_ALPHABET.length];
    return s;
  }

  function localDate(d) {
    function p(n) { return (n < 10 ? "0" : "") + n; }
    return d.getFullYear() + "-" + p(d.getMonth() + 1) + "-" + p(d.getDate());
  }

  function round(x, d) { var f = Math.pow(10, d); return Math.round(x * f) / f; }

  // The running session. `state` is the serialisable record (also what localStorage holds).
  function Session(data, state) {
    this.data = data;
    this.state = state;
    this.cellsById = {};
    var self = this;
    data.cells.forEach(function (c) { self.cellsById[c.id] = c; });
    this.practiceById = {};
    data.practice_cells.forEach(function (c) { self.practiceById[c.id] = c; });
    var o = state.overrides || {};
    this.list = buildTrialList(state.seed, data, { trialsPerCell: o.trials, blocks: o.blocks });
    this.grid = QuestPlus.gridFrom(data.questplus);
    this.qp = {};
    data.cells.forEach(function (c) { self.qp[c.id] = new QuestPlus(self.grid); });
    this.pending = null;
    // rebuild each staircase from the saved trials
    state.trials.forEach(function (t) { if (t.kind === "quest") self.qp[t.cell].update(t.j, t.response); });
  }

  Session.create = function (data, init) {
    return new Session(data, {
      version: 1,
      simulation: !!init.simulation,
      seed: init.seed >>> 0,
      overrides: init.overrides || {},
      participant: init.participant,
      consent: init.consent,
      device: init.device,
      date: init.date,
      resumed: 0,
      started_at: null,
      ended_at: null,
      completed: false,
      practice: [],
      trials: [],
    });
  };

  Session.prototype.practiceCount = function () { return this.data.protocol.practice.length; };
  Session.prototype.trialCount = function () { return this.list.items.length; };
  Session.prototype.totalPlanned = function () { return this.practiceCount() + this.trialCount(); };
  Session.prototype.done = function () { return this.state.practice.length + this.state.trials.length; };

  // Practice trial n (0-based). The position jitter comes from its own generator so the main list is untouched.
  Session.prototype.practiceTrial = function (n) {
    var p = this.data.protocol.practice[n];
    var cell = this.practiceById[p.cell] || this.cellsById[p.cell];
    var rng = mulberry32((this.state.seed ^ 0x9E3779B9) + n * 7919);
    var jx = this.data.protocol.jitter.x, jy = this.data.protocol.jitter.y;
    var dx = Math.floor(rng() * (2 * jx + 1)) - jx, dy = Math.floor(rng() * (2 * jy + 1)) - jy;
    return { practice: true, i: n, cell: cell, sign: p.sign, e: p.sign * cell.catch_e, dx: dx, dy: dy };
  };

  Session.prototype.answerPractice = function (n, response, rtMs) {
    var t = this.practiceTrial(n);
    var correct = response === (t.sign > 0 ? "down" : "up");
    this.state.practice.push({ cell: t.cell.id, sign: t.sign, e: t.e, response: response, correct: correct, rt_ms: rtMs });
    return correct;
  };

  // Main trial i: the QUEST+ stimulus is computed once and kept until it is answered.
  Session.prototype.mainTrial = function (i) {
    if (this.pending && this.pending.i === i) return this.pending;
    var it = this.list.items[i], cell = this.cellsById[it.cell], t;
    if (it.kind === "quest") {
      var j = this.qp[it.cell].nextIndex();
      var st = this.data.questplus.stimuli;
      var u = st.start + st.step * j;
      t = { i: i, block: it.block, cell: cell, kind: "quest", j: j, u: u, e: cell.anchor + u, sign: null, dx: it.dx, dy: it.dy };
    } else {
      t = { i: i, block: it.block, cell: cell, kind: "catch", j: null, u: null, e: it.sign * cell.catch_e, sign: it.sign, dx: it.dx, dy: it.dy };
    }
    this.pending = t;
    return t;
  };

  Session.prototype.answerMain = function (i, response, rtMs, pos, dpr) {
    var t = this.mainTrial(i);
    if (t.kind === "quest") this.qp[t.cell.id].update(t.j, response);
    this.state.trials.push({
      i: i, block: t.block, cell: t.cell.id, kind: t.kind, j: t.j, u: t.u, e: t.e, sign: t.sign,
      response: response, rt_ms: rtMs, pos: pos, dpr: dpr,
    });
    this.pending = null;
  };

  Session.prototype.estimates = function () {
    var out = {}, self = this;
    this.data.cells.forEach(function (c) {
      var q = self.qp[c.id], e = q.estimate();
      out[c.id] = {
        anchor: c.anchor, trials: q.trials, mu_mean: e.mu_mean, mu_sd: e.mu_sd,
        sigma_mean: e.sigma_mean, lambda_mean: e.lambda_mean, pse_e: c.anchor + e.mu_mean,
      };
    });
    return out;
  };

  Session.prototype.buildExport = function (collection, texts) {
    var s = this.state, d = this.data;
    var dur = s.started_at != null && s.ended_at != null ? round((s.ended_at - s.started_at) / 1000, 1) : null;
    return {
      format: FORMAT,
      simulation: !!s.simulation,
      app: {
        version: APP_VERSION, protocol: d.protocol.version, data_format: d.format,
        stimuli_sha256: d.stimuli_sha256, consent_version: texts.CONSENT_VERSION,
      },
      collection: { approved: collection.approved === true, preregistration: collection.preregistration == null ? null : collection.preregistration },
      participant: s.participant,
      consent: s.consent,
      device: s.device,
      session: {
        seed: s.seed, date: s.date, completed: !!s.completed, resumed: s.resumed, duration_s: dur,
        blocks: this.list.blocks.length, trials_planned: this.trialCount(), overrides: s.overrides || {},
      },
      practice: s.practice,
      trials: s.trials,
      estimates: this.estimates(),
    };
  };

  Session.serialize = function (session) { return JSON.stringify(session.state); };

  return {
    APP_VERSION: APP_VERSION, FORMAT: FORMAT, CODE_ALPHABET: CODE_ALPHABET,
    mulberry32: mulberry32, shuffle: shuffle, buildTrialList: buildTrialList,
    deviceCheck: deviceCheck, describeBrowser: describeBrowser, makeCode: makeCode, localDate: localDate,
    Session: Session,
  };
});
