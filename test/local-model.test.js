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
const MODEL = 'model-uji:4b';

async function listen(server) {
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  return server.address().port;
}

async function office(t, env) {
  const probe = http.createServer();
  const port = await listen(probe);
  await new Promise((done) => probe.close(done));
  const directory = await mkdtemp(resolve(tmpdir(), 'grun-local-model-test-'));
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
  const ask = async (agentId, content) => {
    const response = await fetch(base + '/api/chat', { method: 'POST', headers,
      body: JSON.stringify({ agentId, messages: [{ role: 'user', content }] }) });
    assert.equal(response.status, 200);
    const events = (await response.text()).split('\n').filter((line) => line.startsWith('data: '))
      .map((line) => JSON.parse(line.slice(6)));
    return { events, last: events.at(-1), text: events.map((event) => event.t ?? '').join('') };
  };
  return { base, config, headers, ask, directory, child, log: () => log };
}

test('Model lokal merangkum hasil Reporting Desk yang tervalidasi, dan kegagalannya terlihat', async (t) => {
  const calls = [];
  let replies = [];
  const model = http.createServer(async (req, res) => {
    let raw = '';
    for await (const chunk of req) raw += chunk;
    const body = JSON.parse(raw);
    calls.push(body);
    const reply = replies.shift();
    if (reply === undefined) { res.writeHead(500); res.end('gagal'); return; }
    const chunk = (delta) => `data: ${JSON.stringify({ id: 'chatcmpl-uji', model: reply.model ?? body.model, choices: [{ delta }] })}\n\n`;
    res.end(chunk({ content: reply.text ?? reply }) + 'data: [DONE]\n\n');
  });
  const property = 'GRÜN Uluwatu';
  const date = '2026-12-22';
  const loaded = '2026-12-22T01:00:00Z';
  const reads = [];
  const supabase = http.createServer((req, res) => {
    reads.push(req.url);
    res.end(JSON.stringify([req.url.includes('pickup')
      ? { property, business_date: date, pick_up_pilot: { source: 'VHP fixture', period_start: date, period_end: date,
        updated_at: loaded, is_complete: false, data: [
          { source_of_business: 'RSV BY WHATSAPP', bookings: 1, room_nights: 2, revenue_booked_idr: '350000.00' },
          { source_of_business: 'OTA', bookings: 4, room_nights: 15, revenue_booked_idr: '2160000.00' }] } }
      : { property, business_date: date, bookings: 5, room_nights: 17, revenue_booked_idr: '2510000.00', last_loaded_at: loaded }]));
  });
  t.after(() => Promise.all([model, supabase].map((server) => {
    server.closeAllConnections();
    return new Promise((done) => server.close(done));
  })));
  const { base, config, ask, directory, log } = await office(t, {
    GRUN_RUST_LOCAL_MODEL_URL: `http://127.0.0.1:${await listen(model)}/v1/chat/completions`,
    GRUN_RUST_LOCAL_MODEL: MODEL,
    GRUN_HERMES_FIXTURE: '1',
    GRUN_SUPABASE_RO_MOCK_URL: `http://127.0.0.1:${await listen(supabase)}`,
    GRUN_SUPABASE_RO_VIEW: 'ai_office_sales_uluwatu_pilot',
    GRUN_SUPABASE_RO_V3_VIEW: 'ai_office_sales_uluwatu_pickup_pilot',
  });
  assert.deepEqual([config.provider, config.model, config.configured], ['ollama', MODEL, true]);

  const prompt = 'Tampilkan Pick Up Uluwatu untuk 22 Desember 2026 WITA, rinci per kanal.';
  replies = ['Uluwatu mencatat 5 booking, terutama OTA dengan 4 booking. Data masih parsial.'];
  const answer = await ask('coordinator', prompt);
  assert.deepEqual(answer.last, { done: true });
  assert.match(answer.text, /\| OTA \| OTA \| 4 \| 15 \| 2160000 \|/);
  assert.match(answer.text, /\| Total \| \| 5 \| 17 \| 2510000 \|/);
  assert.match(answer.text, /pemuatan yang sama/);
  assert.doesNotMatch(answer.text, /Google Ads|Pickup OTB|\(sintetis\) · data/);
  assert.match(answer.text, /terutama OTA dengan 4 booking\. Data masih parsial\.$/);
  assert.equal(reads.length, 2);
  assert.equal(calls.length, 1);
  assert.equal(calls[0].model, MODEL);
  assert.match(calls[0].messages[1].content, /RSV BY WHATSAPP \(Direct\): Booking 1;[^\n]*\nOTA: Booking 4; Room nights 15; Revenue booked IDR 2160000/);
  assert.match(log(), new RegExp(`model time=\\S+ status=ok model=${MODEL} response_id=chatcmpl-uji`));
  assert.doesNotMatch(log(), /Uluwatu/, 'log tidak memuat isi pesan');

  const tasks = answer.events.filter((event) => event.task).map((event) => event.task);
  const child = tasks.find((task) => task.parentTaskId);
  assert.deepEqual([child.agentId, child.fromAgentId], ['reporting-desk', 'coordinator']);
  assert.equal(tasks.at(-1).agentId, 'coordinator');
  const stored = await Promise.all((await readdir(directory)).filter((name) => name.endsWith('.json'))
    .map(async (name) => JSON.parse(await readFile(resolve(directory, name), 'utf8'))));
  assert.deepEqual(stored.map((task) => task.metadata.sourceRead), [true, true]);

  // Angka yang salah kanal ditulis ulang sekali, lalu ditahan.
  replies = ['OTA mencatat 15 booking.', 'WhatsApp mencatat 4 booking.'];
  const held = await ask('revenue-yield', 'Berapa room nights dan revenue Uluwatu 22 Desember 2026?');
  assert.match(held.text, /Room nights: 17/);
  assert.match(held.text, /Ringkasan model ditahan/);
  assert.doesNotMatch(held.text, /15 booking/);
  assert.equal(calls.length, 3);

  const beforeFailure = reads.length;
  const failed = await ask('coordinator', prompt);
  assert.equal(reads.length, beforeFailure + 2);
  assert.match(failed.text, /\| Total \|[\s\S]*Ringkasan tidak tersedia\. Model lokal model-uji:4b HTTP 500\./);
  const refused = await ask('grun-mail', 'Buat format ringkasan email masuk.');
  assert.match(refused.last.error, /Model lokal model-uji:4b HTTP 500/);
  replies = [{ text: 'Halo', model: 'model-lain' }];
  assert.match((await ask('grun-mail', 'Buat format ringkasan email masuk.')).last.error, /model yang berbeda/);

  const beforeScope = [reads.length, calls.length];
  for (const question of [
    'Tampilkan Pick Up Uluwatu untuk 20 sampai 22 Desember 2026 WITA, rinci per kanal.',
    'Tampilkan Pick Up Uluwatu untuk 23 Desember 2026 WITA, rinci per kanal.',
    'Tampilkan Pick Up Canggu untuk 22 Desember 2026 WITA, rinci per kanal.',
    'Tampilkan Pick Up Uluwatu rinci per kanal.',
  ]) assert.match((await ask('coordinator', question)).text, /data belum tersedia/, question);
  assert.deepEqual([reads.length, calls.length], beforeScope, 'di luar cakupan tidak membaca Supabase');

  replies = ['Periksa tag konversi.\nCTR rata-rata 4,2%.\nCocokkan dengan booking.'];
  const mail = await ask('grun-mail', 'Buat daftar periksa email masuk.');
  assert.match(mail.text, /^Kotak masuk belum terhubung/);
  assert.match(mail.text, /1 baris ditahan karena memuat angka tanpa sumber/);
  assert.doesNotMatch(mail.text, /4,2%/);

  const body = JSON.stringify({ agentId: 'reporting-desk', messages: [{ role: 'user', content: prompt }] });
  assert.equal((await fetch(base + '/api/chat', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body })).status, 401);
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

test('Model lokal ditolak bila bercampur dengan mock atau konfigurasinya tidak lengkap', async (t) => {
  const url = 'http://127.0.0.1:9/v1/chat/completions';
  for (const env of [
    { GRUN_RUST_LOCAL_MODEL_URL: url },
    { GRUN_RUST_LOCAL_MODEL_URL: url, GRUN_RUST_LOCAL_MODEL: MODEL, GRUN_RUST_OPENAI_MOCK_URL: url },
    { GRUN_RUST_LOCAL_MODEL_URL: 'https://contoh.invalid/v1/chat/completions', GRUN_RUST_LOCAL_MODEL: MODEL },
  ]) assert.equal((await office(t, env)).config, null);
});
