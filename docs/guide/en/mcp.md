# The MCP server: `tastir mcp`

English · [العربية](../ar/mcp.md) · [Guide index](README.md)

A [Model Context Protocol](https://modelcontextprotocol.io) server on standard input and output. It gives an agent Tastir's verbs as tools.

## Setup

In your MCP client's configuration, with absolute paths. `command -v tastir` prints the binary's:

```json
{
  "mcpServers": {
    "tastir": {
      "command": "/path/to/bin/tastir",
      "args": ["mcp"],
      "env": {"TASTIR_PROBE": "/path/to/project/node_modules/@tastir/probe/dist/cli.js"}
    }
  }
}
```

- `validate`, `plan`, `check` and `verify` need only the binary.
- `measure` and `repair` run the [probe](probe.md), so they need Node, Chromium, and the probe where the binary finds it ([where it looks](cli.md#measure)). The MCP client chooses the server's working directory, so name the probe in `TASTIR_PROBE` as above, unless the `tastir-probe` command is on the server's `PATH`.
- Relative paths resolve from the server's working directory, so prefer absolute ones. **Two places are the exception** and take only a relative path inside that directory, without `..`: `contract_out`, and the font files of an intent passed as an object in `intent`.

For agents that read skills, there is a [Tastir agent skill](../../../integrations/agent-skill/tastir/SKILL.md).

## Tools

| Tool | What it does | Main inputs | Writes files? |
|---|---|---|---|
| `validate` | Validates a document: a scene, a contract, findings, an intent, a profile or a plan report | `document` or `path` | No |
| `plan` | Plans a contract from an intent | `intent` or `intent_path`, and `profile` or `profile_path` | `contract_out`, if given |
| `check` | Checks a scene against a contract | `scene` or `scene_path`, and `contract` or `contract_path`. Optional `format: "sarif"` | No |
| `measure` | Measures a page | `page` or `fragment`. `out` keeps the whole scene | `out` and `screenshot`, if given |
| `repair` | Edits a copy of a page and measures it again | `page`, plus `edits`, `centers` or `request` | Yes: the edited copy |
| `verify` | Compares two scenes | `before` or `before_path`, and `after` or `after_path` | No |

Input schemas are closed: an unknown argument is an error, not silently ignored. `tools/list` describes every argument.

**`repair` never overwrites the user's page** unless you pass `in_place: true`, and then only after the edit is accepted. A rejected edit's copy stays at `out` (default `<page>.repaired.html`) for inspection.

**Experimental capabilities are labelled** in the descriptions of `plan`, `check` and `repair`, so the agent reads that before relying on them.

## Example

One message per line. This calls `check` on the scene with three planted deviations, with a 3000-byte budget:

```json
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"demo","version":"0"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"check","arguments":{"scene_path":"examples/research/drift.scene.json","contract_path":"examples/research/template.contract.json","max_bytes":3000}}}
```

The call returns a tool result whose text is the document. Abridged:

```json
{
  "format": "tastir.truncated/0.1",
  "budget": {
    "complete": false,
    "full_bytes": 20456,
    "max_bytes": 3000,
    "omitted": [
      {"path": "/findings", "total": 20, "kept": 1, "omitted": 19,
       "omitted_by_class": {"pass": 17, "violation": 2}}
    ]
  },
  "document": {"…": "…", "summary": {"violation": 3, "pass": 17, "abstain": 0}}
}
```

The summary still counts everything, and `omitted` says what was left out. [About the output budget](outputs.md#output-budget---max-bytes). Over MCP the default is **32768 bytes**; `max_bytes: 0` returns the whole document.

## Timeout

Every tool call has a time limit: **120 seconds** by default, changed with `--timeout`; `0` means no limit:

```json
{"command": "/path/to/bin/tastir", "args": ["mcp", "--timeout", "300"]}
```

A call that exceeds it returns a tool error (`isError: true`) whose text starts with `timeout:`, and the server answers the next request. This is what a server started with `--timeout 2` returned for a `measure` call that waits 20 seconds:

```text
timeout: the `measure` tool did not finish in 2 s, the server's limit (`tastir mcp --timeout <seconds>`, 0 for none); the process it ran was stopped, with the browser it drove
```

- **`measure` and `repair`:** their process is stopped, browser included. Stopping `repair` mid-write can leave its copy incomplete.
- **The other tools:** the computation is left to finish in the background and its result is discarded. If two such calls are still running, the next one is refused with an error starting `busy:` until they end.

## Protocol versions

`2025-11-25` and `2025-06-18` with the `initialize` handshake, and the stateless `2026-07-28`.

The server has been exercised with both official MCP clients, `@modelcontextprotocol/sdk` 1.32.2 and `@modelcontextprotocol/client` 2.5.0, on all six tools. `scripts/surface-verify.sh` repeats that run.
