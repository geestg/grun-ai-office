import test from 'node:test';
import assert from 'node:assert/strict';
import http from 'node:http';
import { spawn, spawnSync } from 'node:child_process';
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { AGENTS, DIVISIONS, discoverAgents } from '../shared/roster.js';
const state = (name) => `TASK_STATE_${name}`;
import { renderMarkdown } from '../src/md.js';
import { streamChat } from '../src/chat.js';

const listen = (server) => new Promise((resolve) => server.listen(0, '127.0.0.1', () => resolve(server.address().port)));
const freePort = async () => {
  const server = http.createServer();
  const port = await listen(server);
  await new Promise((resolve) => server.close(resolve));
  return port;
};

test('Roster dan direktori skill GRÜN memuat Reporting Desk', () => {
  assert.equal(AGENTS.length, 9);
  assert.equal(DIVISIONS.length, 6);
  assert.equal(AGENTS.filter((agent) => agent.leader).length, 1);
  assert.deepEqual(discoverAgents('inbox').map((agent) => agent.id), ['grun-mail']);
  assert.deepEqual(discoverAgents('company-reporting').map((agent) => agent.id), ['reporting-desk']);
});

test('Chat menampilkan konten pihak ketiga dengan aman', () => {
  const rendered = renderMarkdown('<img src=x onerror=alert(1)> [x](javascript:alert(1))');
  assert.ok(!rendered.includes('<img'));
  assert.ok(!rendered.includes('<a'));
  assert.match(rendered, /&lt;img/);
});

test('Renderer tabel menjaga pemisah kanal dan meng-escape isi sel', () => {
  const rendered = renderMarkdown([
    'Pengantar',
    '| Properti | Agen \\| wholesale |',
    '| --- | --- |',
    '| <img src=x onerror=alert(1)> | 0.00 |',
    '',
    'Penutup',
  ].join('\n'));
  assert.match(rendered, /<p>Pengantar<\/p><div class="md-table-scroll"/);
  assert.match(rendered, /<th scope="col">Agen \| wholesale<\/th>/);
  assert.match(rendered, /<th scope="row">&lt;img src=x onerror=alert\(1\)&gt;<\/th><td>0\.00<\/td>/);
  assert.match(rendered, /<\/table><\/div><p>Penutup<\/p>$/);
  assert.doesNotMatch(rendered, /<img/);
});

test('HTTP discovery, A2A multi-turn, delegasi, handoff, pembatalan, persistensi, dan chat', async (t) => {
  const calls = [];
  const officePin = '0427';
  const pinHeader = { 'x-access-code': officePin };
  const roomQuestion = 'Baca laporan ruang uji.';
  const roomNarration = 'Narasi mock: semua sumber lengkap dan nilai uji 987654321.';
  const mock = http.createServer(async (req, res) => {
    let raw = '';
    for await (const chunk of req) raw += chunk;
    const body = JSON.parse(raw);
    assert.equal(req.url, '/v1/chat/completions');
    assert.equal(req.headers.authorization, undefined);
    assert.equal(body.model, 'gpt-6-luna');
    assert.equal(body.store, false);
    calls.push(body);
    const system = body.messages[0].content;
    const input = body.messages.at(-1).content;
    if (input === 'gagal Luna' || (input.includes('Gagal khusus') && system.includes('Kamu GRÜN Mail'))) {
      res.writeHead(404);
      res.end('Model not found');
      return;
    }
    if (input === 'tunggu pembatalan') {
      const timer = setTimeout(() => res.end(), 3000);
      res.once('close', () => clearTimeout(timer));
      return;
    }
    let text = system.includes('Kamu GRÜN Mail') ? 'Draf triage dari GRÜN Mail.' : 'Jawaban terverifikasi dari fixture.';
    if (input.includes('Email sintetis untuk uji tenggat booking')) {
      assert.match(system, /pertahankan tenggat persis/);
      assert.match(system, /hanya dengan dua bagian singkat: Ringkasan dan Tindak lanjut/);
      assert.match(system, /daftar opsi, atau tindakan lain di bagian mana pun/);
      assert.doesNotMatch(system, /Nyatakan sumber, periode, asumsi/);
      assert.match(input, /Kirim rekap booking pukul 15\.00 WITA/);
      assert.match(input, /Data booking belum dilampirkan/);
      text = 'Ringkasan: Tenggat kirim rekap: 15.00 WITA. Data booking belum dilampirkan.\nTindak lanjut: Minta lampiran data booking kepada pengirim.';
    }
    if (input === roomQuestion) {
      text = roomNarration;
    }
    if (system.includes('MODE PERENCANAAN')) {
      assert.equal(body.response_format.json_schema.schema.type, 'object');
      let plan = { action: 'reply', question: '', tasks: [] };
      if (input === 'Kapan?') plan = { action: 'clarify', question: 'Periode berapa?', tasks: [] };
      if (input.includes('koordinasi lintas')) plan = {
        action: 'delegate', question: '',
        tasks: [{ target: 'grun-mail', brief: 'Ringkas tindak lanjut' }, { target: 'social-media', brief: 'Analisis data sosial' }],
      };
      text = JSON.stringify(plan);
    }
    if (system.includes('Rangkum hasil agen')) {
      const summary = JSON.parse(input);
      assert.equal(summary.results.length, 2);
      assert.match(summary.results[0].result, /Draf triage|Luna HTTP/);
      text = 'Ringkasan Koordinator.';
    }
    res.writeHead(200, { 'Content-Type': 'text/event-stream' });
    const line = 'data: ' + JSON.stringify({ choices: [{ delta: { content: text } }] }) + '\n\n';
    res.write(line.slice(0, 9));
    res.write(line.slice(9));
    res.end('data: [DONE]\n\n');
  });
  const directory = await mkdtemp(join(tmpdir(), 'grun-office-test-'));
  // Rekaman dari backend Node.js yang tertinggal saat upgrade.
  const legacyId = '8a12f381-debc-499f-80c3-7f4b9d354983';
  const timestamp = '2026-12-01T10:00:00.000Z';
  const legacy = {
    id: legacyId, contextId: 'legacy-context', history: [], artifacts: [],
    metadata: { agentId: 'coordinator', rootTaskId: legacyId, createdAt: timestamp },
    status: { state: state('WORKING'), timestamp },
  };
  await writeFile(join(directory, legacyId + '.json'), JSON.stringify(legacy));
  const lunaPort = await listen(mock);
  const port = await freePort();
  const root = fileURLToPath(new URL('..', import.meta.url));
  const executable = process.platform === 'win32' ? 'grun-ai-office.exe' : 'grun-ai-office';
  const binary = resolve(root, process.env.CARGO_TARGET_DIR || 'backend/target', 'debug', executable);
  const child = spawn(binary, [], {
    cwd: root,
    env: { ...process.env, PORT: String(port), TASK_DATA_DIR: directory,
      GRUN_RUST_OPENAI_API_KEY: '', GRUN_RUST_OPENAI_MOCK_URL: `http://127.0.0.1:${lunaPort}/v1/chat/completions`, ACCESS_CODE: officePin,
      RATE_PER_MINUTE: '100', DAILY_MAX_REQUESTS: '24',
      GRUN_HERMES_FIXTURE: '1', GRUN_HERMES_SALES_TOKEN: 's'.repeat(32),
      GRUN_HERMES_OPERATIONS_TOKEN: 'o'.repeat(32),
      GRUN_HERMES_OPERATIONS_FIXTURE_FILE: join(directory, 'operations-fixture.json') },
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  let logs = '';
  child.stdout.on('data', (data) => { logs += data; });
  child.stderr.on('data', (data) => { logs += data; });
  t.after(async () => {
    const exited = new Promise((resolve) => child.once('exit', resolve));
    if (child.exitCode === null && child.signalCode === null) { child.kill(); await exited; }
    mock.closeAllConnections();
    await new Promise((resolve) => mock.close(resolve));
    await rm(directory, { recursive: true, force: true });
  });
  const base = `http://127.0.0.1:${port}`;
  for (let attempt = 0; ; attempt++) {
    if (await fetch(base + '/api/config').then((response) => response.ok, () => false)) break;
    if (attempt === 150) throw new Error(logs);
    await new Promise((resolve) => setTimeout(resolve, 25));
  }
  const headers = { 'Content-Type': 'application/json', Authorization: `Bearer ${officePin}`, 'A2A-Version': '1.0' };
  const post = (path, body, reqHeaders = headers) =>
    fetch(base + path, { method: 'POST', headers: reqHeaders, body: JSON.stringify(body) });
  let messageIndex = 0;
  const rpc = (agent, method, params, reqHeaders = headers) =>
    post(`/api/a2a/${agent}`, { jsonrpc: '2.0', id: 1, method, params }, reqHeaders).then((response) => response.json());
  const submit = (agent, text, options = {}) => rpc(agent, 'SendMessage', {
    message: { role: 'ROLE_USER', messageId: `m-${++messageIndex}`, parts: [{ text }],
      ...(options.task && { taskId: options.task.id, contextId: options.task.contextId }) },
    configuration: { returnImmediately: Boolean(options.async) },
  });
  const chat = (agentId, content) => post('/api/chat', { agentId, messages: [{ role: 'user', content }] });

  for (const [slug, brand] of [['grun-resorts', 'GRÜN Resorts'], ['stilt-studios', 'Stilt Studios']]) {
    const report = await fetch(base + '/api/pilot/linkedin/' + slug);
    assert.equal(report.status, 200);
    assert.match(report.headers.get('content-type'), /text\/html/);
    const html = await report.text();
    assert.ok(html.includes('<h1>' + brand + '</h1>'));
    assert.ok(html.includes('Fixture sintetis'));
    assert.ok(html.includes('(inklusif, UTC)'));
    // Baris yang dibaca penggabung laporan LinkedIn di backend.
    assert.match(html, /<p>Tayangan organik LinkedIn · \d{4}-\d{2}-\d{2} sampai \d{4}-\d{2}-\d{2} /);
    assert.match(html, /<p>Kelengkapan Lengkap · /);
    assert.match(html, /<footer><p>Sumber data .+ · Akun \d+<br>/);
    // Navigasi browser dialihkan ke kantor; fetch dan curl tetap menerima laporan.
    const open = (requestHeaders) => new Promise((resolve, reject) => {
      http.get(base + '/api/pilot/linkedin/' + slug, { headers: requestHeaders }, (response) => {
        response.resume();
        resolve([response.statusCode, response.headers.location]);
      }).on('error', reject);
    });
    const office = [307, '/#ruang-koordinator/fungsi/social-media?platform=linkedin&brand=' + slug];
    assert.deepEqual(await open({ 'Sec-Fetch-Mode': 'navigate', Accept: 'text/html,*/*' }), office);
    assert.deepEqual(await open({ Accept: 'text/html,application/xhtml+xml,*/*;q=0.8' }), office);
    for (const api of [{ Accept: '*/*' }, { Accept: 'text/html' }, { 'Sec-Fetch-Mode': 'cors', Accept: 'text/html,*/*' }]) {
      assert.deepEqual(await open(api), [200, undefined]);
    }
  }
  assert.equal((await fetch(base + '/api/pilot/linkedin/unknown')).status, 404);

  assert.equal((await fetch(base + '/api/verify')).status, 401);
  assert.equal((await fetch(base + '/api/verify', { headers })).status, 200);
  assert.equal((await fetch(base + '/api/config', { headers: { Origin: 'https://foreign.example' } })).status, 403);
  assert.equal((await chat('unknown', 'halo')).status, 400);
  const card = await fetch(base + '/.well-known/agent-card.json').then((response) => response.json());
  assert.equal(card.supportedInterfaces[0].url, base + '/api/a2a/coordinator');
  const registry = await fetch(base + '/api/agents?skill=mail-triage').then((response) => response.json());
  assert.equal(registry.agents[0].id, 'grun-mail');
  assert.equal((await rpc('coordinator', 'GetTask', {}, { ...headers, 'A2A-Version': '0.3' })).error.code, -32009);

  const migrated = (await rpc('coordinator', 'GetTask', { id: legacyId })).result;
  assert.equal(migrated.status.state, state('FAILED'));
  assert.match(migrated.status.message.parts[0].text, /Server berhenti/);
  assert.equal(migrated.contextId, legacy.contextId);

  const delegated = (await submit('coordinator', 'Tolong koordinasi lintas untuk Social dan Mail.')).result.task;
  assert.equal(delegated.status.state, state('COMPLETED'));
  assert.match(delegated.artifacts[0].parts[0].text, /Ringkasan/);
  const linked = (await rpc('grun-mail', 'ListTasks', { contextId: delegated.contextId, historyLength: 1 })).result.tasks;
  assert.equal(linked[0].metadata.parentTaskId, delegated.id);
  assert.equal(linked[0].metadata.fromAgentId, 'coordinator');
  assert.match(linked[0].history[0].parts[0].text, /Penugasan dari Koordinator/);
  assert.equal((await rpc('meta-ads', 'GetTask', { id: linked[0].id })).error.code, -32001);
  const partial = (await submit('coordinator', 'koordinasi lintas Gagal khusus')).result.task;
  assert.equal(partial.status.state, state('COMPLETED'));
  assert.equal(partial.metadata.partial, true);

  const handed = (await submit('coordinator', [
    '/handoff mail-triage Ringkas email ini dan beri tepat satu tindak lanjut.',
    'Email sintetis untuk uji tenggat booking.',
    'Kirim rekap booking pukul 15.00 WITA.',
    'Data booking belum dilampirkan.',
  ].join('\n'))).result.task;
  assert.equal(handed.status.state, state('COMPLETED'));
  const mailResult = handed.artifacts[0].parts[0].text;
  assert.match(mailResult, /Tenggat kirim rekap: 15\.00 WITA/);
  assert.match(mailResult, /Data booking belum dilampirkan/);
  const mailChildren = (await rpc('grun-mail', 'ListTasks', { contextId: handed.contextId })).result.tasks;
  assert.equal(mailChildren.length, 1);
  assert.equal(mailChildren[0].metadata.parentTaskId, handed.id);
  assert.equal(mailChildren[0].metadata.fromAgentId, 'coordinator');
  assert.equal(mailChildren[0].status.state, state('COMPLETED'));
  assert.equal(mailChildren[0].artifacts[0].parts[0].text, mailResult);
  const waiting = (await submit('coordinator', 'Kapan?')).result.task;
  assert.equal(waiting.status.state, state('INPUT_REQUIRED'));
  const continued = (await submit('coordinator', 'November', { task: waiting })).result.task;
  assert.equal(continued.id, waiting.id);
  assert.equal(continued.status.state, state('COMPLETED'));
  assert.equal(continued.history.length, 3);

  const pending = (await submit('grun-mail', 'tunggu pembatalan', { async: true })).result.task;
  const cancelled = (await rpc('grun-mail', 'CancelTask', { id: pending.id })).result;
  assert.equal(cancelled.status.state, state('CANCELED'));
  const stream = await (await chat('coordinator', '/tim koordinasi lintas untuk Social dan Mail')).text();
  assert.match(stream, /"fromAgentId":"coordinator"/);
  assert.match(stream, /Ringkasan Koordinator/);
  assert.match(stream, /"done":true/);
  assert.doesNotMatch(stream, /^data:\s*\{"(?:roomReport|reportEvidence)":/m);
  const failed = (await submit('grun-mail', 'gagal Luna')).result.task;
  assert.equal(failed.status.state, state('FAILED'));
  const recovered = JSON.parse(await readFile(join(directory, delegated.id + '.json'), 'utf8'));
  assert.equal(recovered.status.state, state('COMPLETED'));
  assert.ok(calls.length >= 12);
  const parityFixture = JSON.parse(await readFile(new URL('../backend/fixtures/rate-parity.json', import.meta.url), 'utf8'));
  const direct = parityFixture.direct;
  const request = '/paritas ' + JSON.stringify({ direct, ota: { ...direct, serviceIncluded: null } });
  const beforeParity = calls.length;
  const parity = await (await chat('rate-parity', request)).text();
  assert.match(parity, /Tidak dapat dibandingkan/);
  assert.match(parity, /Cakupan biaya layanan OTA belum dikonfirmasi/);
  assert.doesNotMatch(parity, /%/);
  const snapshot = await readFile(new URL('../backend/fixtures/google-hotels-snapshot.json', import.meta.url), 'utf8');
  const displayed = await chat('rate-parity', '/harga-tampil ' + snapshot);
  assert.equal(displayed.status, 200);
  assert.match(displayed.headers.get('content-type'), /^text\/event-stream/);
  const events = (await displayed.text()).split('\n\n')
    .filter((line) => line.startsWith('data:'))
    .map((line) => JSON.parse(line.slice(5)));
  assert.ok(events.some((event) => event.done));
  const displayedReport = JSON.parse(events.map((event) => event.t ?? '').join(''));
  assert.equal(displayedReport.synthetic, true);
  assert.equal(displayedReport.rate_equivalence, 'Kesetaraan tarif belum diketahui');
  assert.equal(displayedReport.offers.length, 10);
  assert.ok(displayedReport.offers.some((offer) => offer.comparison?.status === 'Website unggul'));

  assert.equal(calls.length, beforeParity);
  const hermesAuth = (token) => ({ ...pinHeader, Authorization: `Bearer ${token}` });
  const roomChat = (room, auth) => post('/api/chat', {
    room, agentId: 'grun-mail', messages: [{ role: 'user', content: roomQuestion }],
  }, { 'Content-Type': 'application/json', ...auth });
  const scopedPrompt = async (room, auth, status) => {
    const before = calls.length;
    const response = await roomChat(room, auth);
    assert.equal(response.status, 200);
    assert.match(response.headers.get('content-type'), /text\/event-stream/);
    const wire = await response.text();
    const events = wire.split('\n')
      .filter((line) => line.startsWith('data: '))
      .map((line) => JSON.parse(line.slice(6)));
    assert.deepEqual(events[0], { roomReport: { room, status } });
    assert.deepEqual(events.at(-1), { done: true });
    assert.ok(events.every((event) => !('error' in event)));
    assert.equal(events.map((event) => event.t ?? '').join(''), roomNarration);
    assert.equal(calls.length, before + 1);
    const system = calls.at(-1).messages[0].content;
    const soul = await readFile(new URL(`../rooms/${room}/prompts/chat-soul.md`, import.meta.url), 'utf8');
    assert.ok(system.startsWith(soul.trimEnd() + '\n'));
    assert.doesNotMatch(system, /Kamu GRÜN Mail/);
    const contextLine = system.split('\n').at(-1);
    const prefix = 'Konteks laporan ruang sintetis dari backend (JSON): ';
    assert.ok(contextLine.startsWith(prefix));
    const context = JSON.parse(contextLine.slice(prefix.length));
    const evidenceEvents = events.filter((event) => 'reportEvidence' in event);
    if (status === 'available') {
      const expected = { reportEvidence: context };
      assert.deepEqual(evidenceEvents, [expected]);
      assert.deepEqual(events[1], expected);
      assert.doesNotMatch(JSON.stringify(evidenceEvents[0]), /987654321/);
    } else {
      assert.deepEqual(evidenceEvents, []);
    }
    return { system, context, wire };
  };

  const salesRoom = 'sales-marketing';
  const opsRoom = 'operations-performance';
  const salesToken = 's'.repeat(32);
  const opsToken = 'o'.repeat(32);
  const sales = await scopedPrompt(salesRoom, hermesAuth(salesToken), 'available');
  const salesFixture = JSON.parse(await readFile(
    new URL('../backend/fixtures/hermes-sales-report.json', import.meta.url), 'utf8',
  ));
  const salesReport = sales.context.report;
  assert.deepEqual(sales.context, {
    room: salesRoom, status: 'available', report: { ...salesFixture, report: salesReport.report },
  });
  assert.ok(salesReport.report.startsWith(salesFixture.report + '\n\n'));
  const pace = salesReport.report.slice(salesFixture.report.length + 2);
  assert.match(pace, /Sales Production & Booking Pace \(sintetis\)/);
  assert.match(pace, /Uluwatu — parsial; hari berjalan/);
  assert.match(pace, /Canggu — lengkap untuk snapshot/);
  assert.match(pace, /Ubud — kosong; data belum tersedia/);
  assert.match(pace, /2025-12-18 hingga 10:00 WITA/);
  assert.match(pace, /tahun lalu: 2 booking \| 4 room nights \| revenue booked IDR 3600000 \| ADR IDR 900000\.00/);
  assert.match(pace, /tahun lalu: — \(data pembanding tidak tersedia atau tidak sebanding\)/);
  assert.match(pace, /pickup 1 hari/);
  assert.match(pace, /Periode OTB 30 malam 2026-12-17–2027-01-15 WITA/);
  const [, uluwatu, canggu, ubud] = pace.split('\n### ');
  for (const section of [uluwatu, canggu, ubud]) {
    assert.equal([...section.matchAll(/^- \d{4}-\d{2}-\d{2} · Kamar OTB /gm)].length, 30);
  }
  assert.match(uluwatu, /2026-12-18 · Kamar OTB 0 \| kapasitas jual 20 \| tingkat isi 0%/);
  assert.match(uluwatu, /2026-12-19 · Kamar OTB tidak tersedia \| kapasitas jual tidak tersedia \| tingkat isi tidak tersedia/);
  assert.match(canggu, /2026-12-24 · Kamar OTB 6 \| kapasitas jual 8 \| tingkat isi 75%/);
  assert.match(ubud, /2026-12-24 · Kamar OTB tidak tersedia \| kapasitas jual 15 \| tingkat isi tidak tersedia/);
  assert.match(pace, /Room Revenue Finance berdasarkan tanggal posting tidak tersedia/);
  assert.match(sales.system, /^Anda Koordinator Sales & Marketing/);
  assert.doesNotMatch(sales.system, /Briefing Operations|Morning Board demo/);

  const officeReport = (room, auth = pinHeader) => fetch(`${base}/api/office/rooms/${room}/report`, {
    headers: auth,
  });
  const panelSales = await officeReport(salesRoom);
  assert.equal(panelSales.status, 200);
  assert.equal(panelSales.headers.get('cache-control'), 'no-store');
  const panelReport = await panelSales.json();
  assert.deepEqual(panelReport, salesReport);
  const panelHtml = renderMarkdown(panelReport.report);
  assert.equal([...panelHtml.matchAll(/<table>/g)].length, 1);
  assert.match(panelHtml, /<h4>ADR per properti dan kanal \(IDR\)<\/h4>/);
  assert.match(panelHtml, /<th scope="col">Agents &amp; wholesale<\/th>/);
  assert.match(panelHtml, /<th scope="row">Uluwatu<\/th><td>tidak tersedia<\/td><td>1200000\.00<\/td>/);
  assert.deepEqual((await scopedPrompt(salesRoom, pinHeader, 'available')).context, sales.context);
  const mcp = spawnSync(process.env.PYTHON ?? 'python3', ['-B', 'hermes/report_mcp.py'], {
    env: { ...process.env, GRUN_HERMES_ROOM: salesRoom, GRUN_HERMES_ROOM_TOKEN: salesToken, GRUN_HERMES_RUST_URL: base },
    input: JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name: 'read_room_report' } }) + '\n',
    encoding: 'utf8',
  });
  assert.equal(mcp.status, 0, mcp.error?.message);
  const mcpResult = JSON.parse(mcp.stdout).result;
  assert.ok(!mcpResult.isError);
  assert.deepEqual(JSON.parse(mcpResult.content[0].text), salesReport);
  const beforeRejected = calls.length;
  for (const room of [salesRoom, opsRoom]) {
    for (const auth of [{}, { 'x-access-code': '9427' }, { Authorization: `Bearer ${salesToken}` }]) {
      assert.equal((await officeReport(room, auth)).status, 401);
      assert.equal((await roomChat(room, auth)).status, 401);
    }
  }
  assert.equal((await officeReport('unknown')).status, 404);
  const hermesReport = await fetch(`${base}/api/hermes/rooms/${salesRoom}/report`, { headers: pinHeader });
  assert.equal(hermesReport.status, 401);

  const replay = t.mock.method(globalThis, 'fetch', async () => new Response(sales.wire, {
    headers: { 'content-type': 'text/event-stream' },
  }));
  try {
    const chunks = [];
    const answer = await streamChat('grun-mail', [{ role: 'user', content: roomQuestion }], {
      onText: (chunk) => chunks.push(chunk),
      onTask: () => assert.fail('Chat ruang tidak menghasilkan event tugas'),
    });
    assert.equal(answer, roomNarration);
    assert.equal(chunks.join(''), roomNarration);
  } finally {
    replay.mock.restore();
  }

  for (const [room, token] of [[opsRoom, salesToken], [salesRoom, opsToken], [salesRoom, officePin]]) {
    const rejected = await roomChat(room, hermesAuth(token));
    assert.equal(rejected.status, 401);
    assert.match(rejected.headers.get('content-type'), /application\/json/);
    assert.deepEqual(await rejected.json(), { error: 'Akses ruang ditolak atau tidak tersedia.' });
  }
  assert.equal(calls.length, beforeRejected);

  const missingPanel = await officeReport(opsRoom);
  assert.equal(missingPanel.status, 503);
  assert.deepEqual(await missingPanel.json(), { roomReport: { room: opsRoom, status: 'unavailable' } });
  const missing = await scopedPrompt(opsRoom, hermesAuth(opsToken), 'unavailable');
  assert.deepEqual(missing.context, { room: opsRoom, status: 'unavailable' });
  assert.match(missing.system, /^Anda Koordinator Operations & Performance/);
  assert.doesNotMatch(missing.system, /Morning Board demo|Tayangan organik demo/);

  for (const scenario of ['lengkap', 'kosong', 'gagal-dibaca']) {
    const source = new URL(`../rooms/operations-performance/fixtures/derived/${scenario}.json`, import.meta.url);
    const fixtureText = await readFile(source, 'utf8');
    await writeFile(join(directory, 'operations-fixture.json'), fixtureText);
    const { system, context } = await scopedPrompt(opsRoom, hermesAuth(opsToken), 'available');
    const fixture = JSON.parse(fixtureText);
    assert.deepEqual(context, { room: opsRoom, status: 'available', report: fixture }, scenario);
    const panelOps = await officeReport(opsRoom);
    assert.equal(panelOps.status, 200);
    assert.deepEqual(await panelOps.json(), fixture);
    assert.match(system, /^Anda Koordinator Operations & Performance/, scenario);
    assert.deepEqual([...system.matchAll(/^## ([1-6])\. /gm)].map((match) => match[1]), ['1','2','3','4','5','6']);
    assert.match(system, /\[USULAN\] Aturan skor dan prioritas masih usulan/, scenario);
    assert.doesNotMatch(system, /Tayangan organik demo|Koordinator Sales & Marketing/, scenario);

    const { derived } = context.report;
    assert.equal(derived.rules_status, 'USULAN: belum dikonfirmasi pemilik proses');
    if (scenario === 'lengkap') {
      assert.deepEqual((await scopedPrompt(opsRoom, pinHeader, 'available')).context, context);
      assert.ok(derived.priority.length > 0);
      assert.equal(context.report.cases.find((item) => item.id === derived.priority[0]).derived.priority_rank, 1);
    } else if (scenario === 'kosong') {
      assert.equal(derived.cases_section, 0);
      assert.equal(derived.cases_confirmed_note, '0 kasus terbuka (terkonfirmasi)');
      assert.deepEqual(derived.priority, []);
    } else {
      assert.equal(context.report.sources['SRC-REVIEW-DB'].derived.freshness, 'gagal dibaca');
      assert.equal(derived.indicators.review_rate.value, null);
      assert.match(derived.indicators.review_rate.reason, /sumber gagal dibaca/);
      assert.ok(Object.values(context.report.sources).some((item) => item.derived.freshness === 'terkini'));
    }
  }

  const askCoordinator = (content, auth = pinHeader) => post('/api/chat', {
    agentId: 'coordinator', messages: [{ role: 'user', content }],
  }, { 'Content-Type': 'application/json', ...auth });
  const reportAnswer = async (text) => {
    const response = await askCoordinator(text);
    assert.equal(response.status, 200);
    assert.match(response.headers.get('content-type'), /text\/event-stream/);
    const frames = (await response.text()).split('\n')
      .filter((line) => line.startsWith('data: ')).map((line) => JSON.parse(line.slice(6)));
    assert.deepEqual(frames.at(-1), { done: true });
    assert.ok(frames.every((event) => !('error' in event)));
    // Reporting Desk membaca, lalu hasilnya kembali ke tugas Koordinator.
    const tasks = frames.flatMap((event) => event.task ?? []);
    assert.ok(tasks.some((task) => task.agentId === 'reporting-desk' && task.parentTaskId === tasks[0].id));
    assert.deepEqual([tasks.at(-1).id, tasks.at(-1).state], [tasks[0].id, state('COMPLETED')]);
    return frames.map((event) => event.t ?? '').join('');
  };
  for (const auth of [{}, { 'x-access-code': '9427' }]) {
    assert.equal((await askCoordinator('Ringkas Sales dan Operations.', auth)).status, 401);
  }
  const callsBeforeReportQuestions = calls.length;
  const todaysPriorities = await reportAnswer('Rangkum prioritas Sales & Marketing hari ini');
  assert.match(todaysPriorities, /Data Sales & Marketing hari ini tidak tersedia/);
  assert.match(todaysPriorities, /Snapshot produksi sintetis.*2026-12-17 WITA/);
  assert.doesNotMatch(todaysPriorities, /Tayangan organik|\d+ booking|ADR IDR/);

  const unavailableOps = await reportAnswer('Bagaimana Operations dan tingkat ulasan?');
  assert.match(unavailableOps, /\| Tingkat ulasan \|[^\n]+\| belum tersedia \| belum tersedia \| belum tersedia \|/);
  assert.match(unavailableOps, /Review Database \(sintetis\).*gagal dibaca/);

  await writeFile(join(directory, 'operations-fixture.json'), await readFile(
    new URL('../rooms/operations-performance/fixtures/derived/lengkap.json', import.meta.url),
  ));
  const salesDetails = await reportAnswer('Tampilkan ADR, pickup, dan OTB 30 malam Sales.');
  assert.match(salesDetails, /Sales & Marketing \(sintetis\)/);
  assert.doesNotMatch(salesDetails, /Operations & Performance/);
  assert.match(salesDetails, /\| Uluwatu \| tidak tersedia \| 1200000\.00/);
  assert.match(salesDetails, /pickup 1 hari \+3 kamar/);
  assert.match(salesDetails, /pickup: tidak tersedia/i);
  assert.equal([...salesDetails.matchAll(/^- \d{4}-\d{2}-\d{2} · Kamar OTB /gm)].length, 90);

  const daily = await reportAnswer('Bandingkan produksi snapshot Sales dengan kemarin dan tahun lalu.');
  assert.match(daily, /Pembanding produksi kemarin.*2026-12-16 hingga 10:00 WITA/);
  assert.match(daily, /Produksi: 2 booking.*\nProduksi kemarin: 2 booking \| 3 room nights \| revenue booked IDR 2550000 \| ADR IDR 850000\.00/);
  assert.match(daily, /Produksi tahun lalu: 2 booking \| 4 room nights \| revenue booked IDR 3600000/);
  assert.match(daily, /### Canggu.*\n\nProduksi: .*\nProduksi kemarin: 0 booking/);
  assert.match(daily, /### Ubud.*\n\nProduksi: tidak tersedia\.\nProduksi kemarin: tidak tersedia\./);
  assert.doesNotMatch(daily, /Operations & Performance|#### OTB 30 malam/);

  const opsSummary = await reportAnswer('Ringkas Operations & Performance.');
  assert.match(opsSummary, /Operations & Performance \(sintetis\)/);
  assert.match(opsSummary, /GH-UL-001 · kebisingan konstruksi/);
  assert.match(opsSummary, /Kedatangan: 6/);
  assert.doesNotMatch(opsSummary, /Sales & Marketing|Tayangan organik/);
  const combined = await reportAnswer('Ringkas Sales dan Operations dalam satu jawaban.');
  assert.match(combined, /Sales & Marketing \(sintetis\)[\s\S]*Merek A 12[\s\S]*Operations & Performance \(sintetis\)[\s\S]*GH-UL-001/);
  assert.doesNotMatch(combined, /#### OTB 30 malam/);
  await writeFile(join(directory, 'operations-fixture.json'), '{}');
  const partialSummary = await reportAnswer('Ringkas Sales dan Operations termasuk ADR.');
  assert.match(partialSummary, /Merek A 12[\s\S]*ADR per properti dan kanal/);
  assert.match(partialSummary, /Laporan Operations & Performance tidak tersedia/);
  assert.equal(calls.length, callsBeforeReportQuestions);

  await chat('coordinator', 'Satu permintaan terakhir').then((response) => response.text());
  assert.equal((await chat('coordinator', 'melewati batas')).status, 429);
});
