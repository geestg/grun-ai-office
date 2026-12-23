import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { randomInt } from 'node:crypto';
import { once } from 'node:events';
import { mkdtemp, rm } from 'node:fs/promises';
import http from 'node:http';
import { tmpdir } from 'node:os';
import { resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';
import test from 'node:test';

async function listen(server) {
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  return server.address().port;
}

test('Koordinator membaca satu agregat Sales Production dari mock Supabase RO', async (t) => {
  const calls = [];
  const row = {
    property: 'GRÜN Uluwatu', business_date: '2026-12-22', bookings: 2,
    room_nights: 5, revenue_booked_idr: 5700000, last_loaded_at: '2026-12-22T00:20:00Z',
    is_complete: false,
  };
  let rows = [row];
  let status = 200;
  const section = (source, data) => ({ source, data, period_start: row.business_date,
    period_end: row.business_date, updated_at: row.last_loaded_at, is_complete: false });
  const v3 = { property: row.property, business_date: row.business_date,
    hourly: section('VHP fixture', [{ hour: 8, bookings: 1, room_nights: 2, revenue_booked_idr: 950000 }]),
    web: section('GA fixture', { sessions: 23 }),
    meta_objectives: section('Meta fixture', [{ objective: 'website_forms', results: 0, spend_idr: 10 }]),
    pick_up_report: section('Workbook fixture', [{ channel: 'Website', room_nights: 2, revenue_usd: 100 }]),
    sales_by_channels: [section('Workbook fixture', [{ channel: 'Direct', room_nights: 1, revenue_usd: 50 }])],
  };
  const mock = http.createServer((req, res) => {
    calls.push({ method: req.method, url: req.url, hasCredentials: Boolean(req.headers.apikey || req.headers.authorization) });
    res.writeHead(status, { 'content-type': 'application/json' });
    res.end(JSON.stringify(req.url.startsWith("/rest/v1/sales_production_v3_ro?") ? [v3] : rows));
  });
  const mockPort = await listen(mock);
  t.after(() => { mock.closeAllConnections(); return new Promise((done) => mock.close(done)); });
  const probe = http.createServer();
  const port = await listen(probe);
  await new Promise((done) => probe.close(done));

  const root = fileURLToPath(new URL('..', import.meta.url));
  const directory = await mkdtemp(resolve(tmpdir(), 'grun-supabase-ro-test-'));
  t.after(() => rm(directory, { recursive: true, force: true }));
  const pin = String(randomInt(1000, 10000));
  const binary = resolve(root, process.env.CARGO_TARGET_DIR || 'backend/target', 'debug',
    process.platform === 'win32' ? 'grun-ai-office.exe' : 'grun-ai-office');
  const child = spawn(binary, [], {
    cwd: directory,
    env: {
      PATH: process.env.PATH, PORT: String(port), ACCESS_CODE: pin, TASK_DATA_DIR: directory,
      GRUN_HERMES_FIXTURE: '1', GRUN_SUPABASE_RO_MOCK_URL: `http://127.0.0.1:${mockPort}`,
      GRUN_SUPABASE_RO_VIEW: 'sales_production_daily_ro',
      GRUN_SUPABASE_RO_V3_VIEW: 'sales_production_v3_ro',
    },
    stdio: 'ignore',
  });
  t.after(async () => {
    if (child.exitCode === null && child.signalCode === null) {
      child.kill();
      await once(child, 'exit');
    }
  });
  const base = `http://127.0.0.1:${port}`;
  t.diagnostic(`Backend fixture di :${port}; mock Supabase RO di :${mockPort}.`);
  let config;
  for (let attempt = 0; attempt < 80; attempt += 1) {
    config = await fetch(base + '/api/config').then((response) => response.json(), () => null);
    if (config || child.exitCode !== null) break;
    await delay(50);
  }
  assert.equal(config?.needsCode, true);
  assert.equal(config?.configured, false, 'uji ini tidak memakai model');
  const prompt = 'Tampilkan Sales Production GRÜN Uluwatu pada 22 Desember 2026 WITA.';
  const ask = (content, auth = true) => fetch(base + '/api/chat', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', ...(auth ? { 'X-Access-Code': pin } : {}) },
    body: JSON.stringify({ agentId: 'coordinator', messages: [{ role: 'user', content }] }),
  });
  const answer = async (content = prompt) => {
    const response = await ask(content);
    assert.equal(response.status, 200);
    const events = (await response.text()).split('\n').filter((line) => line.startsWith('data: '))
      .map((line) => JSON.parse(line.slice(6)));
    assert.deepEqual(events.at(-1), { done: true });
    return events.map((event) => event.t ?? '').join('');
  };

  assert.equal((await ask(prompt, false)).status, 401);
  assert.equal(calls.length, 0);
  const output = await answer();
  assert.match(output, /GRÜN Uluwatu \(sintetis\)/);
  assert.match(output, /2026-12-22 WITA/);
  assert.match(output, /Status: parsial \(kelengkapan belum terverifikasi\)/);
  assert.match(output, /Booking: 2\n- Room nights: 5\n- Revenue booked: IDR 5700000\n- ADR: IDR 1140000\.00/);
  assert.match(output, /Waktu pemuatan terakhir: 2026-12-22 08:20:00 WITA/);
  assert.equal(calls.length, 1);
  assert.equal(calls[0].method, 'GET');
  assert.equal(calls[0].hasCredentials, false);
  const url = new URL(calls[0].url, base);
  assert.equal(url.pathname, '/rest/v1/sales_production_daily_ro');
  assert.deepEqual(Object.fromEntries(url.searchParams), {
    select: 'property,business_date,bookings,room_nights,revenue_booked_idr,last_loaded_at,is_complete',
    property: 'eq.GRÜN Uluwatu', business_date: 'eq.2026-12-22', limit: '2',
  });

  assert.match(await answer('Tampilkan produksi Sales Canggu pada 2026-12-22.'), /belum tersedia/);
  assert.equal(calls.length, 1);
  const brief = await answer('Tampilkan Sales Production v3 Uluwatu untuk 22 Desember 2026 WITA.');
  assert.match(brief, /VHP fixture.*2026-12-22.*08:20:00 WITA/);
  assert.match(brief, /\| 08:00 \| 1 \| 2 \| 950000 \| 475000\.00/);
  assert.match(brief, /Google Ads · data belum tersedia/);
  assert.match(brief, /Sesi web · 23 · GA fixture/);
  assert.match(brief, /Formulir web dikirim \| 0 \| 10 \| data belum tersedia/);
  assert.match(brief, /\| Website \| Direct \| 2 \| 100\.00/);
  assert.match(brief, /\| Direct \| Direct \| 1 \| 50\.00/);
  assert.equal(calls.length, 3);
  const expanded = new URL(calls[2].url, base);
  assert.equal(expanded.pathname, '/rest/v1/sales_production_v3_ro');
  assert.equal(expanded.searchParams.get('property'), 'eq.GRÜN Uluwatu');
  assert.equal(expanded.searchParams.get('business_date'), 'eq.2026-12-22');
  rows = [];
  assert.match(await answer(), /Sales Production: data belum tersedia/);
  rows = [{ ...row, bookings: null, room_nights: null, revenue_booked_idr: null, last_loaded_at: null }];
  const missing = await answer();
  assert.match(missing, /Status: parsial/);
  assert.match(missing, /Booking: data belum tersedia/);
  assert.match(missing, /Waktu pemuatan terakhir: data belum tersedia/);
  rows = [{ ...row, property: 'Canggu' }];
  assert.match(await answer(), /Sales Production: data belum tersedia/);
  rows = [row, row];
  assert.match(await answer(), /Sales Production: data belum tersedia/);
  rows = [row];
  status = 403;
  assert.match(await answer(), /Sales Production: data belum tersedia/);
});
