# tastir-core

The core of [Tastir](https://github.com/iSltanX/tastir): its data formats and the pure functions over them. Arabic is an acceptance criterion, held to the same accuracy standards as Latin.

- **Formats:** the scene (what the browser drew, with layout, ink and control geometries), the contract (what the designer declares), the findings (violation, pass, or abstention with its reason), the intent and the domain profile that planning starts from, and the plan. Their JSON Schemas are generated from these types.
- **Typesetting:** fonts from bytes, bidi and script itemisation, shaping (harfrust), and analytic ink from the glyph outlines, with marks apart from their base letters.
- **Check, verify, plan:** a contract evaluated on a scene; the difference between the scenes before and after an edit, with its side effects; a contract planned from an intent, where every value has a derivation.
- **Reports:** JSON, SARIF 2.1.0 and an annotated SVG. DTCG 2025.10 token import.
- **Probe fragments:** the conversion of what the browser probe read into a scene.

It does no I/O, and builds for `wasm32-unknown-unknown`. Needs Rust 1.96 or later.

```bash
cargo add tastir-core
```

Most people want a ready surface instead: the command line and MCP server ([`tastir-cli`](https://crates.io/crates/tastir-cli)), the npm package [`@tastir/core`](https://www.npmjs.com/package/@tastir/core), or the Python package [`tastir`](https://pypi.org/project/tastir/). They all call this crate and answer byte for byte alike on the conformance suite.

The API of 0.x may change between minor versions. What is stable and what is experimental: the [capability matrix](https://github.com/iSltanX/tastir/blob/v0.1.0/docs/capabilities.en.md).

## بالعربية

نواة تسطير (Tastir): صيغ بياناته والدوال الخالصة عليها. تشكّل النص وتحسب حبره من مخططات الخط، وتفحص بيانات المشهد بعقد التصميم، وتتثبّت من التعديل، وتخطّط من مواصفات التصميم، وتحوّل قراءة المسبار إلى بيانات المشهد. ولا إدخال فيها ولا إخراج. وأكثر المستعملين يريدون سطر الأوامر `tastir-cli` أو `@tastir/core` أو `tastir` لـPython، وكلها تستدعي هذا الصندوق.

## License

MIT OR Apache-2.0, at your option.
