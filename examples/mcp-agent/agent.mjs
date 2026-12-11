// A minimal MCP client playing the agent's part: measure, check, repair what violates, check again.
import { spawn } from 'node:child_process';
import { mkdirSync } from 'node:fs';
import { createInterface } from 'node:readline';

mkdirSync('build', { recursive: true });
const server = spawn('tastir', ['mcp'], { stdio: ['pipe', 'pipe', 'inherit'] });
const replies = createInterface({ input: server.stdout })[Symbol.asyncIterator]();
const send = (message) => server.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', ...message })}\n`);

let id = 0;
async function request(method, params) {
  send({ id: ++id, method, params });
  const { value } = await replies.next();
  const reply = JSON.parse(value);
  if (reply.error) throw new Error(reply.error.message);
  return reply.result;
}

async function call(name, args) {
  const result = await request('tools/call', { name, arguments: { ...args, max_bytes: 0 } });
  if (result.isError) throw new Error(result.content[0].text);
  return JSON.parse(result.content[0].text);
}

async function measureAndCheck(page, scene) {
  await call('measure', { page, out: scene });
  return call('check', { scene_path: scene, contract_path: 'contract.json' });
}

function show(step, { summary, findings }) {
  console.log(`${step}: ${summary.violation} violation, ${summary.pass} pass, ${summary.abstain} abstain`);
  for (const { elements, outcome } of findings) {
    console.log(`  ${outcome.status.padEnd(9)} ${elements[0].padEnd(9)} ${outcome.measured.value.toFixed(2)}px from centre`);
  }
}

await request('initialize', {
  protocolVersion: '2025-11-25',
  capabilities: {},
  clientInfo: { name: 'example-agent', version: '0' },
});
send({ method: 'notifications/initialized' });
const { tools } = await request('tools/list', {});
console.log(`tools: ${tools.map((tool) => tool.name).join(', ')}`);

const before = await measureAndCheck('page.html', 'build/before.json');
show('before', before);

const centers = before.findings
  .filter((finding) => finding.outcome.status === 'violation')
  .map((finding) => ({ element: finding.elements[0] }));
// Repair writes a copy, page.repaired.html, and accepts it only after measuring it again.
const repair = await call('repair', {
  page: 'page.html', centers, axis: 'block', target: 'ink', tolerance: 0.75,
});
console.log(`repair: ${repair.output.is_a_repair ? 'accepted' : 'rejected'}, ${centers.length} element(s)`);

show('after', await measureAndCheck('page.repaired.html', 'build/after.json'));
server.stdin.end();
