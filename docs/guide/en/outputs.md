# Outputs: SARIF and the output budget

English · [العربية](../ar/outputs.md) · [Guide index](README.md)

## SARIF

`check` can write its findings as [SARIF 2.1.0](https://docs.oasis-open.org/sarif/sarif/v2.1.0/sarif-v2.1.0.html), the format code scanning tools read.

```bash
mkdir -p build
tastir check examples/research/drift.scene.json examples/research/template.contract.json \
  --format sarif > build/drift.sarif
```

Over MCP: `"format": "sarif"`. In Python: `format="sarif"`.

**How findings map:**

| In Tastir | In SARIF |
|---|---|
| Violation | `kind: "fail"`, at the rule's severity level |
| Pass | `kind: "pass"` |
| Abstain because the contract set the rule aside (an exception, or a proposed value) | `kind: "notApplicable"` |
| Abstain for any other reason | `kind: "open"` |

Each result is located by the element's source anchor (`logicalLocations`), and the complete finding is in `properties.tastir`.

**Validation:** the output, whole and truncated, passes the OASIS 2.1.0 schema and Microsoft SARIF Multitool 5.10.0 (`scripts/surface-verify.sh`). Two advisory Multitool warnings remain: `SARIF2005` (no `informationUri`) and `SARIF2017` (no `region`).

## Output budget: `--max-bytes`

A single scene can run to hundreds of kilobytes, and an agent's context is limited. The output budget shortens the output **and says what it left out**.

| Surface | How to ask | Default |
|---|---|---|
| Command line: `measure`, `check`, `plan`, `verify`, `repair` | `--max-bytes n` or `--max-bytes agent` | No limit |
| MCP | `max_bytes` | 32768 |
| Python | `max_bytes=n` | No limit |
| `@tastir/core` | `maxBytes: n` | No limit |

`agent` means 32768 bytes, and `0` means no limit. **Files you ask to have written** (`--out`, `--contract`, `--report`…) **are always whole.**

```bash
tastir check examples/research/drift.scene.json examples/research/template.contract.json --max-bytes 3000
```

The full document is 20459 bytes, so it comes back in a `tastir.truncated/0.1` envelope. Its start, abridged:

```json
{
  "format": "tastir.truncated/0.1",
  "budget": {
    "complete": false,
    "full_bytes": 20459,
    "hint": "ask again without a budget: --max-bytes 0 on the command line, max_bytes 0 in MCP and Python",
    "max_bytes": 3000,
    "omitted": [
      {"path": "/findings", "total": 20, "kept": 1, "omitted": 19,
       "omitted_by_class": {"pass": 17, "violation": 2}}
    ],
    "order": "violations, then abstentions and diagnostics, then passes; the document's order within each"
  },
  "document": "…"
}
```

- **What matters most is kept first:** violations in findings, infeasible constraints in a plan, side effects in a verification.
- **The summary is kept whole,** so you know there are two violations you have not seen.
- **An item is kept or dropped,** never cut in half.
- **The same input and limit give the same bytes.**
- **Over MCP the limit covers the notes too,** the ones returned beside the document. When they do not fit they are cut line by line, and one line says how many were left out.

### In a plan report

**The contract inside the report is never shortened,** because a contract missing some derivations is not valid. So the output can exceed the limit, and says `budget.below_minimum: true`. If you only want the contract, write it to a file: `--contract` on the command line, `contract_out` over MCP.

The UI example under `--max-bytes agent`:

```bash
tastir plan examples/intent/ui-bilingual.intent.json --profile examples/profiles/ui.profile.json --max-bytes agent
```

It comes back in 32619 bytes with the whole contract, and all fifteen feasibility items are dropped, including the two infeasible ones. `omitted_by_class` counts them, and the summary says `"infeasible": 2`.

The full format is described in [data formats](../../formats/README.md#سقف-الحجم-والمغلّف-المقطوع-p23) (in Arabic).
