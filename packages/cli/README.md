# tastir (command line)

The `tastir` command line: measure an HTML page, check it against a declared contract, verify and repair an edit, plan a typographic and geometric system from intent, and serve all of that to agents over MCP (`tastir mcp`). Arabic is an acceptance criterion, held to the same accuracy standards as Latin.

## Install

With Rust 1.96 or later:

```bash
cargo install tastir-cli --locked
```

Or download the binary for macOS (arm64), Linux (x86_64, aarch64; glibc 2.28 or later) or Windows (x86_64) from the [release page](https://github.com/iSltanX/tastir/releases/tag/v0.1.0), check it against `SHA256SUMS`, and put `tastir` on your `PATH`. The binary is neither code-signed nor notarized.

## Example

With a scene and a contract (the repository's [`examples/`](https://github.com/iSltanX/tastir/tree/v0.1.0/examples) has both):

```bash
tastir check scene.json contract.json
```

It prints the findings document and exits 1 when there is a violation. `tastir` with no arguments lists every command.

Measuring a page also needs Node 24.16 or later and the probe, which needs Chromium. In your project:

```bash
npm install @tastir/probe
npx playwright-core install chromium-headless-shell
tastir measure page.html --out scene.json
```

`tastir measure` finds the probe in the `node_modules` of the working directory or above, or `tastir-probe` on `PATH`; set `TASTIR_PROBE` to its `dist/cli.js` for any other location.

## For agents

`tastir mcp` is an MCP server on standard input and output, with six tools: `validate`, `plan`, `check`, `measure`, `repair` and `verify`.

```json
{ "mcpServers": { "tastir": { "command": "tastir", "args": ["mcp"] } } }
```

Documentation: the [user guide](https://github.com/iSltanX/tastir/blob/v0.1.0/docs/guide/en/README.md) and the [capability matrix](https://github.com/iSltanX/tastir/blob/v0.1.0/docs/capabilities.en.md), which says what is stable and what is experimental.

## بالعربية

سطر أوامر تسطير (Tastir): يقيس صفحة HTML، ويفحصها بعقد تصميم معلن، ويتثبّت من الإصلاح، ويخطّط نظامًا طباعيًّا وهندسيًّا من وصف التصميم المطلوب، ويتيح ذلك كله للوكلاء عبر MCP. ثبّته بـ`cargo install tastir-cli --locked`، أو نزّل ملفه التنفيذي من صفحة الإصدار. وقياس الصفحات يحتاج المسبار وChromium. والدليل العربي في [المستودع](https://github.com/iSltanX/tastir/blob/v0.1.0/docs/guide/ar/README.md).

## License

MIT OR Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`). Notices of the code compiled into the binary are in `THIRD-PARTY-NOTICES.md`.
