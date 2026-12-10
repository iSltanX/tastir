'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const C = require('../label/label-core.js');

function task() {
  return {
    format: 'tastir.r2.label-task/0.1', capture_id: 'cap', task_sha256: 'abc',
    viewport: { width: 400, height: 300, device_pixel_ratio: 1 },
    elements: [
      { id: 'a', rect: { x0: 10, y0: 10, x1: 110, y1: 30 } },
      { id: 'b', rect: { x0: 10, y0: 40, x1: 90, y1: 60 } },
      { id: 'n', rect: { x0: 12, y0: 70, x1: 80, y1: 90 } },
      { id: 'big', rect: { x0: 0, y0: 0, x1: 400, y1: 300 } },
    ],
    groups: [{ group_id: 'g000', edge: 10, members: ['a', 'b'], near: ['n'] }],
    font_sizes: [{ size: 16, count: 3 }],
  };
}
const NOW = '2026-01-01T00:00:00.000Z', LATER = '2026-01-01T00:01:30.000Z';

function completed() {
  const t = task(), s = C.newState(t, NOW);
  C.setVerdict(s, 'g000', 'intended');
  s.scale.declared = 'no';
  return [t, s];
}

test('newState starts empty and incomplete', () => {
  const [t] = completed();
  const s = C.newState(t, NOW);
  assert.equal(s.groups.g000.verdict, null);
  assert.ok(C.completeness(t, s).length >= 2);
});

test('verdict validation', () => {
  const t = task(), s = C.newState(t, NOW);
  assert.throws(() => C.setVerdict(s, 'g000', 'maybe'));
  assert.throws(() => C.setVerdict(s, 'g999', 'intended'));
});

test('drifted only for near members, toggles', () => {
  const t = task(), s = C.newState(t, NOW);
  assert.throws(() => C.toggleDrifted(t, s, 'g000', 'a'));
  C.toggleDrifted(t, s, 'g000', 'n');
  assert.deepEqual(s.groups.g000.drifted, ['n']);
  C.toggleDrifted(t, s, 'g000', 'n');
  assert.deepEqual(s.groups.g000.drifted, []);
});

test('missed lines need two known distinct elements', () => {
  const t = task(), s = C.newState(t, NOW);
  assert.throws(() => C.addMissedLine(t, s, ['a'], ''));
  assert.throws(() => C.addMissedLine(t, s, ['a', 'a'], ''));
  assert.throws(() => C.addMissedLine(t, s, ['a', 'zzz'], ''));
  C.addMissedLine(t, s, ['b', 'a'], 'note');
  assert.deepEqual(s.missed_lines, [{ elements: ['a', 'b'], note: 'note' }]);
  C.removeMissedLine(s, 0);
  assert.equal(s.missed_lines.length, 0);
});

test('elementAt picks the smallest box containing the point', () => {
  const t = task();
  assert.equal(C.elementAt(t, 50, 20).id, 'a');
  assert.equal(C.elementAt(t, 200, 200).id, 'big');
  assert.equal(C.elementAt(t, 500, 500), null);
});

test('completeness: scale rules', () => {
  const [t, s] = completed();
  assert.deepEqual(C.completeness(t, s), []);
  s.scale.declared = 'yes';
  assert.ok(C.completeness(t, s).length >= 2);
  s.scale.kind = 'geometric';
  s.scale.ratio_or_step = 1.25;
  s.scale.evidence = '--step: 1.25';
  assert.deepEqual(C.completeness(t, s), []);
  s.spacing_unit.value = 8;
  assert.equal(C.completeness(t, s).length, 1);
  s.spacing_unit.evidence = 'padding: 8px';
  assert.deepEqual(C.completeness(t, s), []);
});

test('export of a complete state', () => {
  const [t, s] = completed();
  C.toggleDrifted(t, s, 'g000', 'n');
  s.groups.g000.note = 'ok';
  const out = C.buildExport(t, s, ' rater-1 ', LATER);
  assert.equal(out.format, 'tastir.r2.labels/0.1');
  assert.equal(out.labeler_id, 'rater-1');
  assert.equal(out.task_sha256, 'abc');
  assert.equal(out.started_at, NOW);
  assert.equal(out.finished_at, LATER);
  assert.equal(out.decisions.elapsed_seconds, 90);
  assert.deepEqual(out.decisions.groups.g000, { verdict: 'intended', note: 'ok', drifted: ['n'] });
  assert.equal(out.decisions.scale.declared, 'no');
  assert.equal(out.decisions.scale.kind, null);
  assert.equal(out.simulated, undefined);
});

test('export refuses an incomplete state or missing labeler', () => {
  const t = task(), s = C.newState(t, NOW);
  assert.throws(() => C.buildExport(t, s, 'x', LATER), /غير مكتملة/);
  const [t2, s2] = completed();
  assert.throws(() => C.buildExport(t2, s2, '  ', LATER), /معرّف المقيّم/);
});

test('sizes toggle keeps numeric order; scale details dropped unless declared', () => {
  const [t, s] = completed();
  C.toggleSize(s, 20); C.toggleSize(s, 12); C.toggleSize(s, 16); C.toggleSize(s, 20);
  assert.deepEqual(s.scale.sizes_in, [12, 16]);
  s.scale.kind = 'linear'; // declared is 'no': must not leak into the export
  const out = C.buildExport(t, s, 'r', LATER);
  assert.deepEqual(out.decisions.scale.sizes_in, []);
  assert.equal(out.decisions.scale.kind, null);
});

test('checkTask rejects other formats', () => {
  assert.throws(() => C.checkTask({ format: 'x' }));
});
