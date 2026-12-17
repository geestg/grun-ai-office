import assert from 'node:assert/strict';
import { createHash, randomBytes } from 'node:crypto';
import { readFile } from 'node:fs/promises';
import test, { after, before } from 'node:test';
import { AGENTS } from '../shared/roster.js';
import { createBackend } from '../server/app.mjs';
import { createLuna } from '../server/luna.mjs';
import { createMockLuna, MOCK_REPLY } from '../server/mock-luna.mjs';

// Uji kontrak backend terhadap snapshot contracts/backend-220b58e.json.
// Bawaan: menyalakan backend lokal (server/) dan mock Luna di port bebas; tidak butuh repo inti atau Rust.
// Opsional: GRUN_BACKEND_URL menunjuk backend lain (mis. Rust dari E2E_BACKEND=rust) dengan
// GRUN_OFFICE_ACCESS_CODE dan GRUN_OPS_FIXTURE; tes yang hanya berlaku untuk backend lokal tetap memakai backend lokal.
const read = async (p) => readFile(new URL(p, import.meta.url), 'utf8');
const contract = JSON.parse(await read('../contracts/backend-220b58e.json'));
const fixture = async (name) => JSON.parse(await read(`./fixtures/${name}.json`));
const sha256 = (text) => createHash('sha256').update(text).digest('hex');

let mock;
let local;
let localNoCode;
let base;
let code;
let opsFixture;
before(async () => {
  mock = createMockLuna();
  const luna = createLuna({ baseUrl: await mock.listen() });
  const localCode = randomBytes(12).toString('hex');
  local = createBackend({ accessCode: localCode, luna, ratePerMinute: 1000 });
  localNoCode = createBackend({ accessCode: '', luna, fixtures: false });
  local.url = await local.listen();
  local.code = localCode;
  localNoCode.url = await localNoCode.listen();
  base = process.env.GRUN_BACKEND_URL || local.url;
  code = process.env.GRUN_BACKEND_URL ? process.env.GRUN_OFFICE_ACCESS_CODE || '' : localCode;
  opsFixture = process.env.GRUN_BACKEND_URL ? process.env.GRUN_OPS_FIXTURE || 'operations-performance' : 'operations-performance';
});
after(async () => {
  await local?.close();
  await localNoCode?.close();
  await mock?.close();
});

// Cocokkan nilai dengan templat bentuk dari snapshot.
function matches(value, shape, at = '$') {
  if (shape === '<string>') return assert.equal(typeof value, 'string', `${at} string`);
  if (shape === '<boolean>') return assert.equal(typeof value, 'boolean', `${at} boolean`);
  if (shape === '<number>') return assert.equal(typeof value, 'number', `${at} number`);
  if (shape === '<uuid>') return assert.match(value, /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/, `${at} uuid`);
  if (Array.isArray(shape)) {
    assert.ok(Array.isArray(value), `${at} array`);
    const template = shape.length === 1 && (typeof shape[0] === 'object' || String(shape[0]).startsWith('<'));
    if (template) value.forEach((v, i) => matches(v, shape[0], `${at}[${i}]`));
    else assert.deepEqual(value, shape, at);
    return;
  }
  if (shape && typeof shape === 'object') {
    assert.ok(value && typeof value === 'object' && !Array.isArray(value), `${at} objek`);
    assert.deepEqual(Object.keys(value).sort(), Object.keys(shape).sort(), `${at} kunci`);
    for (const key of Object.keys(shape)) matches(value[key], shape[key], `${at}.${key}`);
    return;
  }
  assert.deepEqual(value, shape, at);
}
const endpoint = (method, path) => contract.endpoints.find((e) => e.method === method && e.path === path);
const commonHeaders = (response) => {
  for (const [k, v] of Object.entries(contract.headers.everyResponse)) assert.equal(response.headers.get(k), v, k);
};
const expectError = async (response, spec) => {
  commonHeaders(response);
  if (Array.isArray(spec.status)) assert.ok(spec.status.includes(response.status), `status ${response.status}`);
  else assert.equal(response.status, spec.status);
  for (const [k, v] of Object.entries(spec.headers || {})) assert.equal(response.headers.get(k), v, k);
  assert.deepEqual(await response.json(), spec.body);
};
const get = (path, headers = {}) => fetch(`${base}${path}`, { headers });
const withCode = () => (code ? { 'x-access-code': code } : {});
const card = (value, withSecurity) => {
  const { securitySchemes, securityRequirements, ...rest } = value;
  matches(rest, contract.agentCard);
  if (withSecurity) matches({ securitySchemes, securityRequirements }, contract.agentCardSecurityWhenCode);
  else assert.equal(securitySchemes, undefined);
};
const parseSse = (text) => text.split('\n\n').map((l) => l.trim()).filter((l) => l.startsWith('data:')).map((l) => JSON.parse(l.slice(5)));

test('Snapshot dipatok ke backend 220b58e; roster dan fixture sama dengan salinan yang dicatat', async () => {
  assert.equal(contract.source.sha, '220b58e7aa1e4ae4d7f18c554b42c0a6d044fe1a');
  assert.equal(contract.roster.copiedFrom.sha, 'd6473a679695bfef39f77d94ce0044a377bfd800');
  assert.equal(sha256(await read('../shared/roster.json')), contract.roster.sha256, 'shared/roster.json berubah dari salinan d6473a6');
  for (const [name, f] of Object.entries(contract.fixtures)) {
    assert.equal(sha256(await read(`../${f.file}`)), f.sha256, `fixture ${name} berubah`);
  }
});

test('GET /api/config sesuai snapshot', async () => {
  const response = await get('/api/config');
  commonHeaders(response);
  assert.equal(response.status, 200);
  const body = await response.json();
  matches(body, endpoint('GET', '/api/config').body);
  assert.equal(body.needsCode, Boolean(code));
  assert.equal(body.configured, true, 'mock Luna terhubung');
});

test('GET /api/verify: kode lewat x-access-code atau Bearer, tolak kode salah atau kosong', async () => {
  const spec = endpoint('GET', '/api/verify');
  const ok = await get('/api/verify', withCode());
  commonHeaders(ok);
  assert.equal(ok.status, spec.status);
  assert.deepEqual(await ok.json(), spec.body);
  assert.ok(code, 'backend uji harus memakai kode akses');
  assert.equal((await get('/api/verify', { authorization: `Bearer ${code}` })).status, 200);
  await expectError(await get('/api/verify'), contract.errors.unauthorized);
  await expectError(await get('/api/verify', { 'x-access-code': 'salah' }), contract.errors.unauthorized);
});

test('Laporan kedua ruang dari fixture sintetis, ruang tak dikenal 404, tanpa kode 401', async () => {
  const spec = endpoint('GET', '/api/office/rooms/{room}/report');
  const report = (room, headers = withCode()) => get(`/api/office/rooms/${room}/report`, headers);
  const sales = await report('sales-marketing');
  commonHeaders(sales);
  assert.equal(sales.status, spec.status);
  assert.deepEqual(await sales.json(), await fixture('sales-marketing'));
  const ops = await report('operations-performance');
  assert.equal(ops.status, 200);
  assert.deepEqual(await ops.json(), await fixture(opsFixture));
  await expectError(await report('finance'), spec.unknownRoom);
  await expectError(await report('sales-marketing', {}), contract.errors.unauthorized);
  await expectError(await report('operations-performance', { 'x-access-code': 'salah' }), contract.errors.unauthorized);
  await expectError(await report('finance', {}), contract.errors.unauthorized);
});

test('Laporan 503 bila mode fixture tidak aktif; tanpa kode akses laporan terbuka (backend lokal)', async () => {
  const spec = endpoint('GET', '/api/office/rooms/{room}/report');
  await expectError(await fetch(`${localNoCode.url}/api/office/rooms/sales-marketing/report`), spec.fixtureOff);
  const config = await (await fetch(`${localNoCode.url}/api/config`)).json();
  assert.equal(config.needsCode, false);
  assert.equal((await fetch(`${localNoCode.url}/api/verify`)).status, 200);
});

test('GET /api/agents: agen aktif roster, kartu A2A sesuai snapshot, filter skill', async () => {
  const response = await get('/api/agents');
  commonHeaders(response);
  assert.equal(response.status, 200);
  const { agents } = await response.json();
  assert.deepEqual(agents.map((a) => a.id), AGENTS.filter((a) => a.active).map((a) => a.id));
  for (const a of agents) {
    assert.deepEqual(Object.keys(a).sort(), ['card', 'division', 'id']);
    card(a.card, Boolean(code));
    assert.match(a.card.supportedInterfaces[0].url, new RegExp(`/api/a2a/${a.id}$`));
  }
  const social = (await (await get('/api/agents?skill=SOCIAL')).json()).agents.map((a) => a.id);
  assert.ok(social.includes('social-media') && social.length < agents.length, `filter skill: ${social}`);
});

test('Kartu agen A2A dan /.well-known', async () => {
  card(await (await get('/api/a2a/social-media/agent-card.json')).json(), Boolean(code));
  await expectError(await get('/api/a2a/tidak-ada/agent-card.json'), endpoint('GET', '/api/a2a/{agent}/agent-card.json').unknownAgent);
  const well = await get('/.well-known/agent-card.json');
  commonHeaders(well);
  const coordinator = await well.json();
  card(coordinator, Boolean(code));
  assert.equal(coordinator.name, 'Koordinator');
  await expectError(await get('/.well-known/lain.json'), contract.errors.unknownDiscovery);
  // Tanpa kode akses, kartu tidak mencantumkan skema keamanan.
  card(await (await fetch(`${localNoCode.url}/.well-known/agent-card.json`)).json(), false);
});

test('POST /api/chat: SSE dari mock Luna dengan header dan event sesuai snapshot', async () => {
  const spec = endpoint('POST', '/api/chat');
  const post = (body, headers = withCode()) => fetch(`${base}/api/chat`, {
    method: 'POST', headers: { 'content-type': 'application/json', ...headers }, body: typeof body === 'string' ? body : JSON.stringify(body),
  });
  const response = await post({ agentId: 'coordinator', messages: [{ role: 'user', content: 'Ringkas laporan demo Sales.' }] });
  commonHeaders(response);
  assert.equal(response.status, 200);
  for (const [k, v] of Object.entries(spec.headers)) assert.ok(response.headers.get(k)?.startsWith(v), `${k}: ${response.headers.get(k)}`);
  const events = parseSse(await response.text());
  const tasks = events.filter((e) => e.task).map((e) => e.task);
  assert.ok(tasks.length >= 1, 'ada event task');
  for (const t of tasks) {
    matches(t, contract.taskEvent);
    assert.equal(t.agentId, 'coordinator');
  }
  if (!process.env.GRUN_BACKEND_URL) assert.equal(tasks.at(-1).state, 'TASK_STATE_COMPLETED');
  assert.ok(events.at(-1).done, `event terakhir done: ${JSON.stringify(events.at(-1))}`);
  assert.match(events.map((e) => e.t || '').join(''), new RegExp(MOCK_REPLY.replace('.', '\\.')));

  await expectError(await post({ agentId: 'tidak-ada', messages: [{ role: 'user', content: 'x' }] }), { status: 400, body: spec.errors.unknownAgent.body });
  await expectError(await post({ agentId: 'coordinator', messages: [] }), { status: 400, body: spec.errors.noUserMessage.body });
  await expectError(await post({ agentId: 'coordinator', messages: [{ role: 'user', content: 'x' }], taskId: 'x'.repeat(129) }), { status: 400, body: spec.errors.badTaskId.body });
  await expectError(await post('{bukan json'), contract.errors.badBody);
  await expectError(await post({ agentId: 'coordinator', messages: [{ role: 'user', content: 'x'.repeat(110_000) }] }), contract.errors.badBody);
  await expectError(await post({ agentId: 'coordinator', messages: [{ role: 'user', content: 'x' }] }, {}), contract.errors.unauthorized);
});

test('Origin asing ditolak, endpoint tak dikenal 404', async () => {
  await expectError(await get('/api/config', { origin: 'https://contoh.invalid' }), contract.errors.originRejected);
  assert.equal((await get('/api/config', { origin: new URL(base).origin })).status, 200);
  await expectError(await get('/api/tidak-ada', withCode()), contract.errors.unknownApi);
});

test('POST /api/a2a/{agent}: JSON-RPC dengan A2A-Version 1.0 (backend lokal)', async () => {
  const rpc = (body, headers = {}) => fetch(`${local.url}/api/a2a/coordinator`, {
    method: 'POST', headers: { 'content-type': 'application/json', 'x-access-code': local.code, ...headers }, body: JSON.stringify(body),
  });
  const errors = endpoint('POST', '/api/a2a/{agent}').errors;
  const send = { jsonrpc: '2.0', id: 1, method: 'SendMessage', params: { message: { messageId: 'm1', role: 'ROLE_USER', parts: [{ text: 'Halo' }] } } };
  assert.deepEqual((await (await rpc(send)).json()).error, errors.missingVersion);
  assert.equal((await (await rpc({ id: 1 }, { 'A2A-Version': '1.0' })).json()).error.code, errors.invalidRequest.code);
  assert.equal((await (await rpc({ ...send, method: 'Lain' }, { 'A2A-Version': '1.0' })).json()).error.code, errors.unknownMethod.code);
  const { result } = await (await rpc(send, { 'A2A-Version': '1.0' })).json();
  assert.equal(result.task.status.state, 'TASK_STATE_COMPLETED');
  assert.equal(result.task.artifacts[0].parts[0].text, MOCK_REPLY);
  const again = await (await rpc({ jsonrpc: '2.0', id: 2, method: 'GetTask', params: { id: result.task.id } }, { 'A2A-Version': '1.0' })).json();
  assert.equal(again.result.id, result.task.id);
  const denied = await fetch(`${local.url}/api/a2a/coordinator`, { method: 'POST', body: JSON.stringify(send) });
  await expectError(denied, contract.errors.unauthorized);
});

test('Klien Luna: HTTP tanpa TLS hanya ke loopback, kunci kosong untuk host jauh = belum dikonfigurasi', async () => {
  assert.throws(() => createLuna({ baseUrl: 'http://contoh.invalid/v1' }), /loopback/);
  assert.throws(() => createLuna({ baseUrl: 'https://user:pass@contoh.invalid/v1' }), /kredensial/);
  const remote = createLuna({ baseUrl: 'https://contoh.invalid/v1' });
  assert.equal(remote.configured, false);
  await assert.rejects(remote.complete({ system: 's', messages: [] }), /belum dikonfigurasi/);
  assert.equal(createLuna({ baseUrl: 'https://contoh.invalid/v1', apiKey: 'k' }).configured, true);
});
