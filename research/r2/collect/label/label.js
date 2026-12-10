// UI glue for the R2 labelling tool. All decisions live in LabelCore (label-core.js); this file only draws and wires events.
(function () {
  'use strict';
  const C = window.LabelCore;
  const $ = (id) => document.getElementById(id);
  let task = null, state = null, shotUrl = null, selected = null, picking = false, picked = [];

  function storageKey() { return 'tastir-r2-label:' + task.task_sha256; }
  function save() {
    try { localStorage.setItem(storageKey(), JSON.stringify({ state, labeler: $('labeler').value })); } catch (e) { /* page works without it */ }
  }
  function restore() {
    try {
      const raw = localStorage.getItem(storageKey());
      if (raw) { const d = JSON.parse(raw); if (d && d.state) { state = d.state; if (d.labeler && !$('labeler').value) $('labeler').value = d.labeler; return true; } }
    } catch (e) { /* ignore */ }
    return false;
  }
  const num = (v) => (v === '' || v === null || v === undefined || !Number.isFinite(Number(v)) ? null : Number(v));
  const zoom = () => Number($('zoom').value);
  function el(tag, attrs, text) {
    const e = document.createElement(tag);
    if (attrs) for (const k of Object.keys(attrs)) e.setAttribute(k, attrs[k]);
    if (text !== undefined) e.textContent = text;
    return e;
  }

  function drawCanvas() {
    const cv = $('canvas');
    cv.textContent = '';
    if (!task) return;
    const z = zoom(), w = task.viewport.width * z, h = task.viewport.height * z;
    cv.style.width = w + 'px'; cv.style.height = h + 'px';
    if (shotUrl) { const img = el('img'); img.src = shotUrl; img.style.width = w + 'px'; img.style.height = h + 'px'; cv.appendChild(img); }
    for (const g of task.groups) {
      const l = el('div', { class: 'line' + (g.group_id === selected ? ' sel' : ''), 'data-group': g.group_id });
      l.style.left = g.edge * z + 'px';
      cv.appendChild(l);
    }
    const byId = new Map(task.elements.map((e) => [e.id, e]));
    function box(id, cls) {
      const e = byId.get(id); if (!e) return;
      const b = el('div', { class: 'box ' + cls, 'data-element': id });
      b.style.left = e.rect.x0 * z + 'px'; b.style.top = e.rect.y0 * z + 'px';
      b.style.width = (e.rect.x1 - e.rect.x0) * z + 'px'; b.style.height = (e.rect.y1 - e.rect.y0) * z + 'px';
      cv.appendChild(b);
    }
    if (selected) {
      const g = task.groups.find((x) => x.group_id === selected);
      g.members.forEach((id) => box(id, 'member'));
      g.near.forEach((id) => box(id, 'near'));
    }
    picked.forEach((id) => box(id, 'picked'));
  }

  function drawGroups() {
    const box = $('groups');
    box.textContent = '';
    if (!task) return;
    if (!task.groups.length) box.appendChild(el('p', { class: 'muted' }, 'لا مجموعات مرشّحة في هذه الصفحة.'));
    const labels = { intended: 'مقصودة (intended)', coincidental: 'مصادفة (coincidental)', unsure: 'غير متأكد (unsure)' };
    for (const g of task.groups) {
      const s = state.groups[g.group_id];
      const card = el('div', { class: 'card' + (g.group_id === selected ? ' sel' : ''), 'data-group': g.group_id });
      card.appendChild(el('div', null, g.group_id + ' · الحافة ' + g.edge.toFixed(2) + 'px · ' + g.members.length + ' عناصر'));
      const mem = el('div', { class: 'muted ltr' }, g.members.join('  ')); card.appendChild(mem);
      const row = el('div');
      for (const v of C.VERDICTS) {
        const lab = el('label'); const r = el('input', { type: 'radio', name: 'v-' + g.group_id, value: v });
        r.checked = s.verdict === v;
        r.addEventListener('change', () => { C.setVerdict(state, g.group_id, v); save(); });
        lab.appendChild(r); lab.appendChild(document.createTextNode(' ' + labels[v])); row.appendChild(lab);
      }
      card.appendChild(row);
      for (const id of g.near) {
        const lab = el('label', { class: 'near-item ltr' });
        const cb = el('input', { type: 'checkbox' }); cb.checked = s.drifted.includes(id);
        cb.addEventListener('change', () => { C.toggleDrifted(task, state, g.group_id, id); save(); });
        lab.appendChild(cb); lab.appendChild(document.createTextNode(' ' + id + ' — ينبغي أن يكون على الخط (drifted member)'));
        card.appendChild(lab);
      }
      const note = el('textarea', { placeholder: 'ملاحظة' }); note.value = s.note;
      note.addEventListener('input', () => { s.note = note.value; save(); });
      card.appendChild(note);
      card.addEventListener('click', () => { if (selected !== g.group_id) { selected = g.group_id; drawGroups(); drawCanvas(); } });
      box.appendChild(card);
    }
  }

  function drawMissed() {
    $('picked').textContent = '';
    picked.forEach((id) => $('picked').appendChild(el('span', null, id)));
    const list = $('missed-list'); list.textContent = '';
    state.missed_lines.forEach((m, i) => {
      const row = el('div', { class: 'muted ltr' }, m.elements.join(' | ') + (m.note ? ' — ' + m.note : '') + '  ');
      const b = el('button', { type: 'button' }, 'حذف');
      b.addEventListener('click', () => { C.removeMissedLine(state, i); save(); drawMissed(); });
      row.appendChild(b); list.appendChild(row);
    });
  }

  function drawScale() {
    const sc = state.scale;
    $('sizes').textContent = 'الأحجام المحسوبة: ' + task.font_sizes.map((f) => f.size + 'px (×' + f.count + ')').join('، ');
    document.querySelectorAll('input[name=declared]').forEach((r) => { r.checked = r.value === sc.declared; });
    $('kind').value = sc.kind || '';
    $('ratio').value = sc.ratio_or_step === null ? '' : sc.ratio_or_step;
    $('base').value = sc.base === null ? '' : sc.base;
    $('scale-evidence').value = sc.evidence;
    $('spacing').value = state.spacing_unit.value === null ? '' : state.spacing_unit.value;
    $('spacing-evidence').value = state.spacing_unit.evidence;
    $('columns').value = state.grid.columns === null ? '' : state.grid.columns;
    $('gutter').value = state.grid.gutter === null ? '' : state.grid.gutter;
    $('grid-evidence').value = state.grid.evidence;
    const box = $('sizes-in'); box.textContent = '';
    for (const f of task.font_sizes) {
      const lab = el('label'); const cb = el('input', { type: 'checkbox' }); cb.checked = sc.sizes_in.includes(f.size);
      cb.addEventListener('change', () => { C.toggleSize(state, f.size); save(); });
      lab.appendChild(cb); lab.appendChild(document.createTextNode(' ' + f.size + 'px  ')); box.appendChild(lab);
    }
  }

  function wireScaleInputs() {
    const sc = () => state.scale;
    document.querySelectorAll('input[name=declared]').forEach((r) => r.addEventListener('change', () => { if (state) { sc().declared = r.value; save(); } }));
    $('kind').addEventListener('change', () => { if (state) { sc().kind = $('kind').value || null; save(); } });
    $('ratio').addEventListener('input', () => { if (state) { sc().ratio_or_step = num($('ratio').value); save(); } });
    $('base').addEventListener('input', () => { if (state) { sc().base = num($('base').value); save(); } });
    $('scale-evidence').addEventListener('input', () => { if (state) { sc().evidence = $('scale-evidence').value; save(); } });
    $('spacing').addEventListener('input', () => { if (state) { state.spacing_unit.value = num($('spacing').value); save(); } });
    $('spacing-evidence').addEventListener('input', () => { if (state) { state.spacing_unit.evidence = $('spacing-evidence').value; save(); } });
    $('columns').addEventListener('input', () => { if (state) { state.grid.columns = num($('columns').value); save(); } });
    $('gutter').addEventListener('input', () => { if (state) { state.grid.gutter = num($('gutter').value); save(); } });
    $('grid-evidence').addEventListener('input', () => { if (state) { state.grid.evidence = $('grid-evidence').value; save(); } });
  }

  function loadTask(text) {
    task = C.checkTask(JSON.parse(text));
    state = null; selected = null; picked = []; picking = false;
    if (!restore()) state = C.newState(task, new Date().toISOString());
    const info = $('info'); info.textContent = '';
    info.appendChild(el('div', { class: 'ltr' }, 'capture ' + task.capture_id + ' · task ' + task.task_sha256.slice(0, 12)));
    info.appendChild(el('div', { class: 'muted' }, task.elements.length + ' عنصرًا، ' + task.groups.length + ' مجموعة مرشّحة'));
    drawGroups(); drawMissed(); drawScale(); drawCanvas();
  }

  $('task-file').addEventListener('change', async (ev) => {
    const f = ev.target.files[0]; if (!f) return;
    try { loadTask(await f.text()); $('problems').textContent = ''; }
    catch (e) { $('problems').textContent = ''; $('problems').appendChild(el('li', null, 'تعذّر تحميل المهمة: ' + e.message)); }
  });
  $('shot-file').addEventListener('change', (ev) => {
    const f = ev.target.files[0]; if (!f) return;
    if (shotUrl) URL.revokeObjectURL(shotUrl);
    shotUrl = URL.createObjectURL(f); drawCanvas();
  });
  $('zoom').addEventListener('input', drawCanvas);
  $('labeler').addEventListener('input', () => { if (task) save(); });
  $('canvas').addEventListener('click', (ev) => {
    if (!task || !picking) return;
    const r = $('canvas').getBoundingClientRect(), z = zoom();
    const hit = C.elementAt(task, (ev.clientX - r.left) / z, (ev.clientY - r.top) / z);
    if (!hit) return;
    const i = picked.indexOf(hit.id);
    if (i >= 0) picked.splice(i, 1); else picked.push(hit.id);
    drawMissed(); drawCanvas();
  });
  $('pick-toggle').addEventListener('click', () => { picking = !picking; $('pick-toggle').textContent = picking ? 'أوقف التحديد' : 'ابدأ التحديد'; });
  $('missed-add').addEventListener('click', () => {
    if (!task) return;
    try { C.addMissedLine(task, state, picked, $('missed-note').value); picked = []; $('missed-note').value = ''; save(); drawMissed(); drawCanvas(); }
    catch (e) { $('problems').textContent = ''; $('problems').appendChild(el('li', null, e.message)); }
  });
  $('export').addEventListener('click', () => {
    const pr = $('problems'); pr.textContent = '';
    if (!task) { pr.appendChild(el('li', null, 'لا مهمة محمّلة')); return; }
    try {
      const out = C.buildExport(task, state, $('labeler').value, new Date().toISOString());
      const blob = new Blob([JSON.stringify(out, null, 1) + '\n'], { type: 'application/json' });
      const a = el('a', { download: 'labels-' + task.capture_id + '-' + out.labeler_id + '.json' });
      a.href = URL.createObjectURL(blob); document.body.appendChild(a); a.click(); a.remove();
      setTimeout(() => URL.revokeObjectURL(a.href), 1000);
      pr.appendChild(el('li', { class: 'okmsg' }, 'صُدّر الملف.'));
    } catch (e) { pr.appendChild(el('li', null, e.message)); }
  });
  setInterval(() => {
    if (task && state) $('elapsed').textContent = 'المستغرق: ' + C.elapsedSeconds(state.started_at, new Date().toISOString()) + ' ث';
  }, 1000);
  wireScaleInputs();
})();
