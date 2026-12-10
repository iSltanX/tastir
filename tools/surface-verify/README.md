# surface-verify

Development-only checks of Tastir's public surfaces against **official third-party tools**. Nothing here is a dependency of the product: the directory has its own private `package.json`, `node_modules/` is ignored by git, and `Cargo.toml` and `probe/package.json` are untouched.

```bash
bash scripts/surface-verify.sh                          # installs from the lockfile, builds tastir, runs both checks
TASTIR_SURFACE_VERIFY_SKIP_BROWSER=1 bash scripts/surface-verify.sh   # no browser: measure and repair are reported SKIPPED
```

Needs Node >= 24.16, network access the first time, and, for `measure` and `repair`, the probe's dependency (`npm --prefix probe ci`) and Chromium headless shell build 1255 (see `probe/README.md`). Temporary files go to a `mktemp` directory; no tracked file is written.

## What it checks

**`mcp-client.mjs`: `tastir mcp` with the official MCP clients.** Four sessions, each a fresh `tastir mcp` child process over standard input and output, each checked for the handshake and the negotiated version, `tools/list` (six tools, closed object input schemas), then `tools/call` with documents of this repository, the shape of each answer (`isError`, the `format` of the JSON in the first text block), and the error paths (bad arguments are `isError: true`, an unknown tool is a protocol error).

| Session | Client | Protocol |
|---|---|---|
| `sdk-1.32.2-default` | `@modelcontextprotocol/sdk` 1.32.2 as shipped | asks for 2025-11-25 (the SDK's latest), `initialize` + `notifications/initialized`. All six tools. |
| `sdk-1.32.2-asks-2025-06-18` | the same SDK; a transport shim rewrites the outgoing `initialize` to ask for 2025-06-18, the SDK parses the answer | 2025-06-18. The pure tools. |
| `client-2.5.0-pin-2026-07-28` | `@modelcontextprotocol/client` 2.5.0, `versionNegotiation: { mode: { pin } }` | 2026-07-28, stateless (`server/discover`, no `initialize`). All six tools. |
| `client-2.5.0-auto` | the same client, `mode: 'auto'` | probes `server/discover`; connects in the modern era. The pure tools. |

`measure` and `repair` need the browser, so they run in the two "all six tools" sessions only. `repair` runs on a copy of `conformance/repair` in the work directory (an edit that moves a sibling, rejected; the same edit `in_place`, rejected and writing nothing; centring the ink of two labels, accepted).

**`sarif-validate.mjs`: SARIF 2.1.0.** The output of `tastir check --format sarif` (and of the `check` tool) is validated by two official validators:

- the OASIS JSON Schema `sarif-schema-2.1.0.json` (errata01), through Ajv in draft-04 mode, with formats;
- Microsoft's SARIF Multitool `validate` (the schema, with its own bundled copy and with the OASIS one, and the SARIF specification's rules: `SARIF1xxx` are errors, `SARIF2xxx` are guidance warnings, which are printed and counted, not failures).

Samples: a scene with violations and passes, a scene with violations, passes and abstentions, each whole (`--max-bytes 0`) and cut (`--max-bytes 20000`, `12000`, `3000`: some results kept, fewer, none). A cut report is the `tastir.truncated/0.1` envelope; its `document` is the SARIF log that is validated.

## Pinned tools

All from the npm registry (`https://registry.npmjs.org/`), exact versions, installed with `npm ci --ignore-scripts` from `package-lock.json` (every resolved URL is the registry; every package has its `sha512` integrity there). SHA-256 of the tarballs `npm pack <name>@<version>` returns:

| Package | Version | Licence | SHA-256 of the tarball |
|---|---|---|---|
| `@modelcontextprotocol/sdk` | 1.32.2 | MIT | `b8d52553a4b7937c0fd9be60c4013af3f46c9a41c5ddde39b7dd0672e4fe19ef` |
| `@modelcontextprotocol/client` | 2.5.0 | Apache-2.0 | `db5460bc82f4cda1b14431901ba7fb2b112121cd23fe30b88abca67c3dd7fa37` |
| `@microsoft/sarif-multitool` | 5.10.0 | MIT | `2ddb4cc25b893f82d76217c73dfb6da976b0f32a8bb802c331de40e1edd60223` |
| `@microsoft/sarif-multitool-darwin` | 5.10.0 | MIT | `c16762922ae9cbe05358fdef1b32a8fb43c06943e543d2f7f9fdc69bcf832fcd` |
| `@microsoft/sarif-multitool-linux` | 5.10.0 | MIT | `9f44c2eee0c82a762d3343a716fe9dff95a2e58551863185e0d0efa4af1f3d49` |
| `@microsoft/sarif-multitool-win32` | 5.10.0 | MIT | `9ba2bfee12cbb06f59756b2e514d05379c20f6d0a57af5f0a4948437de144a3d` |
| `ajv` | 8.20.0 | MIT | `b2f0b3a893bbb8cc5efb6814f08b1499e19e31d5dd73683f5893382f48f6e7b3` |
| `ajv-draft-04` | 1.0.0 | MIT | `b2328acf9b3a5b1b3a098789770c2dd34ed86b5913c904c056091ec10319c2e7` |
| `ajv-formats` | 3.0.1 | MIT | `f4d6980fd367381fd29199066911e863db8d97496613b6c2c5b91563a150acc5` |

(`sarif-multitool` is a launcher for the native binary in the platform package of the machine; the other two platform packages are in the lockfile only.)

**The OASIS schema is not stored in the repository.** It is OASIS's work product, published by OASIS under its own terms; the script downloads it on first use into `node_modules/.cache/surface-verify/` and refuses it unless its SHA-256 is the pinned one:

| File | Source | SHA-256 | Retrieved |
|---|---|---|---|
| `sarif-schema-2.1.0.json` (112,768 bytes) | `https://docs.oasis-open.org/sarif/sarif/v2.1.0/errata01/os/schemas/sarif-schema-2.1.0.json` | `c3b4bb2d6093897483348925aaa73af03b3e3f4bd4ca38cef26dcb4212a2682e` | 2026-12-10 |

To change a pinned version: edit `package.json` to the new exact version, `npm --prefix tools/surface-verify install --save-exact`, refresh the table above, and review the new lockfile.
