// The one place the probe launches Chromium: headless, with its sandbox unless
// TASTIR_PROBE_NO_SANDBOX=1 (src/sandbox.ts).

import { chromium } from 'playwright-core';
import type { Browser } from 'playwright-core';

import { launchFailure, sandboxEnabled, sandboxOffWarning } from './sandbox.ts';

export type Launched = { browser: Browser; sandbox: boolean };

/**
 * Launch Chromium headless. The sandbox is on unless the environment says
 * TASTIR_PROBE_NO_SANDBOX=1; then a warning goes to standard error on every launch. A failed
 * launch with the sandbox on says so and names the exit (a ProbeLaunchError).
 *
 * The probe asks for the sandbox; it cannot see inside a browser given with `--chrome`: a wrapper
 * script that turns the sandbox off itself does so behind the probe's back.
 */
export async function launchChromium(
  executablePath?: string,
  env: Record<string, string | undefined> = process.env,
): Promise<Launched> {
  const sandbox = sandboxEnabled(env);
  if (!sandbox) process.stderr.write(`probe: warning: ${sandboxOffWarning()}\n`);
  try {
    return { browser: await chromium.launch({ headless: true, executablePath, chromiumSandbox: sandbox }), sandbox };
  } catch (e) {
    throw launchFailure(e, sandbox);
  }
}
