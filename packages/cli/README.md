# tastir (command line)

The `tastir` command line: measure an HTML page, check it against a declared contract, verify and repair an edit, plan a typographic and geometric system from intent, and serve all of that to agents over MCP (`tastir mcp`). Arabic is a first-class acceptance case.

## Install

Unpack the archive for your platform and put `tastir` on your `PATH`. No published download yet; `scripts/package.sh` builds the archive.

```bash
tar -xzf tastir-0.1.0-aarch64-apple-darwin.tar.gz
```

The binary is not code-signed or notarized. If macOS blocks a downloaded copy, check its SHA-256 against `SHA256SUMS` before allowing it.

## Example

With a scene and a contract (the repository's `examples/` has both):

```bash
tastir check scene.json contract.json
```

It prints the findings document and exits 1 when there is a violation. `tastir` with no arguments lists every command.

`tastir measure <page.html>` also needs Node ≥ 24.16 and the probe (`@tastir/probe`, which needs Chromium): set `TASTIR_PROBE` to the probe's `dist/cli.js`.

Documentation: the `docs/` directory of the Tastir repository.

## بالعربية

سطر أوامر تسطير (Tastir): يقيس صفحة HTML، ويفحصها بعقد تصميم معلن، ويتثبّت من الإصلاح، ويخطّط نظامًا طباعيًّا وهندسيًّا من وصف التصميم المطلوب، ويتيح ذلك كله للوكلاء عبر MCP. فُكّ الأرشيف وضع `tastir` في `PATH`. وقياس الصفحات يحتاج المسبار وChromium.

## License

MIT OR Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`). Notices of the code compiled into the binary are in `THIRD-PARTY-NOTICES.md`.
