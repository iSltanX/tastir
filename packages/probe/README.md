# @tastir/probe

The Tastir browser probe: it opens an HTML page in Chromium and writes a *probe fragment* (`tastir.probe-fragment/0.1`), what the browser knows about boxes, text lines, baselines and the fonts that really drew them. `tastir measure` turns the fragment into a scene that `tastir check` can judge.

## It needs Chromium

The package does not contain a browser and downloads none on install. It drives **Chromium headless shell build 1255**, the one `playwright-core` 1.65.2 (its only dependency) expects:

```bash
npx playwright-core@1.65.2 install chromium-headless-shell
```

Another Chromium can be named with `--chrome <path>`; results are only tested with the build above.

## Install

Needs Node ≥ 24.16. Not published to npm yet; install the tarball built by `scripts/package.sh`:

```bash
npm install ./tastir-probe-0.1.0.tgz
```

## Example

```bash
npx tastir-probe page.html --out fragment.json --no-system-fonts
```

`npx tastir-probe --help` lists the options. From code: `import { probe } from '@tastir/probe'`.

To let the `tastir` command line measure and repair pages through this package, point `TASTIR_PROBE` at its script:

```bash
TASTIR_PROBE="$PWD/node_modules/@tastir/probe/dist/cli.js" tastir measure page.html --out scene.json
```

Documentation: `probe/README.md` and `docs/` in the Tastir repository.

## بالعربية

مسبار تسطير (Tastir): يفتح صفحة HTML في Chromium ويكتب ما يعرفه المتصفح عن الصناديق، وأسطر النص، وخطوط الأساس، والخطوط التي رُسم بها النص فعلًا. **يحتاج Chromium** (headless shell بناء 1255)، ولا يحمله ولا ينزّله عند التثبيت. ولم يُنشر في npm بعد.

## License

MIT OR Apache-2.0. No third-party code is bundled; `playwright-core` is installed as a dependency under its own license (Apache-2.0).
