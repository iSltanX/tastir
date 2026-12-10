// Pure logic of the R2 labelling tool: no DOM, no network. Works in the browser (global LabelCore)
// and under Node (module.exports) so it can be tested with `node --test`.
(function (root, factory) {
  if (typeof module === 'object' && module.exports) module.exports = factory();
  else root.LabelCore = factory();
})(typeof self !== 'undefined' ? self : this, function () {
  'use strict';

  const TOOL_VERSION = '0.1.0';
  const LABELS_FORMAT = 'tastir.r2.labels/0.1';
  const TASK_FORMAT = 'tastir.r2.label-task/0.1';
  const VERDICTS = ['intended', 'coincidental', 'unsure'];
  const DECLARED = ['yes', 'no', 'unsure'];
  const KINDS = ['geometric', 'linear', 'explicit', 'none'];

  function checkTask(task) {
    if (!task || task.format !== TASK_FORMAT) throw new Error('ليس ملف مهمة بصيغة ' + TASK_FORMAT);
    if (typeof task.task_sha256 !== 'string' || !Array.isArray(task.groups) || !Array.isArray(task.elements)) {
      throw new Error('ملف المهمة ناقص');
    }
    return task;
  }

  function newState(task, nowIso) {
    checkTask(task);
    const groups = {};
    for (const g of task.groups) groups[g.group_id] = { verdict: null, note: '', drifted: [] };
    return {
      groups,
      missed_lines: [],
      scale: { declared: null, kind: null, ratio_or_step: null, base: null, sizes_in: [], evidence: '' },
      spacing_unit: { value: null, evidence: '' },
      grid: { columns: null, gutter: null, evidence: '' },
      started_at: nowIso,
    };
  }

  function groupById(task, gid) {
    const g = task.groups.find((x) => x.group_id === gid);
    if (!g) throw new Error('مجموعة غير معروفة: ' + gid);
    return g;
  }

  function setVerdict(state, gid, verdict) {
    if (!VERDICTS.includes(verdict)) throw new Error('حكم غير صالح: ' + verdict);
    if (!state.groups[gid]) throw new Error('مجموعة غير معروفة: ' + gid);
    state.groups[gid].verdict = verdict;
    return state;
  }

  function toggleDrifted(task, state, gid, elementId) {
    const g = groupById(task, gid);
    if (!g.near.includes(elementId)) throw new Error('العنصر ليس ضمن العناصر القريبة من هذه المجموعة');
    const d = state.groups[gid].drifted;
    const i = d.indexOf(elementId);
    if (i >= 0) d.splice(i, 1); else d.push(elementId);
    d.sort();
    return state;
  }

  function addMissedLine(task, state, elementIds, note) {
    const known = new Set(task.elements.map((e) => e.id));
    const ids = Array.from(new Set(elementIds));
    if (ids.length < 2) throw new Error('الخط الفائت يحتاج عنصرين على الأقل');
    for (const id of ids) if (!known.has(id)) throw new Error('عنصر غير موجود في المهمة: ' + id);
    state.missed_lines.push({ elements: ids.sort(), note: note || '' });
    return state;
  }

  function removeMissedLine(state, index) {
    state.missed_lines.splice(index, 1);
    return state;
  }

  function toggleSize(state, size) {
    const s = state.scale.sizes_in;
    const i = s.indexOf(size);
    if (i >= 0) s.splice(i, 1); else s.push(size);
    s.sort((a, b) => a - b);
    return state;
  }

  // Smallest element box (CSS px) containing the point, or null. Used to pick elements by clicking.
  function elementAt(task, x, y) {
    let best = null, bestArea = Infinity;
    for (const e of task.elements) {
      const r = e.rect;
      if (x >= r.x0 && x <= r.x1 && y >= r.y0 && y <= r.y1) {
        const a = (r.x1 - r.x0) * (r.y1 - r.y0);
        if (a < bestArea || (a === bestArea && e.id < best.id)) { best = e; bestArea = a; }
      }
    }
    return best;
  }

  function isNum(x) { return typeof x === 'number' && Number.isFinite(x); }

  // Problems that stop an export (empty list = complete).
  function completeness(task, state) {
    const p = [];
    for (const g of task.groups) {
      if (!VERDICTS.includes(state.groups[g.group_id] && state.groups[g.group_id].verdict)) {
        p.push('المجموعة ' + g.group_id + ' بلا حكم');
      }
    }
    const sc = state.scale;
    if (!DECLARED.includes(sc.declared)) p.push('سؤال السلّم المعلن بلا جواب');
    if (sc.declared === 'yes') {
      if (!KINDS.includes(sc.kind) || sc.kind === 'none') p.push('نوع السلّم غير محدد');
      if ((sc.kind === 'geometric' || sc.kind === 'linear') && !isNum(sc.ratio_or_step)) p.push('النسبة أو الخطوة غير مكتوبة');
      if (!String(sc.evidence || '').trim()) p.push('دليل السلّم مفقود');
    }
    if (isNum(state.spacing_unit.value) && !String(state.spacing_unit.evidence || '').trim()) p.push('دليل وحدة المسافة مفقود');
    const gr = state.grid;
    if ((isNum(gr.columns) || isNum(gr.gutter)) && !String(gr.evidence || '').trim()) p.push('دليل الشبكة مفقود');
    return p;
  }

  function elapsedSeconds(startIso, endIso) {
    return Math.max(0, Math.round((Date.parse(endIso) - Date.parse(startIso)) / 1000));
  }

  function buildExport(task, state, labelerId, finishedIso, extra) {
    checkTask(task);
    const id = String(labelerId || '').trim();
    if (!id) throw new Error('معرّف المقيّم مطلوب');
    const problems = completeness(task, state);
    if (problems.length) throw new Error('المهمة غير مكتملة: ' + problems.join('؛ '));
    const groups = {};
    for (const g of task.groups) {
      const s = state.groups[g.group_id];
      groups[g.group_id] = { verdict: s.verdict, note: s.note || '', drifted: s.drifted.slice().sort() };
    }
    const sc = state.scale;
    const out = {
      format: LABELS_FORMAT,
      labeler_id: id,
      task_sha256: task.task_sha256,
      capture_id: task.capture_id,
      tool_version: TOOL_VERSION,
      started_at: state.started_at,
      finished_at: finishedIso,
      decisions: {
        groups,
        missed_lines: state.missed_lines.map((m) => ({ elements: m.elements.slice(), note: m.note || '' })),
        scale: {
          declared: sc.declared,
          kind: sc.declared === 'yes' ? sc.kind : null,
          ratio_or_step: sc.declared === 'yes' && isNum(sc.ratio_or_step) ? sc.ratio_or_step : null,
          base: sc.declared === 'yes' && isNum(sc.base) ? sc.base : null,
          sizes_in: sc.declared === 'yes' ? sc.sizes_in.slice() : [],
          evidence: sc.evidence || '',
        },
        spacing_unit: { value: isNum(state.spacing_unit.value) ? state.spacing_unit.value : null, evidence: state.spacing_unit.evidence || '' },
        grid: {
          columns: isNum(state.grid.columns) ? state.grid.columns : null,
          gutter: isNum(state.grid.gutter) ? state.grid.gutter : null,
          evidence: state.grid.evidence || '',
        },
        elapsed_seconds: elapsedSeconds(state.started_at, finishedIso),
      },
    };
    if (extra && extra.simulated) out.simulated = true;
    return out;
  }

  return { TOOL_VERSION, LABELS_FORMAT, VERDICTS, DECLARED, KINDS, checkTask, newState, setVerdict, toggleDrifted,
    addMissedLine, removeMissedLine, toggleSize, elementAt, completeness, elapsedSeconds, buildExport };
});
