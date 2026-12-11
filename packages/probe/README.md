# @tastir/probe

The Tastir browser probe: it opens an HTML page in Chromium and writes a *probe fragment* (`tastir.probe-fragment/0.1`), what the browser knows about boxes, text lines, baselines and the fonts that really drew them. The core turns the fragment into a scene that `check` can judge: `tastir measure` does both, and [`@tastir/core`](https://www.npmjs.com/package/@tastir/core) and the Python package `tastir` convert a fragment you already have.

## Install

Needs Node 24.16 or later:

```bash
npm install @tastir/probe
```

## It needs Chromium

The package does not contain a browser and downloads none on install. It drives **Chromium headless shell build 1255**, the one its only dependency, `playwright-core` 1.65.2, expects. In the project where you installed the probe:

```bash
npx playwright-core install chromium-headless-shell
```

On a fresh Linux machine, add the system libraries with `npx playwright-core install --with-deps chromium-headless-shell`. Another Chromium can be named with `--chrome <path>`; results are only tested with the build above.

## Example

```bash
npx tastir-probe page.html --out fragment.json --no-system-fonts
```

It writes the fragment, and the web fonts the page drew with in `fragment.fonts/`. `npx tastir-probe --help` lists the options. From code: `import { probe } from '@tastir/probe'`.

The `tastir` command line finds this package by itself when it is installed in the working directory or above, or globally (`tastir-probe` on `PATH`), so it can measure and repair pages:

```bash
tastir measure page.html --out scene.json
```

For any other location, set `TASTIR_PROBE` to the package's `dist/cli.js`.

Documentation: the [probe guide](https://github.com/iSltanX/tastir/blob/v0.1.0/docs/guide/en/probe.md) in the Tastir repository.

## بالعربية

مسبار تسطير (Tastir): يفتح صفحة HTML في Chromium ويكتب ما يعرفه المتصفح عن الصناديق، وأسطر النص، وخطوط الأساس، والخطوط التي رُسم بها النص فعلًا. **يحتاج Chromium** (headless shell بناء 1255)، ولا يحمله ولا ينزّله عند التثبيت. ويجده سطر الأوامر `tastir` مثبَّتًا في مجلد مشروعك أو على `PATH`. والدليل العربي في [المستودع](https://github.com/iSltanX/tastir/blob/v0.1.0/docs/guide/ar/probe.md).

## License

MIT OR Apache-2.0. No third-party code is bundled; `playwright-core` is installed as a dependency under its own license (Apache-2.0).
