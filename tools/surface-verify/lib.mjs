// Shared helpers of the surface checks: a tiny assertion recorder, the repository root and the tastir binary.
// Development tooling only: nothing here is a dependency of the product.
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

export const HERE = dirname(fileURLToPath(import.meta.url));
export const ROOT = resolve(HERE, '..', '..');
export const TASTIR = resolve(ROOT, process.env.TASTIR_BIN ?? 'target/release/tastir');

export function sha256(bytes) {
  return createHash('sha256').update(bytes).digest('hex');
}

/** Records every check; `done()` prints the totals and returns the process exit code. */
export class Checks {
  constructor(title) {
    this.title = title;
    this.passed = 0;
    this.failed = [];
    this.skipped = [];
  }
  ok(name, condition, detail = '') {
    if (condition) {
      this.passed += 1;
      console.log(`  ok      ${name}`);
    } else {
      this.failed.push(name);
      console.log(`  FAILED  ${name}${detail ? `: ${detail}` : ''}`);
    }
    return Boolean(condition);
  }
  skip(name, why) {
    this.skipped.push(name);
    console.log(`  SKIPPED ${name} (${why})`);
  }
  note(text) {
    console.log(`  note    ${text}`);
  }
  done() {
    const line = `${this.title}: ${this.passed} passed, ${this.failed.length} failed, ${this.skipped.length} SKIPPED`;
    console.log(line);
    for (const f of this.failed) console.log(`  failed: ${f}`);
    return this.failed.length === 0 ? 0 : 1;
  }
}

/** Runs the tastir binary from the repository root; returns status, stdout and stderr as text. */
export function tastir(args) {
  if (!existsSync(TASTIR)) throw new Error(`${TASTIR} not found: build it with cargo build --release -p tastir-cli`);
  const r = spawnSync(TASTIR, args, { cwd: ROOT, encoding: 'utf8', maxBuffer: 256 * 1024 * 1024 });
  return { status: r.status, stdout: r.stdout, stderr: r.stderr };
}

export function readJson(path) {
  return JSON.parse(readFileSync(path, 'utf8'));
}
