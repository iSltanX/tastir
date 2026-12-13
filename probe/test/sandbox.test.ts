// The Chromium sandbox of the probe (launch decision of 2026-12-11): on by default, off only by
// TASTIR_PROBE_NO_SANDBOX=1, and a launch that fails with it names that exit.
// The pure checks need nothing. The browser checks need playwright-core (npm --prefix probe ci) and
// its Chromium headless shell; without playwright-core (the CI job of the pure parts) they are
// skipped, and say so.
//
// Run: node --test probe/test/sandbox.test.ts

import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { chmodSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

import { NO_SANDBOX_ENV, ProbeLaunchError, SandboxSettingError, launchFailure, sandboxEnabled, sandboxOffWarning } from '../src/sandbox.ts';

const HERE = dirname(fileURLToPath(import.meta.url));
const CLI = join(HERE, '../src/cli.ts');

describe('the sandbox setting (pure)', () => {
  it('is on when TASTIR_PROBE_NO_SANDBOX is unset, empty or 0', () => {
    assert.equal(NO_SANDBOX_ENV, 'TASTIR_PROBE_NO_SANDBOX');
    assert.equal(sandboxEnabled({}), true);
    assert.equal(sandboxEnabled({ [NO_SANDBOX_ENV]: '' }), true);
    assert.equal(sandboxEnabled({ [NO_SANDBOX_ENV]: '0' }), true);
    // Other variables do not touch it.
    assert.equal(sandboxEnabled({ TASTIR_NO_SANDBOX: '1', PLAYWRIGHT_CHROMIUM_SANDBOX: '0', CI: 'true' }), true);
  });
  it('is off only for TASTIR_PROBE_NO_SANDBOX=1', () => {
    assert.equal(sandboxEnabled({ [NO_SANDBOX_ENV]: '1' }), false);
  });
  it('refuses any other value rather than guess, naming the variable and its values', () => {
    for (const v of ['true', 'yes', 'false', 'off', ' 1', '1 ', '2', 'TRUE']) {
      assert.throws(() => sandboxEnabled({ [NO_SANDBOX_ENV]: v }), (e: Error) => {
        assert.ok(e instanceof SandboxSettingError);
        assert.match(e.message, /TASTIR_PROBE_NO_SANDBOX is ".*": set it to 1 .* or leave it unset \(or 0\)/);
        return true;
      });
    }
  });
  it('says, when off, that a hostile page is not contained', () => {
    assert.match(sandboxOffWarning(), /sandbox is off \(TASTIR_PROBE_NO_SANDBOX=1\): a hostile page is not contained/);
  });
});

describe('a failed launch (pure)', () => {
  // What playwright-core 1.65.2 throws when Chromium finds no usable sandbox (its rewritten startup log).
  const playwrightSays = new Error([
    'browserType.launch: Target page, context or browser has been closed',
    'Browser logs:',
    '',
    'Chromium sandboxing failed!',
    '================================',
    'To avoid the sandboxing issue, do either of the following:',
    '  - (preferred): Configure your environment to support sandboxing',
    "  - (alternative): Launch Chromium without sandbox using 'chromiumSandbox: false' option",
    '================================',
  ].join('\n'));

  it('with the sandbox on, leads with the cause and names the exit', () => {
    const e = launchFailure(playwrightSays, true);
    assert.ok(e instanceof ProbeLaunchError);
    assert.equal(e.cause, playwrightSays);
    assert.match(e.message, /^Chromium could not start with its sandbox/);
    assert.match(e.message, /set TASTIR_PROBE_NO_SANDBOX=1 to run it without one/);
    assert.match(e.message, /measure only pages you trust/);
    // playwright-core's advice is an option of its API, not something a user of the probe can set.
    assert.doesNotMatch(e.message, /chromiumSandbox: false/);
    assert.match(e.message, /Set TASTIR_PROBE_NO_SANDBOX=1, the probe's way to launch Chromium without its sandbox/);
  });
  it('with the sandbox on and another cause, still names the exit, without claiming the sandbox is the cause', () => {
    const e = launchFailure(new Error('browserType.launch: Timeout 180000ms exceeded.'), true);
    assert.ok(e instanceof ProbeLaunchError);
    assert.match(e.message, /^Chromium did not start\. The probe runs it with its sandbox on; if the sandbox is the cause/);
    assert.match(e.message, /TASTIR_PROBE_NO_SANDBOX=1/);
    assert.match(e.message, /Timeout 180000ms exceeded/);
  });
  it('with no browser at all, does not suggest turning the sandbox off', () => {
    for (const m of ["browserType.launch: Executable doesn't exist at /nowhere/chrome-headless-shell", 'spawn /nowhere/chrome ENOENT']) {
      const e = new Error(m);
      assert.equal(launchFailure(e, true), e);
    }
  });
  it('recognises the other signs of a missing sandbox (root, user namespaces)', () => {
    for (const log of [
      'Running as root without --no-sandbox is not supported. See https://crbug.com/638180.',
      'Failed to move to new namespace: PID namespaces supported, Network namespace supported, but failed: errno = Operation not permitted',
      'The SUID sandbox helper binary was found, but is not configured correctly (crbug.com/357670)',
    ]) {
      assert.match(launchFailure(new Error(log), true).message, /^Chromium could not start with its sandbox/);
    }
  });
  it('with the sandbox off, leaves the error as it is', () => {
    const e = new Error('anything');
    assert.equal(launchFailure(e, false), e);
  });
});

describe('no other way to launch Chromium (static)', () => {
  const ROOT = join(HERE, '../..');
  const read = (rel: string) => readFileSync(join(ROOT, rel), 'utf8');
  const sources = (dir: string, ext: RegExp): string[] =>
    readdirSync(join(ROOT, dir), { recursive: true, encoding: 'utf8' })
      .filter((f) => ext.test(f) && !f.split(sep).includes('node_modules'))
      .map((f) => join(dir, f));
  const LAUNCH = /\.(?:launch|launchPersistentContext|launchServer)\s*\(/;

  it('the probe launches Chromium only through src/browser.ts, which asks for the sandbox', () => {
    const launching = [...sources('probe/src', /\.ts$/), ...sources('probe/tools', /\.ts$/), ...sources('conformance/probe-pages', /\.ts$/)]
      .filter((f) => LAUNCH.test(read(f)));
    assert.deepEqual(launching, [join('probe/src', 'browser.ts')]);
    const launcher = read('probe/src/browser.ts');
    assert.match(launcher, /chromium\.launch\(\{ headless: true, executablePath, chromiumSandbox: sandbox, args: LAUNCH_ARGS \}\)/);
    // Nothing else is passed: a switch here could undo the sandbox.
    assert.match(launcher, /LAUNCH_ARGS = \['--font-render-hinting=none'\];/);
  });
  it('the browser of the package verification runs with the sandbox too', () => {
    const text = read('tools/package/browser.mjs');
    const launches = text.match(new RegExp(LAUNCH.source, 'g')) ?? [];
    assert.equal(launches.length, 1);
    assert.match(text, /chromium\.launch\(\{ headless: true, chromiumSandbox: true \}\)/);
  });
  // src/sandbox.ts names both, to recognise playwright-core's advice; it is the one exception.
  it('nothing turns the sandbox off by hand (--no-sandbox, chromiumSandbox: false)', () => {
    const files = [
      ...sources('probe/src', /\.ts$/), ...sources('probe/tools', /\.ts$/), ...sources('tools', /\.(?:mjs|js|ts|py)$/),
      ...sources('scripts', /\.sh$/), ...sources('crates', /\.rs$/), ...sources('.github', /\.ya?ml$/),
    ];
    const offenders = files.filter((f) => f !== join('probe/src', 'sandbox.ts') && /--no-sandbox|chromiumSandbox:\s*false/.test(read(f)));
    assert.deepEqual(offenders, []);
  });
});

// --- with the browser ---

let playwright: typeof import('playwright-core') | null = null;
try {
  playwright = await import('playwright-core');
} catch {
  playwright = null;
}
const noBrowser = playwright ? false : 'playwright-core is not installed (npm --prefix probe ci): the browser checks are skipped';

/**
 * The command lines of the Chromium processes this test started (the descendants of this Node
 * process, from `ps`: other sessions on the machine run browsers too), each with its process type
 * (`browser` for the main one). headless shell refuses `Browser.getBrowserCommandLine` (it wants
 * --enable-automation), so the process table is read instead. Unix only.
 */
function chromiumProcesses(): { type: string; args: string }[] {
  const rows = execFileSync('ps', ['-A', '-o', 'pid=,ppid=,args='], { encoding: 'utf8' })
    .split('\n')
    .map((l) => /^\s*(\d+)\s+(\d+)\s+(.*)$/.exec(l))
    .filter((m): m is RegExpExecArray => m !== null)
    .map((m) => ({ pid: Number(m[1]), ppid: Number(m[2]), args: m[3] }));
  const mine = new Set([process.pid]);
  for (let grew = true; grew;) {
    grew = false;
    for (const r of rows) if (mine.has(r.ppid) && !mine.has(r.pid)) { mine.add(r.pid); grew = true; }
  }
  // Chromium's processes, without its crash reporter (chrome_crashpad_handler has no --type and
  // is not the browser); the main process is the one without --type.
  return rows
    .filter((r) => r.pid !== process.pid && mine.has(r.pid) && /chrom/i.test(r.args) && !/crashpad/i.test(r.args) && !/^ps\s/.test(r.args))
    .map((r) => ({ type: /--type=(\S+)/.exec(r.args)?.[1] ?? 'browser', args: r.args }));
}

/** Launch through the probe's launcher, open a page (so a renderer runs), and list the processes. */
async function launchAndList(value: string | undefined): Promise<{ sandbox: boolean; procs: { type: string; args: string }[] }> {
  const { launchChromium } = await import('../src/browser.ts');
  const { browser, sandbox } = await launchChromium(undefined, envWith(value));
  try {
    const p = await browser.newPage();
    await p.setContent('<p>نص</p>');
    return { sandbox, procs: chromiumProcesses() };
  } finally {
    await browser.close();
  }
}

const noPs = process.platform === 'win32' ? 'the processes are read with ps (macOS, Linux)' : false;

/** A stand-in for Chromium that fails as Chromium does when it finds no usable sandbox (Linux). */
function fakeChromium(dir: string): string {
  const p = join(dir, 'chrome-without-sandbox');
  writeFileSync(p, [
    '#!/bin/sh',
    'echo "[1211/000000.000000:FATAL:zygote_host_impl_linux.cc(128)] No usable sandbox! If you are running on Ubuntu 23.10+ or another Linux distro that has disabled unprivileged user namespaces with AppArmor, see https://chromium.googlesource.com/chromium/src/+/main/docs/security/apparmor-userns-restrictions.md." >&2',
    'exit 1',
    '',
  ].join('\n'));
  chmodSync(p, 0o755);
  return p;
}

function page(dir: string): string {
  const p = join(dir, 'page.html');
  writeFileSync(p, '<!doctype html><html lang="ar" dir="rtl"><meta charset="utf-8"><p>نص</p></html>');
  return p;
}

function envWith(value: string | undefined): NodeJS.ProcessEnv {
  const env = { ...process.env };
  delete env[NO_SANDBOX_ENV];
  if (value !== undefined) env[NO_SANDBOX_ENV] = value;
  return env;
}

describe('launching Chromium (browser)', { skip: noBrowser }, () => {
  it('starts it with its sandbox by default: no --no-sandbox on any of its processes', { skip: noPs }, async () => {
    const { sandbox, procs } = await launchAndList(undefined);
    assert.equal(sandbox, true);
    assert.ok(procs.some((p) => p.type === 'browser'), 'no Chromium process found');
    assert.ok(procs.some((p) => p.type === 'renderer'), 'no renderer found');
    for (const p of procs) assert.ok(!p.args.includes('--no-sandbox'), `${p.type} runs without the sandbox: ${p.args}`);
    // macOS: the renderer runs inside Seatbelt, the system's sandbox, which Chromium enters itself.
    if (process.platform === 'darwin') {
      for (const p of procs.filter((q) => q.type === 'renderer')) assert.match(p.args, /--seatbelt-client=/);
    }
  });
  it('starts it with unhinted fonts, so letters are placed alike on every platform', { skip: noPs }, async () => {
    const { procs } = await launchAndList(undefined);
    const browser = procs.find((p) => p.type === 'browser');
    assert.ok(browser, 'no Chromium process found');
    assert.ok(browser.args.includes('--font-render-hinting=none'), browser.args);
  });
  it('starts it without its sandbox only for TASTIR_PROBE_NO_SANDBOX=1', { skip: noPs }, async () => {
    const { sandbox, procs } = await launchAndList('1');
    assert.equal(sandbox, false);
    const browser = procs.find((p) => p.type === 'browser');
    assert.ok(browser, 'no Chromium process found');
    assert.ok(browser.args.includes('--no-sandbox'), browser.args);
    for (const p of procs) assert.doesNotMatch(p.args, /--seatbelt-client=/);
  });
  it('a launch that fails for want of a sandbox names the exit (through playwright-core)', { skip: process.platform === 'win32' ? 'a shell script stands in for Chromium' : false }, async () => {
    const { launchChromium } = await import('../src/browser.ts');
    const dir = mkdtempSync(join(tmpdir(), 'tastir-sandbox-'));
    try {
      await assert.rejects(launchChromium(fakeChromium(dir), envWith(undefined)), (e: Error) => {
        assert.ok(e instanceof ProbeLaunchError, String(e));
        assert.match(e.message, /^Chromium could not start with its sandbox/);
        assert.match(e.message, /TASTIR_PROBE_NO_SANDBOX=1/);
        assert.doesNotMatch(e.message, /chromiumSandbox: false/);
        return true;
      });
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });
});

describe('the probe command (browser)', { skip: noBrowser }, () => {
  const run = (args: string[], env: NodeJS.ProcessEnv) =>
    spawnSync(process.execPath, [CLI, ...args], { env, encoding: 'utf8', timeout: 120_000 });

  it('fails with the sandbox, says so and names the exit; it does not retry without it', { skip: process.platform === 'win32' ? 'a shell script stands in for Chromium' : false }, () => {
    const dir = mkdtempSync(join(tmpdir(), 'tastir-sandbox-'));
    try {
      const r = run([page(dir), '--out', join(dir, 'f.json'), '--no-system-fonts', '--chrome', fakeChromium(dir)], envWith(undefined));
      assert.equal(r.status, 1, r.stderr);
      assert.match(r.stderr, /^probe failed: Chromium could not start with its sandbox/);
      assert.match(r.stderr, /set TASTIR_PROBE_NO_SANDBOX=1 to run it without one/);
      assert.doesNotMatch(r.stderr, /^\s+at /m, 'the stack hides the message');
      assert.doesNotMatch(r.stderr, /sandbox is off/, 'the sandbox was turned off');
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });
  it('refuses a value of TASTIR_PROBE_NO_SANDBOX it does not read, before starting Chromium (exit 2)', () => {
    const dir = mkdtempSync(join(tmpdir(), 'tastir-sandbox-'));
    try {
      const r = run([page(dir), '--out', join(dir, 'f.json'), '--no-system-fonts'], envWith('yes'));
      assert.equal(r.status, 2, r.stderr);
      assert.match(r.stderr, /TASTIR_PROBE_NO_SANDBOX is "yes"/);
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });
  it('measures with the sandbox by default and says nothing of it', () => {
    const dir = mkdtempSync(join(tmpdir(), 'tastir-sandbox-'));
    try {
      const out = join(dir, 'f.json');
      const r = run([page(dir), '--out', out, '--no-system-fonts'], envWith(undefined));
      assert.equal(r.status, 0, r.stderr);
      assert.doesNotMatch(r.stderr, /sandbox is off|TASTIR_PROBE_NO_SANDBOX/);
      const warnings = JSON.parse(readFileSync(out, 'utf8')).diagnostics.warnings as string[];
      assert.ok(!warnings.some((w) => /sandbox/.test(w)), warnings.join('\n'));
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });
  it('with TASTIR_PROBE_NO_SANDBOX=1, measures and says the sandbox was off, on standard error and in the fragment', () => {
    const dir = mkdtempSync(join(tmpdir(), 'tastir-sandbox-'));
    try {
      const out = join(dir, 'f.json');
      const r = run([page(dir), '--out', out, '--no-system-fonts'], envWith('1'));
      assert.equal(r.status, 0, r.stderr);
      assert.match(r.stderr, /probe: warning: the Chromium sandbox is off \(TASTIR_PROBE_NO_SANDBOX=1\)/);
      const warnings = JSON.parse(readFileSync(out, 'utf8')).diagnostics.warnings as string[];
      assert.ok(warnings.includes(sandboxOffWarning()), warnings.join('\n'));
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });
  it('says the exit in its help', () => {
    const r = run(['--help'], envWith(undefined));
    assert.equal(r.status, 0);
    assert.match(r.stdout, /TASTIR_PROBE_NO_SANDBOX=1 runs Chromium without its sandbox/);
  });
});
