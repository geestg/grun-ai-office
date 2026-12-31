import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdtemp, readFile, readdir, rm } from 'node:fs/promises';
import http from 'node:http';
import { tmpdir } from 'node:os';
import { resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';
import test from 'node:test';

const root = fileURLToPath(new URL('..', import.meta.url));
const binary = resolve(root, process.env.CARGO_TARGET_DIR || 'backend/target', 'debug',
  process.platform === 'win32' ? 'grun-ai-office.exe' : 'grun-ai-office');
const PIN = '0427';
const MODEL = 'gpt-6-luna';

async function listen(server) {
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  return server.address().port;
}

async function office(t, env) {
  const probe = http.createServer();
  const port = await listen(probe);
  await new Promise((done) => probe.close(done));
  const directory = await mkdtemp(resolve(tmpdir(), 'grun-luna-sources-test-'));
  const child = spawn(binary, [], {
    cwd: directory,
    env: { PATH: process.env.PATH, PORT: String(port), ACCESS_CODE: PIN, TASK_DATA_DIR: directory, RATE_PER_MINUTE: '90', ...env },
    stdio: ['ignore', 'ignore', 'pipe'],
  });
  let log = '';
  child.stderr.on('data', (data) => { log += data; });
  t.after(async () => {
    if (child.exitCode === null && child.signalCode === null) { child.kill(); await once(child, 'exit'); }
    await rm(directory, { recursive: true, force: true });
  });
  const base = `http://127.0.0.1:${port}`;
  let config;
  for (let attempt = 0; attempt < 80 && !config && child.exitCode === null; attempt += 1) {
    config = await fetch(base + '/api/config').then((response) => response.json(), () => null);
    if (!config) await delay(50);
  }
  const headers = { 'Content-Type': 'application/json', 'X-Access-Code': PIN };
  const ask = async (agentId, content, history = []) => {
    const response = await fetch(base + '/api/chat', { method: 'POST', headers,
      body: JSON.stringify({ agentId, messages: [...history, { role: 'user', content }] }) });
    assert.equal(response.status, 200);
    const events = (await response.text()).split('\n').filter((line) => line.startsWith('data: '))
      .map((line) => JSON.parse(line.slice(6)));
    return { events, last: events.at(-1), text: events.map((event) => event.t ?? '').join('') };
  };
  return { base, config, headers, ask, directory, child, log: () => log };
}

const PROPERTY = 'GRÜN Uluwatu';
const DATE = '2026-12-22';
const PROMPT = 'Tampilkan Pick Up Uluwatu untuk 22 Desember 2026 WITA, rinci per kanal.';

// Mock Luna dan Supabase loopback. Balasan Luna yang tidak disiapkan menjadi HTTP 500.
async function mocks(t, approved) {
  const calls = [];
  const reads = [];
  const state = { replies: [], status: 500, code: undefined };
  const luna = http.createServer(async (req, res) => {
    let raw = '';
    for await (const chunk of req) raw += chunk;
    const body = JSON.parse(raw);
    calls.push(body);
    const reply = state.replies.shift();
    if (reply === undefined) { res.writeHead(state.status); res.end(JSON.stringify({ error: { code: state.code, message: 'sk-rahasia' } })); return; }
    const chunk = (delta) => `data: ${JSON.stringify({ id: 'chatcmpl-uji', model: reply.model ?? `${MODEL}-2026-11-01`, choices: [{ delta }] })}\n\n`;
    res.writeHead(200, { 'x-request-id': 'req-uji' });
    res.end(chunk({ content: reply.text ?? reply }) + 'data: [DONE]\n\n');
  });
  // Pemuatan VHP yang dapat diganti atau diputus oleh tes.
  const vhp = { loaded: '2026-12-22T01:00:00Z', ota: [4, 15, 2160000], down: false };
  const supabase = http.createServer((req, res) => {
    reads.push(req.url);
    if (vhp.down) { res.writeHead(400); res.end(); return; }
    const { loaded, ota: [bookings, nights, revenue] } = vhp;
    res.end(JSON.stringify([req.url.includes('pickup')
      ? { property: PROPERTY, business_date: DATE, pick_up_pilot: { source: 'VHP fixture', period_start: DATE, period_end: DATE,
        updated_at: loaded, is_complete: false, data: [
          { source_of_business: 'RSV BY WHATSAPP', bookings: 1, room_nights: 2, revenue_booked_idr: '350455.00' },
          { source_of_business: 'OTA', bookings, room_nights: nights, revenue_booked_idr: `${revenue}.00` }] } }
      : { property: PROPERTY, business_date: DATE, bookings: bookings + 1, room_nights: nights + 2, revenue_booked_idr: `${revenue + 350455}.00`, last_loaded_at: loaded }]));
  });
  t.after(() => Promise.all([luna, supabase].map((server) => {
    server.closeAllConnections();
    return new Promise((done) => server.close(done));
  })));
  const env = {
    GRUN_RUST_OPENAI_MOCK_URL: `http://127.0.0.1:${await listen(luna)}/v1/chat/completions`,
    GRUN_HERMES_FIXTURE: '1',
    GRUN_SUPABASE_RO_MOCK_URL: `http://127.0.0.1:${await listen(supabase)}`,
    GRUN_SUPABASE_RO_VIEW: 'ai_office_sales_uluwatu_pilot',
    GRUN_SUPABASE_RO_V3_VIEW: 'ai_office_sales_uluwatu_pickup_pilot',
    GRUN_LUNA_APPROVED_SOURCES: approved,
  };
  const app = await office(t, env);
  assert.deepEqual([app.config.provider, app.config.model, app.config.configured], ['openai', MODEL, true]);
  return { ...app, calls, reads, state, vhp, env };
}

test('Luna merangkum VHP yang disetujui, dan kegagalannya terlihat', async (t) => {
  const { base, ask, directory, log, calls, reads, state } = await mocks(t, 'vhp');
  state.replies = ['Uluwatu mencatat 5 booking, terutama OTA dengan 4 booking. Data masih parsial.'];
  const answer = await ask('coordinator', PROMPT);
  assert.deepEqual(answer.last, { done: true });
  assert.match(answer.text, /\| OTA \| OTA \| 4 \| 15 \| 2160000 \|/);
  assert.match(answer.text, /\| Total \| \| 5 \| 17 \| 2510455 \|/);
  assert.match(answer.text, /pemuatan yang sama/);
  assert.doesNotMatch(answer.text, /Google Ads|Pickup OTB|\(sintetis\) · data/);
  assert.match(answer.text, /terutama OTA dengan 4 booking\. Data masih parsial\.$/);
  assert.equal(reads.length, 2);
  assert.equal(calls.length, 1);
  assert.equal(calls[0].model, MODEL);
  assert.match(calls[0].messages[1].content, /RSV BY WHATSAPP \(Direct\): Booking 1;[^\n]*\nOTA: Booking 4; Room nights 15; Revenue booked IDR 2160000/);

  const tasks = answer.events.filter((event) => event.task).map((event) => event.task);
  const child = tasks.find((task) => task.parentTaskId);
  assert.deepEqual([child.agentId, child.fromAgentId], ['reporting-desk', 'coordinator']);
  assert.equal(tasks.at(-1).agentId, 'coordinator');
  assert.match(log(), new RegExp(`luna time=\\S+ task=${tasks[0].id} status=ok http=200 model=${MODEL}-2026-11-01 response_id=chatcmpl-uji request_id=req-uji`));
  assert.doesNotMatch(log(), /Uluwatu/, 'log tidak memuat isi pesan');
  const stored = await Promise.all((await readdir(directory)).filter((name) => name.endsWith('.json'))
    .map(async (name) => JSON.parse(await readFile(resolve(directory, name), 'utf8'))));
  assert.deepEqual(stored.map((task) => task.metadata.sources), [['vhp'], ['vhp']]);

  // Angka yang salah kanal ditulis ulang sekali, lalu ditahan.
  state.replies = ['OTA mencatat 15 booking.', 'WhatsApp mencatat 4 booking.'];
  const held = await ask('revenue-yield', 'Berapa room nights dan revenue Uluwatu 22 Desember 2026?');
  assert.match(held.text, /Room nights: 17/);
  assert.match(held.text, /Ringkasan model ditahan/);
  assert.doesNotMatch(held.text, /15 booking/);
  assert.equal(calls.length, 3);

  const failed = await ask('coordinator', PROMPT);
  assert.match(failed.text, /\| Total \|[\s\S]*Ringkasan tidak tersedia\. GPT-6 Luna HTTP 500: layanan OpenAI sedang terganggu\./);
  for (const [status, code, cause] of [[401, 'invalid_api_key', 'key backend ditolak'], [429, 'insufficient_quota', 'kuota OpenAI habis'], [404, 'model_not_found', 'model gpt-6-luna tidak tersedia']]) {
    Object.assign(state, { status, code });
    const refused = await ask('grun-mail', 'Buat format ringkasan email masuk.');
    assert.match(refused.last.error, new RegExp(`GPT-6 Luna HTTP ${status}: ${cause}`));
  }
  assert.doesNotMatch(log(), /sk-rahasia/);
  state.replies = [{ text: 'Halo', model: 'gpt-6-lunar' }];
  assert.match((await ask('grun-mail', 'Buat format ringkasan email masuk.')).last.error, /model selain gpt-6-luna/);

  state.replies = ['Periksa tag konversi.\nCTR rata-rata 4,2%.\nCocokkan dengan booking.'];
  const mail = await ask('grun-mail', 'Buat daftar periksa email masuk.');
  assert.match(mail.text, /^Kotak masuk belum terhubung/);
  assert.match(mail.text, /1 baris ditahan karena memuat angka tanpa sumber/);
  assert.doesNotMatch(mail.text, /4,2%/);

  const body = JSON.stringify({ agentId: 'reporting-desk', messages: [{ role: 'user', content: PROMPT }] });
  assert.equal((await fetch(base + '/api/chat', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body })).status, 401);
});

test('Tanpa persetujuan, hasil VHP tampil dari backend dan tidak pernah sampai ke Luna', async (t) => {
  const { ask, base, headers, calls, reads, state } = await mocks(t, '');
  const withheld = /Ringkasan Luna tidak dibuat karena pengiriman data VHP via Supabase ke Luna belum disetujui\.$/;
  const data = /2510455|2\.510\.455|350455|2160000|RSV BY WHATSAPP/;

  // Pesan langsung ke Koordinator dan spesialis.
  const answer = await ask('coordinator', PROMPT);
  assert.deepEqual(answer.last, { done: true });
  assert.match(answer.text, /\| Total \| \| 5 \| 17 \| 2510455 \|/);
  assert.match(answer.text, withheld);
  assert.match((await ask('revenue-yield', 'Berapa revenue Uluwatu 22 Desember 2026?')).text, withheld);

  // Handoff: hasil spesialis kembali ke percakapan asal.
  const handoff = await ask('coordinator', `/handoff reporting-desk ${PROMPT}`);
  assert.deepEqual(handoff.last, { done: true });
  assert.match(handoff.text, /\| Total \| \| 5 \| 17 \| 2510455 \|/);
  const tasks = handoff.events.filter((event) => event.task).map((event) => event.task);
  assert.ok(tasks.some((task) => task.agentId === 'reporting-desk' && task.parentTaskId === tasks[0].id));
  assert.deepEqual([tasks.at(-1).id, tasks.at(-1).agentId], [tasks[0].id, 'coordinator']);
  assert.equal(calls.length, 0);

  // Riwayat: tugas tercatat, jawaban dari versi lama, dan salinan pengguna sama-sama dilepas.
  const plan = JSON.stringify({ action: 'reply', question: '', tasks: [] });
  state.replies = [plan, 'Siapkan daftar pertanyaan untuk tim.'];
  const history = [
    { role: 'user', content: PROMPT }, { role: 'assistant', content: answer.text },
    { role: 'user', content: 'OTA\tOTA\t4\t15\t2160000' }, { role: 'assistant', content: 'Versi lama: revenue 2.510.455' },
  ];
  assert.deepEqual((await ask('coordinator', 'Bantu susun agenda rapat.', history)).last, { done: true });
  assert.equal(calls.length, 2);
  for (const call of calls) {
    assert.doesNotMatch(JSON.stringify(call), data);
    assert.match(JSON.stringify(call), /tidak disertakan/);
  }
  // Jawaban Luna yang tercatat tanpa sumber tetap menjadi konteks.
  state.replies = [plan, 'Baik.'];
  await ask('coordinator', 'Lanjutkan.', [{ role: 'user', content: 'Bantu susun agenda rapat.' }, { role: 'assistant', content: 'Siapkan daftar pertanyaan untuk tim.' }]);
  assert.equal(calls.at(-1).messages[2].content, 'Siapkan daftar pertanyaan untuk tim.');

  // Salinan hasil di pesan langsung ditolak sebelum Luna dipanggil, juga lewat A2A.
  // Angka yang hanya pernah tampil di panel juga dikenali, termasuk ADR yang dibulatkan.
  assert.equal((await fetch(`${base}/api/office/sales-production?property=Uluwatu&period=${DATE}`, { headers })).status, 200);
  const before = calls.length;
  assert.match((await ask('grun-mail', 'Buat email: ADR Rp175.228')).last.error, /belum disetujui/);
  const outside = await ask('coordinator', 'Tampilkan Sales Production lengkap Canggu 22 Desember 2026.');
  assert.doesNotMatch(outside.text, /Ringkasan Luna tidak dibuat/, 'tanpa data tidak ada yang ditahan');
  for (const agent of ['coordinator', 'grun-mail']) {
    const pasted = await ask(agent, 'Buat email dari angka ini: Rp2.510.455');
    assert.match(pasted.last.error, /memuat hasil VHP via Supabase yang belum disetujui/);
  }
  const rpc = await fetch(`${base}/api/a2a/grun-mail`, { method: 'POST', headers: { ...headers, 'A2A-Version': '1.0' },
    body: JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'SendMessage', params: { message: { role: 'ROLE_USER', messageId: 'uji-1', parts: [{ text: 'Buat email: revenue 2510455' }] } } }) }).then((response) => response.json());
  assert.equal(rpc.result.task.status.state, 'TASK_STATE_FAILED');
  assert.equal(calls.length, before);

  // Delegasi tim: hasil spesialis tampil, Koordinator tidak merangkumnya lewat Luna.
  state.replies = [JSON.stringify({ action: 'delegate', question: '', tasks: [
    { target: 'reporting-desk', brief: 'Baca Pick Up' }, { target: 'grun-mail', brief: 'Susun draf' }] }), 'Draf untuk tim.'];
  const team = await ask('coordinator', `/tim ${PROMPT}`);
  assert.match(team.text, /### Reporting Desk[\s\S]*2510455[\s\S]*### GRÜN Mail[\s\S]*Draf untuk tim\./);
  assert.match(team.text, withheld);
  assert.equal(calls.length, before + 2);
  assert.doesNotMatch(JSON.stringify(calls), data);

  const beforeScope = [reads.length, calls.length];
  for (const question of [
    'Tampilkan Pick Up Uluwatu untuk 20 sampai 22 Desember 2026 WITA, rinci per kanal.',
    'Tampilkan Pick Up Uluwatu untuk 23 Desember 2026 WITA, rinci per kanal.',
    'Tampilkan Pick Up Canggu untuk 22 Desember 2026 WITA, rinci per kanal.',
    'Tampilkan Pick Up Uluwatu rinci per kanal.',
  ]) {
    for (const [agent, prefix] of [['coordinator', ''], ['reporting-desk', ''], ['coordinator', '/handoff reporting-desk ']]) {
      assert.match((await ask(agent, prefix + question)).text, /data belum tersedia/, `${agent}: ${prefix}${question}`);
    }
  }
  assert.deepEqual([reads.length, calls.length], beforeScope, 'di luar cakupan tidak membaca Supabase');
});

test('Mode nyata tanpa sumber tidak memakai angka fixture', async (t) => {
  const { base, headers } = await office(t, {});
  for (const brand of ['grun-resorts', 'stilt-studios']) {
    assert.equal((await fetch(`${base}/api/pilot/linkedin/${brand}`)).status, 401);
    const response = await fetch(`${base}/api/pilot/linkedin/${brand}`, { headers });
    assert.equal(response.status, 503);
    assert.doesNotMatch(await response.text(), /300|100/);
  }
  const operations = await fetch(`${base}/api/office/rooms/operations-performance/report`, { headers });
  assert.equal(operations.status, 503);
  assert.match((await operations.json()).error, /Data Operations belum tersedia/);
});

test('Briefing satu versi per hari menjadi konteks pertanyaan lanjutan tanpa sampai ke Luna', async (t) => {
  const { base, headers, calls, reads, state, directory } = await mocks(t, '');
  const open = (path = '', options = {}) => fetch(`${base}/api/office/briefing${path}`, { headers, ...options });
  assert.equal((await fetch(`${base}/api/office/briefing`)).status, 401);
  const [first, again] = await Promise.all([open(), open()].map(async (response) => (await response).json()));
  assert.equal(reads.length, 2, 'dua tab yang dibuka bersamaan membaca sumber sekali');
  assert.deepEqual(again, first);
  const today = new Date(Date.now() + 8 * 3600_000).toISOString().slice(0, 10);
  assert.deepEqual([first.id, first.date, first.synthetic], [`${today}.1`, today, true]);
  const sample = JSON.parse(await readFile(new URL('./fixtures/briefing.json', import.meta.url)));
  assert.deepEqual(Object.keys(sample).sort(), Object.keys(first).sort());
  assert.deepEqual(Object.keys(sample.items[0]).sort(), Object.keys(first.items[0]).sort(), 'fixture tampilan mengikuti Rust');

  // Satu angka lintas bubble, pesan, dan panel rincian dari versi yang sama.
  const sales = first.items.find((item) => item.topic === 'penjualan');
  const report = await (await fetch(`${base}/api/office/sales-production?briefing=${first.id}`, { headers })).json();
  assert.equal(report.totals.room_nights, 17);
  // Tanggal briefing, tanggal data, dan waktu pemuatan disebut terpisah; targetnya belum terverifikasi.
  assert.match(first.headline, /^Pick Up terakhir tersedia untuk 22 Desember( 2026)?: 17 room nights\. Data hari ini belum tersedia\.$/);
  assert.equal(sales.headline, first.headline);
  // Pesannya hanya memuat temuan utama; papan memuat satu angka dan konteksnya tanpa mengulang angka itu.
  // Prioritas B2B menyusul dengan tindakannya, tanpa menunggu ditanya.
  const b2b = first.items.find((item) => item.topic === 'b2b');
  assert.deepEqual(first.text.split('\n\n').slice(1), [first.headline, `${b2b.headline} ${b2b.action}`], first.text);
  assert.deepEqual([b2b.source, b2b.owner, b2b.lead.value, b2b.weight, b2b.table.rows.length], ['Fixture sintetis', 'Rani', '2', 92, 5]);
  assert.match(b2b.action, /^Balas hari ini\. Langkah tercatat: /);
  assert.equal('b2b' in first, false, 'catatan CRM lengkap tidak dikirim ke browser');
  assert.deepEqual(sales.lead, { value: '17', unit: 'room nights' });
  assert.match(sales.context, /^5 booking · data 22 Des( 2026)? · parsial$/);
  assert.deepEqual(sales.table.rows.map((row) => row.slice(0, 3)), [['OTA', '15', 'Rp2.160.000'], ['RSV BY WHATSAPP', '2', 'Rp350.455']]);
  assert.match(sales.finding, /17 room nights dari 5 booking\. Data hari ini belum tersedia\. Target harian belum terverifikasi\./);
  // On the books memakai tanggal inap dari fixture berlabel, terpisah dari Pick Up dan tanpa okupansi.
  const nights = first.items.find((item) => item.topic === 'inap');
  assert.deepEqual([nights.basis, nights.source, nights.period_start, nights.weight, nights.table.rows.length], ['tanggal inap', 'Fixture sintetis', today, 0, 7]);
  assert.doesNotMatch(JSON.stringify(nights), /%|kamar aktif|kapasitas jual \d/);
  assert.deepEqual([sales.period_end, sales.figures.find((figure) => figure.label === 'Target room nights per hari').value], [DATE, 'belum terverifikasi']);
  assert.equal(report.fill[0].percent, null);
  assert.doesNotMatch(first.text + JSON.stringify(sales), /Capaian|% dari target|\b67\b|53,6/);
  assert.equal(sales.figures.find((figure) => figure.label === 'Room nights').value, '17');
  assert.match(first.text, /^Briefing [^\n]* · data contoh/);
  assert.equal((await open('/2020-01-01.1')).status, 404);
  assert.equal((await open('/..%2Fbukan')).status, 400);
  assert.equal((await (await open('', { method: 'POST' })).json()).id, first.id, 'isi sama tetap versi yang sama');
  assert.equal(reads.length, 4);

  const chat = async (content, extra = {}) => {
    const response = await fetch(`${base}/api/chat`, { method: 'POST', headers, body: JSON.stringify({ agentId: 'coordinator', briefing: first.id,
      messages: [{ role: 'assistant', content: 'x' }, { role: 'user', content: 'Halo' }, { role: 'assistant', content: first.text }, { role: 'user', content }], ...extra }) });
    return (await response.text()).split('\n').filter((line) => line.startsWith('data: ')).map((line) => JSON.parse(line.slice(6)));
  };
  const answer = (await chat('Kenapa cuma 17 room nights?')).map((event) => event.t ?? '').join('');
  assert.match(answer, new RegExp(`versi ${first.id}[\\s\\S]*GRÜN Uluwatu · tanggal booking 22 Desember 2026[\\s\\S]*- Room nights: 17[\\s\\S]*tidak mencatat penyebabnya`));
  assert.match(answer, /belum disetujui\.$/);
  const say = async (content) => (await chat(content)).map((event) => event.t ?? '').join('');
  assert.match(await say('Berapa pick up hari ini?'), /22 Desember( 2026)?: 17 room nights dari 5 booking\. Data hari ini belum tersedia/);
  const whole = await say('Tampilkan Sales Production lengkap Uluwatu 22 Desember 2026.');
  assert.match(whole, new RegExp(`versi ${first.id}[\\s\\S]*- Room nights: 17[\\s\\S]*\\| Total \\| \\| 5 \\| 17 \\|`));
  assert.ok(whole.includes(`pemuatan ${report.loaded_at}`));
  // Tanggal dan properti di luar persetujuan tidak dikueri, dari chat maupun panel.
  for (const [property, period] of [['Uluwatu', 'hari ini'], ['Uluwatu', 'kemarin'], ['Uluwatu', '23 Desember 2026'], ['Uluwatu', '30 hari'], ['Canggu', '22 Desember 2026']]) {
    assert.match(await say(`Tampilkan Sales Production lengkap ${property} ${period}.`), /data belum tersedia/, `${property} ${period}`);
    const outside = await (await fetch(`${base}/api/office/sales-production?${new URLSearchParams({ property, period })}`, { headers })).json();
    assert.equal(outside.totals, null, `${property} ${period}`);
  }
  assert.deepEqual([reads.length, calls.length], [4, 0], 'jawaban memakai versi tersimpan, bukan pembacaan baru');
  for (const read of reads) {
    const query = new URL(read, 'http://127.0.0.1').searchParams;
    assert.deepEqual([query.get('property'), query.get('booking_date') ?? query.get('business_date')], [`eq.${PROPERTY}`, `eq.${DATE}`], 'briefing hanya membaca cakupan pilot');
  }

  state.replies = [JSON.stringify({ action: 'reply', question: '', tasks: [] }), 'Siap.'];
  assert.deepEqual((await chat('Bantu siapkan agenda rapat.')).at(-1), { done: true });
  assert.equal(calls.length, 2);
  assert.doesNotMatch(JSON.stringify(calls), /17 room nights|2\.510\.455/, 'briefing tertutup dilepas dari riwayat');
  assert.match((await chat('Buat email dari angka ini: Rp2.510.455')).at(-1).error, /belum disetujui/);
  assert.equal(calls.length, 2);
  assert.deepEqual((await readdir(resolve(directory, 'briefings'))).filter((name) => name.endsWith('.json')), [`${first.id}.json`]);
});

test('Pipeline B2B dijawab dari versi briefing, dan nama klien tidak sampai ke Luna', async (t) => {
  const { base, headers, calls, ask } = await mocks(t, '');
  const { id } = await (await fetch(`${base}/api/office/briefing`, { headers })).json();
  const chat = async (content) => {
    const response = await fetch(`${base}/api/chat`, { method: 'POST', headers, body: JSON.stringify({ agentId: 'coordinator', briefing: id, messages: [{ role: 'user', content }] }) });
    const events = (await response.text()).split('\n').filter((line) => line.startsWith('data: ')).map((line) => JSON.parse(line.slice(6)));
    return { text: events.map((event) => event.t ?? '').join(''), last: events.at(-1) };
  };
  for (const [question, expected] of [
    ['Prospek mana yang perlu follow-up?', /Contoh Retret Pagi\*\*: Balas hari ini[\s\S]*Contoh Pernikahan Senja\*\*: Balas hari ini[\s\S]*Contoh Retret Yoga\*\*: Hubungi lagi/],
    ['Siapa penanggung jawab prospek B2B?', /\| Bayu \| 2 \| 2 \| Rp235\.000\.000 \|[\s\S]*\| belum tercatat \| 1 \| 1 \|/],
    ['Tenggat B2B apa yang dekat?', /Contoh Retret Pagi[\s\S]*Contoh Grup Kantor[\s\S]*3 peluang terbuka belum punya tenggat tertulis/],
    ['Peluang penjualan terbesar?', /Contoh Pernikahan Senja[\s\S]*Rp240\.000\.000[\s\S]*Contoh Makan Malam\*\*[^\n]*Potensi belum tercatat/],
    ['Bagaimana status Contoh Pernikahan Senja?', /- Pemilik: belum tercatat[\s\S]*Tetapkan pemilik dan tenggat\./],
  ]) {
    const { text } = await chat(question);
    assert.ok(text.startsWith('Mengacu briefing') && text.includes(`versi ${id}. Data contoh, bukan hasil live.`), text);
    assert.match(text, expected, question);
    assert.match(text, /data Sales CRM ke Luna belum disetujui\.$/);
  }
  // Tanpa briefing, Koordinator meneruskan ke pemilik sumbernya.
  const direct = await ask('coordinator', 'Prospek B2B mana yang perlu follow-up?');
  assert.match(direct.text, /Contoh Retret Pagi/);
  assert.ok(direct.events.some((event) => event.task?.agentId === 'revenue-yield' && event.task.parentTaskId));
  assert.match((await chat('Buat email untuk Contoh Pernikahan Senja')).last.error, /memuat hasil [^.]*Sales CRM[^.]* yang belum disetujui/);
  assert.equal(calls.length, 0);
  const approved = await mocks(t, 'sales-crm');
  approved.state.replies = ['Ada 5 peluang terbuka.'];
  assert.match((await approved.ask('revenue-yield', 'Bagaimana pipeline B2B?')).text, /Ada 5 peluang terbuka\.$/);
  assert.equal(approved.calls.length, 1);
});

test('Mode nyata tanpa izin CRM menyebut sebabnya dan tidak memakai fixture', async (t) => {
  const { ask, base, headers } = await office(t, {});
  const briefing = await (await fetch(`${base}/api/office/briefing`, { headers })).json();
  assert.equal(briefing.items.some((item) => item.topic === 'b2b'), false);
  assert.match(briefing.gaps.find((gap) => gap.title === 'Prioritas B2B').reason, /belum diizinkan/);
  const { text } = await ask('coordinator', 'Prospek B2B mana yang perlu follow-up?');
  assert.match(text, /data belum tersedia\. Sales CRM di Google Sheets belum diizinkan/);
  assert.doesNotMatch(JSON.stringify(briefing) + text, /Contoh/);
});

test('Job briefing: diulang tanpa duplikasi, koreksi menjadi versi baru, kegagalan mempertahankan snapshot', async (t) => {
  const { base, headers, reads, vhp, env, directory } = await mocks(t, '');
  // Proses terpisah dengan penyimpanan yang sama dengan server, seperti yang dijalankan timer.
  const job = async () => {
    const child = spawn(binary, ['--briefing-daily'], { cwd: directory, env: { PATH: process.env.PATH, ACCESS_CODE: PIN, TASK_DATA_DIR: directory, ...env } });
    let out = '';
    child.stdout.on('data', (data) => { out += data; });
    child.stderr.on('data', (data) => { out += data; });
    const [code] = await once(child, 'close');
    return { code, out };
  };
  const get = async (path) => (await fetch(base + path, { headers })).json();
  const files = async (path) => (await readdir(resolve(directory, path))).filter((name) => name.endsWith('.json')).sort();
  const snapshot = async () => JSON.parse(await readFile(resolve(directory, `snapshots/pick-up/uluwatu/${DATE}.json`), 'utf8'));
  const nights = (briefing) => briefing.items[0].figures.find((figure) => figure.label === 'Room nights').value;

  const first = await job();
  assert.equal(first.code, 0, first.out);
  assert.match(first.out, /\.1: versi baru\./);
  assert.doesNotMatch(first.out, /17 room nights|2\.?510\.?455/, 'log job tanpa angka bisnis');
  assert.match((await job()).out, /\.1: tidak berubah\./);
  const opened = await get('/api/office/briefing');
  assert.deepEqual([await files('briefings'), await files('snapshots/pick-up/uluwatu')], [[`${opened.id}.json`], [`${DATE}.json`]]);
  assert.deepEqual([(await snapshot()).version, reads.length], [1, 4], 'membuka kantor memakai hasil job');

  // Pemuatan baru dengan angka yang sama hanya memajukan waktu pemeriksaan.
  vhp.loaded = '2026-12-22T05:00:00Z';
  assert.match((await job()).out, /tidak berubah\. .*Pemuatan VHP terakhir 22 Desember 2026 13:00 WITA/);
  const same = await get('/api/office/briefing');
  assert.deepEqual([same.id, same.text], [opened.id, opened.text]);
  assert.match(same.source_check, /13:00 WITA, snapshot Pick Up 22 Desember 2026 v1\. Pemuatan berikutnya terlambat\./);
  assert.equal(same.source_alert, true);

  // Koreksi angka: versi baru yang sama di pesan, Morning Board, panel, dan chat.
  Object.assign(vhp, { loaded: '2026-12-22T11:00:00Z', ota: [3, 12, 1800000] });
  assert.match((await job()).out, /\.2: versi baru\./);
  const corrected = await get('/api/office/briefing');
  const panel = await get(`/api/office/sales-production?briefing=${corrected.id}`);
  assert.deepEqual([corrected.items[0].snapshot_version, panel.snapshot_version, nights(corrected), panel.totals.room_nights], [2, 2, '14', 14]);
  assert.equal(nights(await get(`/api/office/briefing/${opened.id}`)), '17', 'pesan lama tetap dapat ditelusuri');
  const chat = await (await fetch(`${base}/api/chat`, { method: 'POST', headers, body: JSON.stringify({ agentId: 'coordinator', briefing: corrected.id,
    messages: [{ role: 'user', content: 'Tampilkan Sales Production lengkap Uluwatu 22 Desember 2026.' }] }) })).text();
  assert.match(chat, /snapshot v2/);
  assert.match(chat, /- Room nights: 14/);

  // Sumber putus: kode keluar gagal, pesan dan angka terakhir tetap, statusnya terlihat.
  vhp.down = true;
  const failed = await job();
  assert.equal(failed.code, 1, failed.out);
  const kept = await get('/api/office/briefing');
  assert.deepEqual([kept.id, nights(kept), kept.refresh_failed, kept.source_alert], [corrected.id, '14', true, true]);
  assert.match(kept.source_check, /Sebagian sumber gagal dibaca, jadi angka terakhir dipertahankan\./);
  const stored = await snapshot();
  assert.deepEqual([stored.version, stored.loads.map((load) => load.version), stored.failed_at !== null], [2, [1, 1, 2], true]);
  vhp.down = false;
  assert.equal((await job()).code, 0);
  assert.equal((await get('/api/office/briefing')).source_check.includes('gagal'), false);
  for (const read of reads) assert.match(decodeURIComponent(read), new RegExp(`property=eq\\.${PROPERTY.replace(' ', '[+ ]')}.*(booking|business)_date=eq\\.${DATE}`));
});

test('Tanpa key, chat menyebut Luna belum dikonfigurasi dan pengaturan model lain ditolak', async (t) => {
  const app = await office(t, { GRUN_RUST_LOCAL_MODEL_URL: 'http://127.0.0.1:9/v1/chat/completions', GRUN_RUST_LOCAL_MODEL: 'lama' });
  assert.deepEqual([app.config.provider, app.config.model, app.config.configured], ['openai', MODEL, false]);
  const { last } = await app.ask('coordinator', 'Halo');
  assert.match(last.error, /GPT-6 Luna belum dikonfigurasi\. Isi GRUN_RUST_OPENAI_API_KEY/);
  assert.match(app.log(), /status=belum_dikonfigurasi/);

  const url = 'http://127.0.0.1:9/v1/chat/completions';
  for (const env of [
    { GRUN_RUST_OPENAI_MOCK_URL: url },
    { GRUN_RUST_OPENAI_MOCK_URL: url, GRUN_RUST_OPENAI_API_KEY: 'uji', GRUN_HERMES_FIXTURE: '1' },
    { GRUN_LUNA_APPROVED_SOURCES: 'operations' },
    { GRUN_LUNA_APPROVED_SOURCES: 'semua' },
  ]) assert.equal((await office(t, env)).config, null, JSON.stringify(Object.keys(env)));
});

test('Laporan pada cakupan pilot memakai angka VHP, berstatus parsial, dan tidak memanggil Luna', async (t) => {
  const { ask, base, headers, calls, reads } = await mocks(t, 'vhp');
  const answer = await ask('coordinator', 'Buat laporan Pick Up Uluwatu 22 Desember 2026');
  assert.deepEqual(answer.last, { done: true });
  const card = answer.events.find((event) => event.report)?.report;
  assert.deepEqual([card?.kind, card?.property, card?.status], ['pick-up', PROPERTY, 'parsial'], answer.text);
  assert.match(answer.text, /- Booking: 5\n- Room nights: 17\n- Revenue booked: Rp2\.510\.455\n/);
  const document = await fetch(`${base}/api/office/reports/${card.id}`, { headers }).then((response) => response.json());
  assert.ok(document.gaps.length && document.origins.every((origin) => origin.status === 'parsial'), JSON.stringify(document.origins));
  const before = reads.length;
  const outside = await ask('coordinator', 'Buat laporan Pick Up Canggu 22 Desember 2026');
  assert.match(outside.text, /belum dapat dibuat/);
  assert.equal(outside.events.some((event) => event.report), false);
  assert.equal(reads.length, before, 'di luar izin tidak ada kueri');
  assert.equal(calls.length, 0);
});
