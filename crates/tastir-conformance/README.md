# tastir-conformance

The protocol of the [Tastir](https://github.com/iSltanX/tastir) conformance suite, over [`tastir-core`](https://crates.io/crates/tastir-core): one JSON Lines request in, one response out. The core never reads files, so neither does this crate: the surface supplies a font source that turns a case's font path into bytes.

The native core, wasm32, the MCP server and the Python binding all run this same code, which is how their answers are compared byte for byte. The suite itself, its cases and its runner are in the repository's [`conformance/`](https://github.com/iSltanX/tastir/tree/v0.1.0/conformance) directory: in 0.1.0, 1006 cases in nine kinds, 664 of them Arabic.

`tastir-surface` depends on it; you need it directly only to write another implementation of the protocol. Needs Rust 1.96 or later. Its API may change between 0.x minor versions.

## بالعربية

بروتوكول اختبارات المطابقة في تسطير (Tastir) فوق النواة: طلب JSON واحد في كل سطر، وجواب واحد. وبه تُقارَن أجوبة النواة الأصلية وwasm32 وخادم MCP وربط Python بايتًا ببايت. والحالات ومشغّلها في مجلد `conformance/` في المستودع.

## License

MIT OR Apache-2.0, at your option.
