# tastir-surface

What every [Tastir](https://github.com/iSltanX/tastir) surface shares. The command line, the MCP server, the npm package `@tastir/core` and the Python binding call these functions, so they answer alike by construction:

- `validate`, `check`, `verify` and `plan`, which take documents as text and answer;
- `measure`, which turns a probe fragment into a scene, with fonts read from the files the probe names or handed over as bytes and matched to the fragment's faces by their SHA-256;
- `measure-text` and the conformance protocol, with fonts read from files;
- the output-size budget, with its explicit, deterministic truncation.

It reads files only where a font is named by a path. Needs Rust 1.96 or later.

This crate exists so that the surfaces stay identical; to use Tastir, install [`tastir-cli`](https://crates.io/crates/tastir-cli), [`@tastir/core`](https://www.npmjs.com/package/@tastir/core) or [`tastir`](https://pypi.org/project/tastir/) for Python. Its API may change between 0.x minor versions.

## بالعربية

ما تشترك فيه طرق استعمال تسطير (Tastir): سطر الأوامر، وخادم MCP، و`@tastir/core`، وربط Python. تستدعي كلها هذه الدوال، فتعطي الجواب نفسه: التحقق من الصحة، والفحص، والتثبّت من التعديل، والتخطيط، وتحويل قراءة المسبار إلى بيانات المشهد، ومعها سقف الحجم.

## License

MIT OR Apache-2.0, at your option.
