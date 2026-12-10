// Validates Tastir's SARIF 2.1.0 output with two official validators:
//   * the OASIS JSON Schema sarif-schema-2.1.0.json (errata01), through Ajv (draft-04), and
//   * Microsoft's SARIF Multitool `validate`, which checks the schema AND the SARIF spec's rules.
//
//   node tools/surface-verify/sarif-validate.mjs <work-dir>
//
// The schema is downloaded once from docs.oasis-open.org and checked against the pinned SHA-256 before every use:
// it is not stored in the repository (OASIS's licence for the file is not the project's).
// Inputs: `tastir check --format sarif` whole and cut with --max-bytes (the tastir.truncated/0.1 envelope's
// `document` is what is validated), plus every `mcp-*.sarif.json` the MCP client left in the work directory.
import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';

import Ajv04 from 'ajv-draft-04';
import addFormats from 'ajv-formats';

import { Checks, HERE, ROOT, tastir, sha256 } from './lib.mjs';

const SCHEMA_URL = 'https://docs.oasis-open.org/sarif/sarif/v2.1.0/errata01/os/schemas/sarif-schema-2.1.0.json';
const SCHEMA_SHA256 = 'c3b4bb2d6093897483348925aaa73af03b3e3f4bd4ca38cef26dcb4212a2682e';
const MULTITOOL = join(HERE, 'node_modules/.bin/sarif-multitool');

const work = resolve(process.argv[2] ?? '');
if (!process.argv[2]) throw new Error('usage: sarif-validate.mjs <work-dir>');
mkdirSync(work, { recursive: true });
const checks = new Checks('SARIF 2.1.0 validation');

async function schemaFile() {
  const dir = join(HERE, 'node_modules/.cache/surface-verify');
  const path = join(dir, 'sarif-schema-2.1.0.json');
  if (existsSync(path) && sha256(readFileSync(path)) === SCHEMA_SHA256) return path;
  const response = await fetch(SCHEMA_URL);
  if (!response.ok) throw new Error(`${SCHEMA_URL}: HTTP ${response.status}`);
  const bytes = Buffer.from(await response.arrayBuffer());
  const got = sha256(bytes);
  if (got !== SCHEMA_SHA256) throw new Error(`${SCHEMA_URL}: SHA-256 ${got}, pinned ${SCHEMA_SHA256}`);
  mkdirSync(dir, { recursive: true });
  writeFileSync(path, bytes);
  return path;
}

const schemaPath = await schemaFile();
checks.ok(`OASIS schema sarif-schema-2.1.0.json, SHA-256 ${SCHEMA_SHA256}`, sha256(readFileSync(schemaPath)) === SCHEMA_SHA256);
const ajv = new Ajv04({ allErrors: true, strict: false });
addFormats(ajv);
const validateSchema = ajv.compile(JSON.parse(readFileSync(schemaPath, 'utf8')));

/** Counts of results by kind and level, to show the sample is varied. */
function mix(log) {
  const counts = {};
  for (const run of log.runs ?? []) {
    for (const r of run.results ?? []) {
      const key = `${r.kind ?? 'fail'}/${r.level ?? 'warning'}`;
      counts[key] = (counts[key] ?? 0) + 1;
    }
  }
  return counts;
}

/** The Multitool run, its output log parsed: rule ids and levels of what it found. */
function multitool(label, file, schema) {
  const out = join(work, `${label}.multitool.sarif`);
  const args = ['validate', file, '--output', out, '--log', 'ForceOverwrite'];
  if (schema) args.push('--json-schema', schema);
  const r = spawnSync(MULTITOOL, args, { cwd: ROOT, encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 });
  const findings = existsSync(out) ? (JSON.parse(readFileSync(out, 'utf8')).runs?.[0]?.results ?? []) : [];
  const lines = `${r.stdout}${r.stderr}`.split('\n').filter((l) => /: (warning|error) SARIF/.test(l));
  return { status: r.status, findings, lines };
}

function validateOne(label, text) {
  console.log(`\n== ${label}`);
  const file = join(work, `${label}.sarif.json`);
  writeFileSync(file, text);
  let log;
  try {
    log = JSON.parse(text);
  } catch (e) {
    checks.ok(`${label}: valid JSON`, false, String(e));
    return undefined;
  }
  checks.note(`${label}: ${text.length} bytes, results ${JSON.stringify(mix(log))}`);

  const schemaOk = validateSchema(log);
  checks.ok(
    `${label}: valid against the OASIS JSON Schema (Ajv, draft-04)`,
    schemaOk,
    (validateSchema.errors ?? []).slice(0, 5).map((e) => `${e.instancePath || '/'} ${e.message}`).join('; '),
  );

  for (const [name, schema] of [['bundled schema', undefined], ['OASIS schema', schemaPath]]) {
    const m = multitool(`${label}-${name.split(' ')[0]}`, file, schema);
    const errors = m.findings.filter((f) => f.level === 'error');
    const warnings = m.findings.filter((f) => f.level !== 'error');
    checks.ok(`${label}: SARIF Multitool validate (${name}) exits 0 and reports no error`, m.status === 0 && errors.length === 0, `exit ${m.status}; ${m.lines.filter((l) => l.includes(': error ')).slice(0, 3).join(' | ')}`);
    const byRule = {};
    for (const f of warnings) byRule[f.ruleId] = (byRule[f.ruleId] ?? 0) + 1;
    checks.note(`${label}: Multitool (${name}) warnings by rule: ${JSON.stringify(byRule)}`);
    // The warnings, once per rule, as the tool printed them, so the log carries the literal text.
    const seen = new Set();
    for (const line of m.lines) {
      const rule = /SARIF\d+/.exec(line)?.[0];
      if (rule && !seen.has(rule) && name === 'bundled schema') {
        seen.add(rule);
        console.log(`  warning ${line.replace(work, '<work>').replace(ROOT, '.')}`);
      }
    }
  }
  return log;
}

// `mixed` has violations, passes and abstentions; `drift` has violations and passes. The shipped scene's source.uri
// is prose ("conformance/generate.py: constructed page `asym-ar-clean`"), which `check` percent-encodes into the
// SARIF artifactLocation.uri, a URI reference (MR, PR.1: these validators found it copied verbatim, which is not
// one). `mixed-pathuri` is `mixed` with a path for its source.uri: both forms of source are validated.
const mixedPath = 'conformance/documents/asym-ar-clean.scene.json';
const mixed = JSON.parse(readFileSync(join(ROOT, mixedPath), 'utf8'));
mixed.source.uri = 'conformance/documents/asym-ar-clean.html';
writeFileSync(join(work, 'mixed-pathuri.scene.json'), JSON.stringify(mixed));
const SCENES = [
  ['drift', 'examples/research/drift.scene.json'],
  ['mixed', mixedPath],
  ['mixed-pathuri', join(work, 'mixed-pathuri.scene.json')],
];
const CONTRACT = 'examples/research/template.contract.json';

let cutPartial = false;
let cutBelowMinimum = false;
for (const [name, scene] of SCENES) {
  const whole = tastir(['check', scene, CONTRACT, '--format', 'sarif', '--max-bytes', '0']);
  const log = validateOne(`cli-${name}-whole`, whole.stdout);
  if (log) {
    const kinds = Object.keys(mix(log));
    checks.note(`cli-${name}-whole: ${scene} against ${CONTRACT}: ${whole.stderr.split('\n')[0]}`);
    if (name.startsWith('mixed')) checks.ok('the mixed sample has violations, passes and abstentions as SARIF results', kinds.length >= 3, kinds.join(','));
  }
  // Cut: a budget that keeps some results, and one below the minimum that keeps none.
  for (const budget of [20000, 12000, 3000]) {
    const cut = tastir(['check', scene, CONTRACT, '--format', 'sarif', '--max-bytes', String(budget)]);
    let envelope;
    try {
      envelope = JSON.parse(cut.stdout);
    } catch (e) {
      checks.ok(`cli-${name}-cut-${budget}: output is JSON`, false, String(e));
      continue;
    }
    checks.ok(`cli-${name}-cut-${budget}: tastir.truncated/0.1 envelope with a document`, envelope.format === 'tastir.truncated/0.1' && envelope.document, envelope.format);
    const kept = envelope.document?.runs?.[0]?.results?.length ?? 0;
    const total = envelope.budget?.omitted?.[0]?.total ?? kept;
    checks.note(`cli-${name}-cut-${budget}: ${kept} of ${total} results kept, below_minimum ${envelope.budget?.below_minimum}`);
    if (kept > 0 && kept < total) cutPartial = true;
    if (kept === 0) cutBelowMinimum = true;
    if (envelope.document) validateOne(`cli-${name}-cut-${budget}`, JSON.stringify(envelope.document, null, 2));
  }
}
checks.ok('some cut kept part of the results (a partial SARIF document was validated)', cutPartial);
checks.ok('some cut was below the minimum and kept none (an empty-results SARIF document was validated)', cutBelowMinimum);

for (const f of readdirSync(work).filter((n) => /^mcp-.*\.sarif\.json$/.test(n)).sort()) {
  validateOne(f.replace(/\.sarif\.json$/, ''), readFileSync(join(work, f), 'utf8'));
}
if (!readdirSync(work).some((n) => /^mcp-.*\.sarif\.json$/.test(n))) checks.note('no SARIF from the MCP client in the work directory (run mcp-client.mjs first to include it)');

process.exit(checks.done());
