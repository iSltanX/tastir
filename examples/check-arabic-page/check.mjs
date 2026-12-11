import { execFileSync } from 'node:child_process';
import { readdirSync, readFileSync } from 'node:fs';
import { createTastir } from '@tastir/core';

// The probe reads the page in Chromium and saves the fonts it was drawn with.
execFileSync('npx', ['--no-install', 'tastir-probe', 'page.html', '--out', 'build/fragment.json'], { stdio: 'ignore' });

const tastir = await createTastir();
for (const name of readdirSync('build/fragment.fonts')) {
  tastir.addFont(name, readFileSync(`build/fragment.fonts/${name}`));
}
// The core computes the ink of every glyph from those fonts, then checks the scene.
const scene = tastir.measure(readFileSync('build/fragment.json', 'utf8'));
const { summary, findings } = tastir.check(scene, readFileSync('contract.json', 'utf8'), { asObject: true });

console.log(`${summary.violation} violation, ${summary.pass} pass, ${summary.abstain} abstain`);
for (const { elements, outcome } of findings) {
  const why = outcome.status === 'abstain' ? outcome.reason : `${outcome.measured.value.toFixed(2)}px from centre`;
  console.log(`${outcome.status.padEnd(9)} ${elements[0].padEnd(9)} ${why}`);
}
