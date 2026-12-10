// Browser smoke test of the labelling page from file:// (local Chromium via playwright-core in probe/node_modules).
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { createRequire } from 'node:module';

const here = path.dirname(fileURLToPath(import.meta.url));
const repo = path.resolve(here, '../../../..');
const labelPage = pathToFileURL(path.resolve(here, '../label/index.html')).href;

let chromium = null;
try { chromium = createRequire(path.join(repo, 'probe', 'package.json'))('playwright-core').chromium; } catch (e) { /* skipped below */ }

// 1x1 transparent PNG
const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=', 'base64');

function task() {
  const el = (id, x0, y0, x1, y1) => ({ id, selector: id, kind: 'text', tag: 'p', rect: { x0, y0, x1, y1 }, start_edge: x0, direction: 'ltr', text: id, font_size: 16 });
  return {
    format: 'tastir.r2.label-task/0.1', capture_id: 'smoke', scene_sha256: 'x', screenshot: null,
    viewport: { width: 400, height: 300, device_pixel_ratio: 1 }, page_direction: 'ltr', parameters: { tol: 0.5, near: 3 },
    elements: [el('#a', 20, 20, 200, 40), el('#b', 20, 60, 200, 80), el('#n', 22, 100, 200, 120), el('#p', 200, 140, 300, 160), el('#q', 150, 180, 300, 200)],
    groups: [{ group_id: 'g000', edge: 20, members: ['#a', '#b'], near: ['#n'] }],
    font_sizes: [{ size: 16, count: 5 }], skipped: {}, task_sha256: 'smoke-task',
  };
}

test('label page: load task + screenshot, decide, export', { skip: !chromium && 'playwright-core unavailable' }, async (t) => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'r2-label-smoke-'));
  const taskPath = path.join(tmp, 'smoke.task.json');
  const pngPath = path.join(tmp, 'viewport.png');
  fs.writeFileSync(taskPath, JSON.stringify(task()));
  fs.writeFileSync(pngPath, PNG);
  let browser;
  try {
    try { browser = await chromium.launch({ headless: true }); } catch (e) { t.skip('browser unavailable: ' + e.message); return; }
    const page = await browser.newPage({ acceptDownloads: true, viewport: { width: 1400, height: 900 } });
    const problems = [];
    page.on('console', (m) => { if (m.type() === 'error') problems.push(m.text()); });
    page.on('pageerror', (e) => problems.push(String(e)));
    const external = [];
    page.on('request', (r) => { if (!/^(file|blob|data):/.test(r.url())) external.push(r.url()); });
    await page.goto(labelPage);
    await page.setInputFiles('#task-file', taskPath);
    await page.setInputFiles('#shot-file', pngPath);
    await page.waitForSelector('.card[data-group=g000]');
    await page.fill('#labeler', 'smoke-rater');
    // export while incomplete must list problems and not download
    await page.click('#export');
    assert.match(await page.textContent('#problems'), /بلا حكم/);
    await page.click('.card[data-group=g000]');
    assert.equal(await page.locator('.box.member').count(), 2);
    assert.equal(await page.locator('.box.near').count(), 1);
    await page.check('input[name=v-g000][value=intended]');
    await page.check('.card[data-group=g000] .near-item input');
    // missed line by clicking two elements on the canvas (zoom 0.75)
    await page.click('#pick-toggle');
    const box = await page.locator('#canvas').boundingBox();
    for (const [x, y] of [[250, 150], [225, 190]]) await page.mouse.click(box.x + x * 0.75, box.y + y * 0.75);
    assert.equal(await page.locator('#picked span').count(), 2);
    await page.fill('#missed-note', 'right edge');
    await page.click('#missed-add');
    await page.check('input[name=declared][value=yes]');
    await page.selectOption('#kind', 'geometric');
    await page.fill('#ratio', '1.25');
    await page.fill('#scale-evidence', '--step: 1.25');
    await page.fill('#spacing', '8');
    await page.fill('#spacing-evidence', 'padding: 8px');
    const [dl] = await Promise.all([page.waitForEvent('download'), page.click('#export')]);
    const out = JSON.parse(fs.readFileSync(await dl.path(), 'utf8'));
    assert.equal(out.format, 'tastir.r2.labels/0.1');
    assert.equal(out.labeler_id, 'smoke-rater');
    assert.equal(out.task_sha256, 'smoke-task');
    assert.deepEqual(out.decisions.groups.g000, { verdict: 'intended', note: '', drifted: ['#n'] });
    assert.deepEqual(out.decisions.missed_lines, [{ elements: ['#p', '#q'], note: 'right edge' }]);
    assert.equal(out.decisions.scale.ratio_or_step, 1.25);
    assert.equal(out.decisions.spacing_unit.value, 8);
    assert.deepEqual(external, [], 'no non-local request');
    assert.deepEqual(problems, [], 'no console errors (CSP violations included)');
  } finally {
    if (browser) await browser.close();
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});
