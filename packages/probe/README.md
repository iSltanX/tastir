# @lutea/probe

The Lutea browser probe: it opens an HTML page in Chromium and writes a *probe fragment* (`lutea.probe-fragment/0.1`), what the browser knows about boxes, text lines, baselines and the fonts that really drew them. `lutea measure` turns the fragment into a scene that `lutea check` can judge.

## It needs Chromium

The package does not contain a browser and downloads none on install. It drives **Chromium headless shell build 1255**, the one `playwright-core` 1.65.2 (its only dependency) expects:

```bash
npx playwright-core@1.65.2 install chromium-headless-shell
```

Another Chromium can be named with `--chrome <path>`; results are only tested with the build above.

## Install

Needs Node ≥ 24.16. Not published to npm yet; install the tarball built by `scripts/package.sh`:

```bash
npm install ./lutea-probe-0.1.0.tgz
```

## Example

```bash
npx lutea-probe page.html --out fragment.json --no-system-fonts
```

`npx lutea-probe --help` lists the options. From code: `import { probe } from '@lutea/probe'`.

To let the `lutea` command line measure pages through this package, point `LUTEA_PROBE` at its script:

```bash
LUTEA_PROBE="$PWD/node_modules/@lutea/probe/dist/cli.js" lutea measure page.html --out scene.json
```

`lutea repair` does not work with the installed package yet: it looks for `locate.ts` beside the script. Run it from a checkout of the repository.

Documentation: `probe/README.md` and `docs/` in the Lutea repository.

## بالعربية

مسبار Lutea: يفتح صفحة HTML في Chromium ويكتب ما يعرفه المتصفح عن الصناديق وأسطر النص وخطوط الأساس والخطوط التي رُسم بها النص فعلًا. **يحتاج Chromium** (headless shell بناء 1255)، ولا يحمله ولا ينزّله عند التثبيت. لم يُنشر بعد في npm.

## License

MIT OR Apache-2.0. No third-party code is bundled; `playwright-core` is installed as a dependency under its own license (Apache-2.0).
