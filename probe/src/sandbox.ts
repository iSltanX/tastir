// The Chromium sandbox of the probe: on by default, off only by one named exit.
//
// The probe opens pages its user may not own; Chromium's sandbox limits what a hostile page can
// reach beyond its renderer. playwright-core launches Chromium with --no-sandbox unless it is told
// `chromiumSandbox: true`, so the probe says it on every launch (src/browser.ts). Where an
// environment cannot give Chromium a sandbox (a Docker container without privileges; Ubuntu 23.10
// and later, which restrict unprivileged user namespaces through AppArmor), the launch fails and
// says so, naming the exit; the sandbox is never turned off without being asked.
//
// Pure: no browser and no dependency, so the unit tests run without playwright-core.

/** The exit: `TASTIR_PROBE_NO_SANDBOX=1` runs Chromium without its sandbox. */
export const NO_SANDBOX_ENV = 'TASTIR_PROBE_NO_SANDBOX';

/** A value of `TASTIR_PROBE_NO_SANDBOX` the probe does not read (it does not guess). */
export class SandboxSettingError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'SandboxSettingError';
  }
}

/** Chromium could not start, and the sandbox was on (the message names the exit). */
export class ProbeLaunchError extends Error {
  constructor(message: string, cause: unknown) {
    super(message, { cause });
    this.name = 'ProbeLaunchError';
  }
}

/**
 * Whether Chromium runs with its sandbox: true unless `TASTIR_PROBE_NO_SANDBOX` is `1`. Unset,
 * empty or `0` keep it; any other value is refused, not guessed at.
 */
export function sandboxEnabled(env: Record<string, string | undefined> = process.env): boolean {
  const v = env[NO_SANDBOX_ENV];
  if (v === undefined || v === '' || v === '0') return true;
  if (v === '1') return false;
  throw new SandboxSettingError(
    `${NO_SANDBOX_ENV} is ${JSON.stringify(v)}: set it to 1 to run Chromium without its sandbox, ` +
      'or leave it unset (or 0) to keep the sandbox',
  );
}

/** What is said, on every run, when the sandbox is off. */
export function sandboxOffWarning(): string {
  return (
    `the Chromium sandbox is off (${NO_SANDBOX_ENV}=1): a hostile page is not contained by it; ` +
    'measure only pages you trust, or run the probe where something else isolates the browser'
  );
}

const SANDBOX_SIGNS = /sandbox|crbug\.com\/(?:357670|638180)|namespace/i;
const MISSING_EXECUTABLE = /Executable doesn't exist|ENOENT/;
const PLAYWRIGHT_ADVICE = /Launch Chromium without sandbox using 'chromiumSandbox: false' option/g;

/**
 * The error of a failed launch. With the sandbox on, it leads with what happened and names the
 * exit (playwright-core's own advice, an option of its API, is replaced by the exit); with the
 * sandbox off, or when the browser is not there at all, the error is returned as it is.
 */
export function launchFailure(e: unknown, sandbox: boolean): Error {
  if (!sandbox) return e instanceof Error ? e : new Error(String(e));
  // A missing browser is not the sandbox's doing: turning the sandbox off would not help.
  if (MISSING_EXECUTABLE.test(String((e as Error | undefined)?.message ?? e))) return e instanceof Error ? e : new Error(String(e));
  const detail = String((e as Error | undefined)?.message ?? e).replace(
    PLAYWRIGHT_ADVICE,
    `Set ${NO_SANDBOX_ENV}=1, the probe's way to launch Chromium without its sandbox`,
  );
  const where =
    'a Docker container without privileges, or Ubuntu 23.10 and later restricting user namespaces through AppArmor';
  const how =
    `set ${NO_SANDBOX_ENV}=1 to run it without one; a hostile page is then not contained by the sandbox, ` +
    'so measure only pages you trust';
  const head = SANDBOX_SIGNS.test(detail)
    ? `Chromium could not start with its sandbox, which the probe turns on. Where the environment cannot give ` +
      `Chromium a sandbox (${where}), ${how}.`
    : `Chromium did not start. The probe runs it with its sandbox on; if the sandbox is the cause (${where}), ${how}.`;
  return new ProbeLaunchError(`${head}\n\n${detail}`, e);
}
