// Drives `tastir mcp` with the official MCP SDK clients and checks what comes back.
//
//   node tools/surface-verify/mcp-client.mjs <work-dir>
//
// Four sessions, each a fresh `tastir mcp` child process on standard input and output:
//   1. @modelcontextprotocol/sdk 1.32.2, as shipped: the SDK asks for its newest stateful version.
//   2. the same SDK, its initialize request rewritten by a transport shim to ask for 2025-06-18.
//   3. @modelcontextprotocol/client 2.5.0 pinned to the stateless 2026-07-28 (no initialize).
//   4. @modelcontextprotocol/client 2.5.0 in `auto` mode (probes server/discover, falls back to initialize).
// Sessions 1 and 3 call every tool; 2 and 4 call the pure ones (and `measure` of a fragment, which needs no
// browser). SKIP_BROWSER=1 leaves out `measure` of a page and `repair` (they need Node, the probe's
// dependencies and Chromium) and says so.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';

import { Client as ClientV1 } from '@modelcontextprotocol/sdk/client/index.js';
import { StdioClientTransport as StdioV1, getDefaultEnvironment } from '@modelcontextprotocol/sdk/client/stdio.js';
import { Client as ClientV2 } from '@modelcontextprotocol/client';
import { StdioClientTransport as StdioV2 } from '@modelcontextprotocol/client/stdio';

import { Checks, TASTIR, ROOT, sha256 } from './lib.mjs';

const work = resolve(process.argv[2] ?? '');
if (!process.argv[2]) throw new Error('usage: mcp-client.mjs <work-dir>');
mkdirSync(work, { recursive: true });
const SKIP_BROWSER = process.env.SKIP_BROWSER === '1';
const checks = new Checks('tastir mcp with the official clients');

const EXPECTED_TOOLS = ['check', 'measure', 'plan', 'repair', 'validate', 'verify'];
const SCENE = 'examples/research/drift.scene.json';
const CLEAN = 'examples/research/clean.scene.json';
const CONTRACT = 'examples/research/template.contract.json';

/**
 * A fragment the probe wrote of an Arabic page (conformance/corpus/fragments), with each face pointed at
 * the suite's font of the same SHA-256 (`bytes_path`), as the probe points it at the fonts it saved.
 * Returns its path; the fonts directory is conformance/fonts.
 */
function fragmentWithFonts() {
  const path = join(work, 'arabic-wrap.fragment.json');
  if (existsSync(path)) return path;
  const fonts = join(ROOT, 'conformance/fonts');
  const bySha = Object.fromEntries(readdirSync(fonts).filter((f) => /\.(otf|ttf)$/.test(f))
    .map((f) => [createHash('sha256').update(readFileSync(join(fonts, f))).digest('hex'), f]));
  const fragment = JSON.parse(readFileSync(join(ROOT, 'conformance/corpus/fragments/arabic-wrap.json'), 'utf8'));
  for (const face of fragment.fonts) if (bySha[face.sha256]) face.bytes_path = bySha[face.sha256];
  writeFileSync(path, JSON.stringify(fragment));
  return path;
}

/** Records every JSON-RPC message of a transport (and can rewrite what goes out), without subclassing it. */
function tap(transport, log, rewrite) {
  const send = transport.send.bind(transport);
  transport.send = (message, options) => {
    const out = rewrite ? rewrite(message) : message;
    log.push({ dir: 'out', message: out });
    return send(out, options);
  };
  let handler;
  Object.defineProperty(transport, 'onmessage', {
    configurable: true,
    get: () => handler,
    set: (h) => {
      handler = h
        ? (message, ...rest) => {
            log.push({ dir: 'in', message });
            return h(message, ...rest);
          }
        : h;
    },
  });
}

const env = { ...getDefaultEnvironment() };
// Not in the default environment: the probe that scripts/surface-verify.sh names.
if (process.env.TASTIR_PROBE) env.TASTIR_PROBE = process.env.TASTIR_PROBE;
function serverParams() {
  return { command: TASTIR, args: ['mcp'], cwd: ROOT, env, stderr: 'pipe' };
}

function textOf(result) {
  const block = result.content?.find((b) => b.type === 'text');
  return block?.text ?? '';
}

function parse(label, result) {
  try {
    return JSON.parse(textOf(result));
  } catch (e) {
    checks.ok(`${label}: first text block is JSON`, false, String(e));
    return undefined;
  }
}

async function call(client, name, args) {
  return client.callTool({ name, arguments: args });
}

/** Calls the tools and checks the shape of every answer. */
async function exercise(client, label, { pure, browser }) {
  const { tools } = await client.listTools();
  const names = tools.map((t) => t.name).sort();
  checks.ok(`${label}: tools/list names the six tools`, JSON.stringify(names) === JSON.stringify(EXPECTED_TOOLS), names.join(','));
  checks.ok(
    `${label}: every tool has an object input schema that is closed`,
    tools.every((t) => t.inputSchema?.type === 'object' && t.inputSchema.properties && t.inputSchema.additionalProperties === false),
  );
  const required = Object.fromEntries(tools.map((t) => [t.name, t.inputSchema.required ?? []]));
  checks.ok(`${label}: repair requires page`, JSON.stringify(required.repair) === '["page"]', JSON.stringify(required.repair));

  if (pure) {
    let r = await call(client, 'validate', { path: 'conformance/documents/size-ar.scene.json' });
    let d = parse(`${label}: validate`, r);
    checks.ok(`${label}: validate isError false, valid scene`, r.isError !== true && d?.valid === true && /^tastir\.scene\//.test(d?.format), textOf(r).slice(0, 200));

    r = await call(client, 'validate', { document: { format: 'tastir.scene/9' } });
    d = parse(`${label}: validate (bad document)`, r);
    checks.ok(`${label}: validate reports an invalid document as a result, valid false`, r.isError !== true && d?.valid === false);

    r = await call(client, 'check', { scene_path: SCENE, contract_path: CONTRACT, max_bytes: 0 });
    d = parse(`${label}: check`, r);
    checks.ok(`${label}: check isError false, tastir.findings/0.2`, r.isError !== true && d?.format === 'tastir.findings/0.2', textOf(r).slice(0, 200));
    checks.ok(`${label}: check summary 3 violation, 17 pass`, d?.summary?.violation === 3 && d?.summary?.pass === 17, JSON.stringify(d?.summary));

    // The whole SARIF log, for the SARIF validators (kept in the work directory), and a cut one.
    r = await call(client, 'check', { scene_path: SCENE, contract_path: CONTRACT, format: 'sarif', max_bytes: 0 });
    d = parse(`${label}: check sarif`, r);
    checks.ok(`${label}: check format sarif returns a SARIF 2.1.0 log`, r.isError !== true && d?.version === '2.1.0' && Array.isArray(d?.runs), textOf(r).slice(0, 200));
    if (d?.version === '2.1.0') writeFileSync(join(work, `mcp-${label}.check.sarif.json`), textOf(r));
    r = await call(client, 'check', { scene_path: SCENE, contract_path: CONTRACT, format: 'sarif', max_bytes: 12000 });
    d = parse(`${label}: check sarif cut`, r);
    checks.ok(`${label}: check sarif cut to 12000 bytes is the tastir.truncated/0.1 envelope around a SARIF document`, r.isError !== true && d?.format === 'tastir.truncated/0.1' && d?.document?.version === '2.1.0' && d?.budget?.complete === false, textOf(r).slice(0, 200));
    if (d?.document?.version === '2.1.0') writeFileSync(join(work, `mcp-${label}.check.truncated.sarif.json`), JSON.stringify(d.document));

    r = await call(client, 'plan', {
      intent_path: 'examples/intent/ui-bilingual.intent.json',
      profile_path: 'examples/profiles/ui.profile.json',
      max_bytes: 0,
    });
    d = parse(`${label}: plan`, r);
    checks.ok(`${label}: plan isError false, tastir.plan/0.1`, r.isError !== true && d?.format === 'tastir.plan/0.1', textOf(r).slice(0, 200));

    r = await call(client, 'verify', { before_path: SCENE, after_path: CLEAN, max_bytes: 0 });
    d = parse(`${label}: verify`, r);
    checks.ok(`${label}: verify isError false, tastir.verify/0.1, not accepted`, r.isError !== true && d?.format === 'tastir.verify/0.1' && d?.verdict?.accepted === false, textOf(r).slice(0, 200));

    // measure of a fragment the probe already wrote: converted in the server, without a browser, into the
    // scene `tastir measure --fragment` prints.
    const fragment = fragmentWithFonts();
    const fontsDir = join(ROOT, 'conformance/fonts');
    r = await call(client, 'measure', { fragment, fonts_dir: fontsDir, max_bytes: 0 });
    d = parse(`${label}: measure fragment`, r);
    const inked = (d?.elements ?? []).filter((e) => e.text && e.geometry?.ink?.rect).map((e) => e.id);
    checks.ok(`${label}: measure of a fragment isError false, tastir.scene/0.2, the Arabic paragraphs inked`,
      r.isError !== true && d?.format === 'tastir.scene/0.2' && inked.includes('#plex') && inked.includes('#noto'),
      `${textOf(r).slice(0, 200)} inked: ${inked.join(',')}`);
    const cli = execFileSync(TASTIR, ['measure', '--fragment', fragment, '--fonts-dir', fontsDir], { cwd: ROOT, encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] });
    checks.ok(`${label}: measure of a fragment answers the command line's scene, byte for byte`, textOf(r) === cli,
      `${textOf(r).length} vs ${cli.length} bytes`);
    r = await call(client, 'measure', { fragment, fonts_dir: fontsDir, screenshot: join(work, 'x.png') });
    checks.ok(`${label}: measure of a fragment with a screenshot is isError true (a screenshot needs a page)`,
      r.isError === true && /screenshot/.test(textOf(r)), textOf(r).slice(0, 200));

    // Errors: bad arguments are tool errors (isError true), not protocol errors.
    r = await call(client, 'check', { scene_path: SCENE, contract_path: CONTRACT, extra: 1 });
    checks.ok(`${label}: an unknown argument is isError true`, r.isError === true, textOf(r).slice(0, 200));
    r = await call(client, 'check', { scene_path: SCENE });
    checks.ok(`${label}: a missing argument is isError true`, r.isError === true, textOf(r).slice(0, 200));
    r = await call(client, 'validate', { path: 'conformance/documents/does-not-exist.json' });
    checks.ok(`${label}: a missing file is isError true and names the file`, r.isError === true && /does-not-exist/.test(textOf(r)), textOf(r).slice(0, 200));
    let rejected = false;
    try {
      await call(client, 'no_such_tool', {});
    } catch {
      rejected = true;
    }
    checks.ok(`${label}: an unknown tool is a protocol error (the call rejects)`, rejected);
  }

  if (browser) {
    if (SKIP_BROWSER) {
      checks.skip(`${label}: measure`, 'SKIP_BROWSER=1');
      checks.skip(`${label}: repair (accepted and rejected)`, 'SKIP_BROWSER=1');
      return;
    }
    // measure: a page of the repository, read in place; the scene goes to the work directory.
    const out = join(work, `${label}.measured.scene.json`);
    let r = await call(client, 'measure', { page: 'conformance/repair/pages/buttons-ar.html', out, max_bytes: 0 });
    let d = parse(`${label}: measure`, r);
    checks.ok(`${label}: measure isError false, tastir.scene/0.2`, r.isError !== true && /^tastir\.scene\/0\.2$/.test(d?.format ?? ''), textOf(r).slice(0, 300));
    checks.ok(`${label}: measure wrote the whole scene to out`, existsSync(out));

    // repair on a copy in the work directory, never on a tracked file.
    const copy = join(work, `${label}-repair`);
    mkdirSync(join(copy, 'conformance'), { recursive: true });
    cpSync(join(ROOT, 'conformance/repair'), join(copy, 'conformance/repair'), { recursive: true });
    cpSync(join(ROOT, 'conformance/fonts'), join(copy, 'conformance/fonts'), { recursive: true });
    const page = join(copy, 'conformance/repair/pages/buttons-ar.html');
    const before = sha256(readFileSync(page));

    r = await call(client, 'repair', {
      page,
      edits: [{ element: '#save > span', property: 'font-size', value: '24px' }],
      max_bytes: 0,
    });
    d = parse(`${label}: repair (rejected)`, r);
    checks.ok(
      `${label}: repair of an edit that moves a sibling is rejected with sibling-moved, tastir.repair-report/0.1`,
      r.isError !== true && d?.format === 'tastir.repair-report/0.1' && d?.output?.is_a_repair === false && String(d?.summary).includes('sibling-moved'),
      textOf(r).slice(0, 400),
    );
    // The tool's description says a rejected edit "writes nothing"; the report says the rejected copy is written
    // beside the page, marked is_a_repair false (see README: a finding, not asserted here as a failure).
    checks.ok(`${label}: a rejected repair is marked is_a_repair false and leaves the page itself alone`, d?.output?.is_a_repair === false && sha256(readFileSync(page)) === before, JSON.stringify(d?.output));
    checks.note(`${label}: rejected repair output.written=${d?.output?.written} (the description says it writes nothing)`);

    r = await call(client, 'repair', {
      page,
      in_place: true,
      edits: [{ element: '#save > span', property: 'font-size', value: '24px' }],
      max_bytes: 0,
    });
    d = parse(`${label}: repair (rejected, in place)`, r);
    checks.ok(`${label}: a rejected in-place repair writes nothing and leaves the page untouched`, r.isError !== true && d?.output?.in_place === true && d?.output?.written === false && d?.output?.is_a_repair === false && sha256(readFileSync(page)) === before, JSON.stringify(d?.output));

    r = await call(client, 'repair', {
      page,
      centers: [{ element: '#save > span' }, { element: '#cancel > span' }],
      axis: 'block',
      target: 'ink',
      tolerance: 0.75,
      reason: 'surface-verify: examples/buttons/labels.contract.json, rule label.block.ink',
      max_bytes: 0,
    });
    d = parse(`${label}: repair (accepted)`, r);
    checks.ok(`${label}: repair that centres the ink is accepted, tastir.repair-report/0.1`, r.isError !== true && d?.format === 'tastir.repair-report/0.1' && d?.output?.is_a_repair === true, textOf(r).slice(0, 400));
    checks.ok(`${label}: an accepted repair wrote <page>.repaired.html beside the copy and left the page alone`, existsSync(page.replace(/\.html$/, '.repaired.html')) && sha256(readFileSync(page)) === before);
  }
}

function negotiated(log) {
  const init = log.find((m) => m.dir === 'in' && m.message?.result?.protocolVersion && m.message?.result?.serverInfo);
  return init?.message.result.protocolVersion;
}

async function session(label, build, verifyVersion, scope) {
  console.log(`\n== ${label}`);
  const log = [];
  const { client, transport } = build(log);
  try {
    await client.connect(transport);
    verifyVersion(client, log);
    const info = client.getServerVersion?.();
    checks.ok(`${label}: serverInfo is tastir`, info?.name === 'tastir', JSON.stringify(info));
    await exercise(client, label, scope);
    // The wire evidence of the session: methods sent, in order.
    const methods = log.filter((m) => m.dir === 'out' && m.message.method).map((m) => m.message.method);
    checks.note(`${label}: methods sent: ${[...new Set(methods)].join(', ')}`);
    writeFileSync(join(work, `mcp-${label}.wire.json`), JSON.stringify(log, null, 1));
  } catch (e) {
    checks.ok(`${label}: session ran to the end`, false, e?.stack ?? String(e));
  } finally {
    await client.close().catch(() => {});
  }
}

// 1. the SDK as shipped.
await session(
  'sdk-1.32.2-default',
  (log) => {
    const transport = new StdioV1(serverParams());
    tap(transport, log);
    return { client: new ClientV1({ name: 'surface-verify', version: '0.0.0' }), transport };
  },
  (client, log) => {
    const sent = log.find((m) => m.dir === 'out' && m.message.method === 'initialize')?.message.params.protocolVersion;
    checks.note(`sdk-1.32.2-default: client asked for ${sent}`);
    checks.ok('sdk-1.32.2-default: negotiated 2025-11-25 (the answer to initialize)', negotiated(log) === '2025-11-25', String(negotiated(log)));
    checks.ok('sdk-1.32.2-default: notifications/initialized followed', log.some((m) => m.dir === 'out' && m.message.method === 'notifications/initialized'));
  },
  { pure: true, browser: true },
);

// 2. the same SDK, asking for the previous stateful version through a shim.
await session(
  'sdk-1.32.2-asks-2025-06-18',
  (log) => {
    const transport = new StdioV1(serverParams());
    tap(transport, log, (m) =>
      m.method === 'initialize' ? { ...m, params: { ...m.params, protocolVersion: '2025-06-18' } } : m,
    );
    return { client: new ClientV1({ name: 'surface-verify', version: '0.0.0' }), transport };
  },
  (client, log) => {
    checks.ok('sdk-1.32.2-asks-2025-06-18: negotiated 2025-06-18', negotiated(log) === '2025-06-18', String(negotiated(log)));
  },
  { pure: true, browser: false },
);

// 3. the v2 client pinned to the stateless version.
await session(
  'client-2.5.0-pin-2026-07-28',
  (log) => {
    const transport = new StdioV2(serverParams());
    tap(transport, log);
    return {
      client: new ClientV2({ name: 'surface-verify', version: '0.0.0' }, { versionNegotiation: { mode: { pin: '2026-07-28' } } }),
      transport,
    };
  },
  (client, log) => {
    checks.ok('client-2.5.0-pin-2026-07-28: era is modern', client.getProtocolEra() === 'modern', String(client.getProtocolEra()));
    checks.ok('client-2.5.0-pin-2026-07-28: negotiated 2026-07-28', client.getNegotiatedProtocolVersion() === '2026-07-28', String(client.getNegotiatedProtocolVersion()));
    checks.ok('client-2.5.0-pin-2026-07-28: no initialize request on the session', !log.some((m) => m.dir === 'out' && m.message.method === 'initialize'));
    const discover = client.getDiscoverResult();
    checks.ok('client-2.5.0-pin-2026-07-28: server/discover offered 2026-07-28', JSON.stringify(discover ?? {}).includes('2026-07-28'));
  },
  { pure: true, browser: true },
);

// 4. the v2 client probing.
await session(
  'client-2.5.0-auto',
  (log) => {
    const transport = new StdioV2(serverParams());
    tap(transport, log);
    return {
      client: new ClientV2({ name: 'surface-verify', version: '0.0.0' }, { versionNegotiation: { mode: 'auto' } }),
      transport,
    };
  },
  (client) => {
    checks.note(`client-2.5.0-auto: era ${client.getProtocolEra()}, version ${client.getNegotiatedProtocolVersion()}`);
    checks.ok('client-2.5.0-auto: connected in the modern era (server/discover answered)', client.getProtocolEra() === 'modern', String(client.getProtocolEra()));
  },
  { pure: true, browser: false },
);

process.exit(checks.done());
