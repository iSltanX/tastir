// R1 experiment app: screens, drawing, keys, temporary save and export. See SPEC.md.
(function () {
  "use strict";
  var T = window.R1_TEXTS, D = window.R1_DATA, C = window.R1_COLLECTION, S = window.R1Session;
  var P = D.protocol, KEY = "r1-session", SVGNS = "http://www.w3.org/2000/svg";
  var params = new URLSearchParams(location.search);
  var sim = params.get("simulation") === "1";
  var overrides = {};
  if (sim) {
    ["seed", "trials", "iti", "blocks"].forEach(function (k) {
      var v = params.get(k);
      if (v !== null && /^\d+$/.test(v)) overrides[k] = parseInt(v, 10);
    });
  }
  var iti = overrides.iti != null ? overrides.iti : P.iti_ms;
  var appEl = document.getElementById("app"), bannerEl = document.getElementById("banner");
  var session = null, running = false, paused = false, cur = null, timer = null, step = null, lastDpr = null;

  document.title = T.title;

  // ---------- helpers
  function el(tag, attrs, kids) {
    var n = document.createElement(tag);
    Object.keys(attrs || {}).forEach(function (k) {
      if (k === "text") n.textContent = attrs[k];
      else if (k === "class") n.className = attrs[k];
      else n.setAttribute(k, attrs[k]);
    });
    (kids || []).forEach(function (c) { n.appendChild(c); });
    return n;
  }
  function svgEl(tag, attrs) {
    var n = document.createElementNS(SVGNS, tag);
    Object.keys(attrs).forEach(function (k) { n.setAttribute(k, attrs[k]); });
    return n;
  }
  function fmt(s, o) { return s.replace(/\{(\w+)\}/g, function (m, k) { return o[k] != null ? String(o[k]) : m; }); }
  function button(text, onclick, cls, id) {
    var b = el("button", { type: "button", text: text, "class": cls || "" });
    if (id) b.id = id;
    b.addEventListener("click", onclick);
    return b;
  }
  function trialMode(on) { document.body.classList.toggle("trial", !!on); }
  function show(nodes) {
    clearTimeout(timer); timer = null; cur = null; running = false;
    trialMode(false);
    appEl.textContent = "";
    nodes.forEach(function (n) { appEl.appendChild(n); });
    window.scrollTo(0, 0);
  }
  function para(text) { return el("p", { text: text }); }
  function heading(text) { return el("h1", { text: text }); }
  function lsRemove() { try { localStorage.removeItem(KEY); } catch (e) { /* ignore */ } }
  function lsSave() {
    try { localStorage.setItem(KEY, S.Session.serialize(session)); } catch (e) { /* ignore */ }
  }
  function lsLoad() {
    try {
      var s = JSON.parse(localStorage.getItem(KEY));
      if (s && s.version === 1 && Array.isArray(s.trials) && Array.isArray(s.practice) && !!s.simulation === sim) return s;
    } catch (e) { /* ignore */ }
    return null;
  }
  function randomUint32() {
    var a = new Uint32Array(1); crypto.getRandomValues(a); return a[0];
  }
  function requestFs() {
    if (sim) return;
    try {
      var r = document.documentElement.requestFullscreen && document.documentElement.requestFullscreen();
      if (r && r.catch) r.catch(function () {});
    } catch (e) { /* ignore */ }
  }
  function exitFs() {
    try { if (document.fullscreenElement) { var r = document.exitFullscreen(); if (r && r.catch) r.catch(function () {}); } } catch (e) { /* ignore */ }
  }
  function consentTotal() {
    var tpc = overrides.trials != null ? overrides.trials : P.trials_per_cell;
    return D.cells.length * (tpc + P.catch_per_cell) + P.practice.length;
  }

  // ---------- drawing
  function buildSvg(cell, e) {
    var w = cell.width, h = cell.height;
    var svg = svgEl("svg", { width: w, height: h, viewBox: "0 0 " + w + " " + h, xmlns: SVGNS });
    svg.appendChild(svgEl("rect", {
      x: 0.5, y: 0.5, width: w - 1, height: h - 1, rx: P.button_radius,
      fill: P.colors.button_fill, stroke: P.colors.button_stroke, "stroke-width": 1,
    }));
    if (cell.kind === "bar") {
      svg.appendChild(svgEl("rect", {
        x: (w - cell.bar.width) / 2, y: h / 2 + e - cell.bar.height / 2,
        width: cell.bar.width, height: cell.bar.height, rx: cell.bar.radius, fill: P.colors.text,
      }));
    } else {
      svg.appendChild(svgEl("path", {
        d: cell.path, fill: P.colors.text,
        transform: "translate(" + cell.origin_x + ", " + (h / 2 + e + cell.b_ink) + ")",
      }));
    }
    return svg;
  }

  // ---------- gate and entry
  function showClosed() {
    show([heading(T.closed.heading), para(T.closed.body)]);
  }
  function showDevice(reason, env) {
    var msg = reason === "dpr"
      ? fmt(T.device.dpr, { dpr: env.dpr, min: P.min_dpr })
      : fmt(T.device.viewport, { w: env.viewport[0], h: env.viewport[1], minW: P.min_viewport[0], minH: P.min_viewport[1] });
    show([heading(T.device.heading), para(msg), button(T.device.reload, function () { location.reload(); }, "primary", "reload")]);
  }

  function start() {
    if (!sim && !(C && C.approved === true && typeof C.contact === "string" && C.contact.trim() !== "")) { showClosed(); return; }
    if (sim) { bannerEl.hidden = false; bannerEl.textContent = T.simulationBanner; }
    var env = { dpr: window.devicePixelRatio, viewport: [window.innerWidth, window.innerHeight] };
    if (!sim) {
      var reason = S.deviceCheck(env, P);
      if (reason) { showDevice(reason, env); return; }
    }
    var saved = lsLoad();
    if (saved) {
      var s = new S.Session(D, saved);
      if (saved.completed) { showEnd(s); return; }
      showResume(s);
      return;
    }
    showConsent();
  }

  function showResume(s) {
    show([
      heading(T.resume.heading),
      para(fmt(T.resume.body, { code: s.state.participant.code, done: s.done(), total: s.totalPlanned() })),
      button(T.resume.continue, function () { resumeSession(s); }, "primary", "resume-continue"),
      button(T.resume.restart, function () { lsRemove(); showConsent(); }, "", "resume-restart"),
    ]);
  }

  function resumeSession(s) {
    session = s;
    s.state.resumed += 1;
    lastDpr = window.devicePixelRatio;
    if (s.state.practice.length < s.practiceCount()) { s.state.practice = []; lsSave(); showInstructions(); return; }
    requestFs();
    if (s.state.trials.length === 0) { showPracticeDone(); return; }
    var i = s.state.trials.length;
    if (i >= s.trialCount()) { finish(); return; }
    var b = s.list.blocks;
    for (var k = 1; k < b.length; k++) if (b[k][0] === i) { showBlockDone(k - 1, i); return; }
    lsSave();
    stepMain(i);
  }

  // ---------- consent and questions
  function showConsent() {
    var contact = sim ? "—" : C.contact;
    var total = consentTotal();
    var vals = { total: total, minutes: Math.round(total * 2.6 / 60), contact: contact };
    var adult = el("input", { type: "checkbox", id: "adult" }), agree = el("input", { type: "checkbox", id: "agree" });
    var publish = el("input", { type: "checkbox", id: "publish" });
    var accept = button(T.consent.accept, function () {
      if (adult.checked && agree.checked) showQuestions({ adult: true, participate: true, publish: publish.checked });
    }, "primary", "accept");
    accept.disabled = true;
    function sync() { accept.disabled = !(adult.checked && agree.checked); }
    adult.addEventListener("change", sync); agree.addEventListener("change", sync);
    var nodes = [heading(T.consent.heading)];
    T.consent.paragraphs.forEach(function (p) { nodes.push(para(fmt(p, vals))); });
    nodes.push(el("label", { "class": "check" }, [adult, el("span", { text: T.consent.adult })]));
    nodes.push(el("label", { "class": "check" }, [agree, el("span", { text: T.consent.agree })]));
    nodes.push(el("label", { "class": "check" }, [publish, el("span", { text: T.consent.publish })]));
    nodes.push(accept);
    nodes.push(button(T.consent.decline, function () {
      lsRemove(); show([para(T.consent.declined)]);
    }, "", "decline"));
    show(nodes);
  }

  function showQuestions(consent) {
    var order = ["age", "arabic", "design", "vision", "distance"], ans = {}, msg = el("p", { "class": "msg", role: "alert" });
    var nodes = [heading(T.questions.heading)];
    order.forEach(function (q) {
      var fs = el("fieldset", {}, [el("legend", { text: T.questions[q].label })]), btns = [];
      Object.keys(T.questions[q].options).forEach(function (v) {
        var b = el("button", { type: "button", text: T.questions[q].options[v], "data-q": q, "data-v": v, "aria-pressed": "false" });
        b.addEventListener("click", function () {
          ans[q] = v;
          btns.forEach(function (x) { x.setAttribute("aria-pressed", x === b ? "true" : "false"); });
          msg.textContent = ans.vision === "uncorrected" ? T.questions.wearCorrection : "";
        });
        btns.push(b); fs.appendChild(b);
      });
      nodes.push(fs);
    });
    nodes.push(msg);
    nodes.push(button(T.questions.next, function () {
      if (order.some(function (q) { return !ans[q]; })) { msg.textContent = T.questions.missing; return; }
      if (ans.arabic === "other") { lsRemove(); show([para(T.questions.notEligible)]); return; }
      if (ans.vision === "uncorrected") { msg.textContent = T.questions.wearCorrection; return; }
      beginSession(consent, ans);
    }, "primary", "next"));
    show(nodes);
  }

  function beginSession(consent, ans) {
    var br = S.describeBrowser(navigator);
    var seed = overrides.seed != null ? overrides.seed >>> 0 : randomUint32();
    var ov = {};
    Object.keys(overrides).forEach(function (k) { ov[k] = overrides[k]; });
    session = S.Session.create(D, {
      simulation: sim, seed: seed, overrides: ov,
      participant: { code: S.makeCode(randomUint32), age_band: ans.age, arabic: ans.arabic, design: ans.design, vision: ans.vision, distance: ans.distance },
      consent: consent,
      device: {
        dpr: window.devicePixelRatio, screen: [window.screen.width, window.screen.height], viewport: [window.innerWidth, window.innerHeight],
        browser: br.browser, os: br.os, fullscreen: null, dpr_changes: [],
      },
      date: S.localDate(new Date()),
    });
    lastDpr = window.devicePixelRatio;
    lsSave();
    showInstructions();
  }

  // ---------- instructions
  function exampleNode(cell, e, caption) {
    var stage = el("div", { "class": "stage" });
    var svg = buildSvg(cell, e);
    svg.style.position = "absolute";
    svg.style.left = Math.round((140 - cell.width) / 2) + "px";
    svg.style.top = Math.round((70 - cell.height) / 2) + "px";
    stage.appendChild(svg);
    return el("div", { "class": "example" }, [stage, el("div", { text: caption })]);
  }
  function showInstructions() {
    var ex = D.practice_cells.filter(function (c) { return c.kind === "label"; })[0] || D.cells[0];
    var nodes = [heading(T.instructions.heading)];
    T.instructions.paragraphs.forEach(function (p) { nodes.push(para(p)); });
    nodes.push(para(T.instructions.up)); nodes.push(para(T.instructions.down));
    nodes.push(el("div", { "class": "examples" }, [
      exampleNode(ex, -ex.catch_e, T.instructions.exampleUp),
      exampleNode(ex, ex.catch_e, T.instructions.exampleDown),
    ]));
    T.instructions.more.forEach(function (p) { nodes.push(para(p)); });
    nodes.push(button(T.instructions.start, function () { requestFs(); stepPractice(0); }, "primary", "start"));
    show(nodes);
  }

  // ---------- trial machinery
  function enterTrials(fn) {
    running = true; paused = false; step = fn;
    trialMode(true); appEl.textContent = "";
  }
  function noteDevice() {
    var d = session.state.device, dpr = window.devicePixelRatio;
    if (lastDpr !== null && dpr !== lastDpr) d.dpr_changes.push({ after: session.done(), dpr: dpr });
    lastDpr = dpr;
  }
  // blank (inter-trial interval), compute inside it, then show the stimulus.
  function runTrial(compute, trial, onAnswer) {
    var t0 = performance.now();
    appEl.textContent = ""; cur = null;
    var tr = compute();
    var wait = Math.max(0, iti - (performance.now() - t0));
    timer = setTimeout(function () { timer = null; present(tr, onAnswer); }, wait);
  }
  function present(tr, onAnswer) {
    noteDevice();
    var cell = tr.cell, svg = buildSvg(cell, tr.e);
    var left = Math.round(window.innerWidth / 2 - cell.width / 2) + tr.dx;
    var top = Math.round(window.innerHeight / 2 - cell.height / 2) + tr.dy;
    svg.setAttribute("class", "stim");
    svg.style.left = left + "px"; svg.style.top = top + "px";
    if (sim) { svg.setAttribute("data-cell", cell.id); svg.setAttribute("data-e", String(tr.e)); }
    appEl.textContent = "";
    appEl.appendChild(svg);
    var fs = !!document.fullscreenElement, c = { shownAt: null, tr: tr, onAnswer: onAnswer, pos: [left, top] };
    c.fs = fs;
    cur = c;
    requestAnimationFrame(function (ts) {
      if (cur !== c) return;
      c.shownAt = ts;
      if (sim) svg.setAttribute("data-ready", "1");
    });
  }

  document.addEventListener("keydown", function (ev) {
    if (ev.key === "Escape") {
      if (running && !paused) { ev.preventDefault(); pause(); }
      return;
    }
    if (!cur || cur.shownAt === null || ev.repeat) return;
    var resp = ev.key === P.keys.up ? "up" : ev.key === P.keys.down ? "down" : null;
    if (!resp) return;
    ev.preventDefault();
    var c = cur; cur = null;
    var rt = Math.max(0, Math.round((ev.timeStamp || performance.now()) - c.shownAt));
    appEl.textContent = "";
    c.onAnswer(resp, rt, c);
  });
  document.addEventListener("fullscreenchange", function () {
    if (!sim && running && !paused && !document.fullscreenElement) pause();
  });

  function stepPractice(n) {
    n = Math.max(n, session.state.practice.length);
    enterTrials(function () { stepPractice(n); });
    if (n >= session.practiceCount()) { showPracticeDone(); return; }
    if (session.state.started_at == null) session.state.started_at = Date.now();
    var trial = session.practiceTrial(n);
    runTrial(function () { return trial; }, trial, function (resp, rt) {
      var ok = session.answerPractice(n, resp, rt);
      session.state.ended_at = Date.now();
      lsSave();
      var text = ok ? T.practice.correct : (trial.sign < 0 ? T.practice.wasUp : T.practice.wasDown);
      appEl.appendChild(el("div", { "class": "feedback", id: "feedback", text: text }));
      timer = setTimeout(function () { timer = null; stepPractice(n + 1); }, 1000);
    });
  }

  function showPracticeDone() {
    show([para(T.practice.done), button(T.practice.startMain, function () { stepMain(0); }, "primary", "start-main")]);
  }

  function stepMain(i) {
    enterTrials(function () { stepMain(i); });
    if (i >= session.trialCount()) { finish(); return; }
    var trial;
    runTrial(function () { trial = session.mainTrial(i); return trial; }, null, function (resp, rt, c) {
      var d = session.state.device;
      if (d.fullscreen === null) d.fullscreen = c.fs; else if (!c.fs) d.fullscreen = false;
      session.answerMain(i, resp, rt, c.pos, window.devicePixelRatio);
      session.state.ended_at = Date.now();
      lsSave();
      var next = i + 1, bl = session.list.blocks[trial.block];
      if (next >= session.trialCount()) finish();
      else if (next === bl[1]) showBlockDone(trial.block, next);
      else stepMain(next);
    });
  }

  function showBlockDone(b, next) {
    show([
      para(fmt(T.block.done, { n: b + 1, blocks: session.list.blocks.length })),
      button(T.block.next, function () { requestFs(); stepMain(next); }, "primary", "block-next"),
      el("p", {}, [button(T.pause.stop, function () { confirmStop(function () { showBlockDone(b, next); }); }, "link", "stop-link")]),
    ]);
  }

  // ---------- pause and stop
  function pause() {
    var resume = step;
    showPause(resume);
    paused = true;
  }
  function showPause(resume) {
    show([
      heading(T.pause.heading),
      button(T.pause.resume, function () { requestFs(); resume(); }, "primary", "pause-resume"),
      button(T.pause.stop, function () { confirmStop(function () { showPause(resume); paused = true; }); }, "", "pause-stop"),
    ]);
  }
  function confirmStop(back) {
    var cancel = button(T.pause.cancel, back, "primary", "cancel-stop");
    show([
      heading(T.pause.confirmHeading), para(T.pause.confirmBody),
      cancel,
      button(T.pause.confirmStop, function () {
        lsRemove(); exitFs(); show([para(T.pause.stopped)]);
      }, "danger", "confirm-stop"),
    ]);
    cancel.focus();
  }

  // ---------- end
  function finish() {
    session.state.completed = true;
    session.state.ended_at = Date.now();
    lsSave();
    exitFs();
    showEnd(session);
  }

  function showEnd(s) {
    session = s;
    var obj = s.buildExport(C, T), text = JSON.stringify(obj, null, 1);
    var filename = "r1-" + s.state.participant.code + ".json";
    var note = el("p", { "class": "ok", id: "note", role: "status" });
    var ta = el("textarea", { readonly: "readonly", id: "export-text", "aria-label": filename });
    ta.value = text;
    var erase = button(T.end.erase, function () {
      lsRemove(); note.textContent = T.end.erased; erase.disabled = true;
    }, "", "erase");
    show([
      heading(T.end.heading), para(T.end.purpose),
      para(fmt(T.end.code, { code: s.state.participant.code })),
      para(T.end.send),
      button(T.end.download, function () {
        var url = URL.createObjectURL(new Blob([text], { type: "application/json" }));
        var a = el("a", { href: url, download: filename });
        document.body.appendChild(a); a.click(); a.remove();
        setTimeout(function () { URL.revokeObjectURL(url); }, 4000);
        note.textContent = fmt(T.end.downloaded, { filename: filename });
      }, "primary", "download"),
      note,
      para(T.end.fallback), ta,
      button(T.end.copy, function () {
        var done = function () { note.textContent = T.end.copied; };
        if (navigator.clipboard && navigator.clipboard.writeText) navigator.clipboard.writeText(text).then(done, function () { ta.select(); document.execCommand("copy"); done(); });
        else { ta.select(); document.execCommand("copy"); done(); }
      }, "", "copy"),
      erase,
    ]);
  }

  start();
})();
