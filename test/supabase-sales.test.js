import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { randomInt } from 'node:crypto';
import { once } from 'node:events';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import http from 'node:http';
import { tmpdir } from 'node:os';
import { resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';
import test from 'node:test';
import { displayReply } from '../src/report.js';

async function listen(server) {
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  return server.address().port;
}

async function coordinatorFixture(t, mock, dailyView, v3View) {
  const mockPort = await listen(mock);
  t.after(() => { mock.closeAllConnections(); return new Promise((done) => mock.close(done)); });
  const probe = http.createServer();
  const port = await listen(probe);
  await new Promise((done) => probe.close(done));
  assert.notEqual(port, 3101);

  const root = fileURLToPath(new URL('..', import.meta.url));
  const directory = await mkdtemp(resolve(tmpdir(), 'grun-supabase-ro-test-'));
  t.after(() => rm(directory, { recursive: true, force: true }));
  const pin = String(randomInt(1000, 10000));
  const binary = resolve(root, process.env.CARGO_TARGET_DIR || 'backend/target', 'debug',
    process.platform === 'win32' ? 'grun-ai-office.exe' : 'grun-ai-office');
  const child = spawn(binary, [], {
    cwd: directory,
    env: {
      PATH: process.env.PATH, PORT: String(port), ACCESS_CODE: pin, TASK_DATA_DIR: directory, RATE_PER_MINUTE: '60',
      GRUN_HERMES_FIXTURE: '1', GRUN_SUPABASE_RO_MOCK_URL: `http://127.0.0.1:${mockPort}`,
      GRUN_SUPABASE_RO_VIEW: dailyView,
      ...(v3View && { GRUN_SUPABASE_RO_V3_VIEW: v3View }),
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
  const ask = (content, auth = true) => fetch(base + '/api/chat', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', ...(auth ? { 'X-Access-Code': pin } : {}) },
    body: JSON.stringify({ agentId: 'coordinator', messages: [{ role: 'user', content }] }),
  });
  const answer = async (content) => {
    const response = await ask(content);
    assert.equal(response.status, 200);
    const events = (await response.text()).split('\n').filter((line) => line.startsWith('data: '))
      .map((line) => JSON.parse(line.slice(6)));
    assert.deepEqual(events.at(-1), { done: true });
    return events.map((event) => event.t ?? '').join('');
  };
  const panel = (property, period, auth = true) => fetch(`${base}/api/office/sales-production?${new URLSearchParams({ property, period })}`, { headers: auth ? { 'X-Access-Code': pin } : {} });
  return { base, ask, answer, panel };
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
  const { base, ask, answer } = await coordinatorFixture(t, mock, 'sales_production_daily_ro', 'sales_production_v3_ro');
  const prompt = 'Tampilkan Sales Production GRÜN Uluwatu pada 22 Desember 2026 WITA.';

  assert.equal((await ask(prompt, false)).status, 401);
  assert.equal(calls.length, 0);
  const output = await answer(prompt);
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

  assert.match(await answer('Tampilkan produksi Sales Canggu pada 2026-12-22.'), /data belum tersedia[\s\S]*Cakupan sumber live VHP via Supabase: GRÜN Uluwatu · 2026-12-22 WITA/);
  assert.match(await answer('Tampilkan Pick Up Report Uluwatu pada 2026-12-23.'), /data belum tersedia[\s\S]*GRÜN Uluwatu · 2026-12-22 WITA/);
  assert.match(await answer('Tampilkan Sales Production v3 Ubud 30 hari.'), /data belum tersedia[\s\S]*GRÜN Uluwatu · 2026-12-22 WITA/);
  assert.match(await answer('Bandingkan Sales Production Canggu kemarin dengan tahun lalu.'), /Sales Production · GRÜN Canggu[\s\S]*data belum tersedia/);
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
  assert.match(await answer(prompt), /Sales Production: data belum tersedia/);
  rows = [{ ...row, bookings: null, room_nights: null, revenue_booked_idr: null, last_loaded_at: null }];
  const missing = await answer(prompt);
  assert.match(missing, /Status: parsial/);
  assert.match(missing, /Booking: data belum tersedia/);
  assert.match(missing, /Waktu pemuatan terakhir: data belum tersedia/);
  rows = [{ ...row, property: 'Canggu' }];
  assert.match(await answer(prompt), /Sales Production: data belum tersedia/);
  rows = [row, row];
  assert.match(await answer(prompt), /Sales Production: data belum tersedia/);
  rows = [row];
  status = 403;
  assert.match(await answer(prompt), /Sales Production: data belum tersedia/);
});

test('Koordinator mengisolasi properti dan periode serta merekonsiliasi produksi dan kanal per tanggal', async (t) => {
  const contract = JSON.parse(await readFile(new URL('../contracts/sales-production-daily-v3.schema.json', import.meta.url)));
  const properties = contract.items.properties.property.enum;
  const makassar = new Intl.DateTimeFormat('sv-SE', { timeZone: 'Asia/Makassar', dateStyle: 'short' });
  const addDays = (date, n) => new Date(Date.parse(date + 'T00:00:00Z') + n * 86_400_000).toISOString().slice(0, 10);
  const now = new Date();
  const today = makassar.format(now);
  const yesterday = addDays(today, -1);
  const midnight = Date.parse(today + 'T00:00:00+08:00');
  const firstThisMonth = today.slice(0, 8) + '01';
  const lastPrevMonth = addDays(firstThisMonth, -1);
  const sinceMonday = (new Date(today).getUTCDay() + 6) % 7;
  // Jam WSL bisa mundur ±0,5 detik saat disinkronkan ke Windows; backend menolak pemuatan yang waktunya di masa depan.
  const loaded = new Date(Math.max(midnight, now.valueOf() - 5000)).toISOString();
  const reservationLine = (property, booking, line, channel, room_nights, idr, offset = 0, status = 'CONFIRMED') => ({
    property, booking, line, channel, room_nights, idr, status,
    date: makassar.format(new Date(midnight + offset)),
  });
  const duplicate = reservationLine(properties[0], 'A', '1', 'RSV BY WHATSAPP', 2, 300);
  const source = [
    duplicate, { ...duplicate },
    reservationLine(properties[0], 'A', '2', 'RSV BY WHATSAPP', 1, 200),
    reservationLine(properties[0], 'B', '1', 'OTA', 1, 400),
    reservationLine(properties[0], 'C', '1', 'OTA', 3, 700, -1),
    reservationLine(properties[0], 'D', '1', 'OTA', 20, 5000, 0, 'CANCEL RESERVATION'),
    { ...reservationLine(properties[0], 'E', '1', 'OTA', 30, 9000), complimentary: true },
    reservationLine(properties[1], 'A', '1', 'TRAVEL AGENT', 5, 1200),
  ];
  const aggregate = (property, business_date) => {
    const lines = new Map(source.filter((row) => row.property === property && row.date === business_date
      && row.status !== 'CANCEL RESERVATION' && !row.complimentary)
      .map((row) => [JSON.stringify([row.booking, row.line]), row]));
    const summarize = (rows) => ({
      bookings: new Set(rows.map((row) => row.booking)).size,
      room_nights: rows.reduce((total, row) => total + row.room_nights, 0),
      revenue_booked_idr: String(rows.reduce((total, row) => total + row.idr, 0)),
    });
    const rows = [...lines.values()];
    const channels = [...new Set(rows.map((row) => row.channel))].map((source_of_business) => ({
      source_of_business, ...summarize(rows.filter((row) => row.channel === source_of_business)),
    }));
    return {
      property, business_date, ...summarize(rows), is_complete: true, last_loaded_at: loaded,
      pick_up: { last_loaded_at: loaded, channels },
    };
  };

  const calls = [];
  let mutate = (rows) => rows;
  const mock = http.createServer((req, res) => {
    const url = new URL(req.url, 'http://127.0.0.1');
    const params = url.searchParams;
    const property = params.get('property')?.slice(3);
    const dates = params.getAll('business_date').map((value) => value.slice(value.indexOf('.') + 1));
    const [start, end = start] = dates;
    calls.push({ method: req.method, url, property, dates, authenticated: !!(req.headers.apikey || req.headers.authorization) });
    if (url.pathname !== '/rest/v1/' + contract.title || !properties.includes(property) || !start) {
      res.writeHead(400).end();
      return;
    }
    const rows = [];
    for (let date = start; date <= end && rows.length < 31; date = addDays(date, 1)) {
      if (property === properties[2] && date === today) continue;
      const row = aggregate(property, date);
      if (property === properties[2] && date === yesterday) row.is_complete = false;
      rows.push(row);
    }
    res.end(JSON.stringify(mutate(rows)));
  });
  const { answer, ask, panel } = await coordinatorFixture(t, mock, contract.title);
  const prompt = (property, period) => `Tampilkan Sales Production v3 ${property} ${period}.`;
  assert.equal((await ask(prompt('Uluwatu', 'hari ini'), false)).status, 401);
  assert.match(await answer(prompt('Uluwatu dan Canggu', 'hari ini')), /Pilih satu properti/);
  assert.match(await answer(prompt('Uluwatu', '7 hari dan 30 hari')), /Pilih satu properti/);
  assert.match(await answer('Bandingkan Sales Production Canggu hari ini dengan kemarin.'), /Pilih satu properti/);
  assert.match(await answer(prompt('Uluwatu', '2026-02-30')), /Tanggal Sales Production tidak valid/);
  assert.match(await answer(prompt('Uluwatu', addDays(today, 1))), /tanggal yang belum berjalan/);
  assert.equal(calls.length, 0);

  for (const [name, period, start, end] of [
    ['Uluwatu', 'hari ini', today, today],
    ['Uluwatu', 'kemarin', yesterday, yesterday],
    ['Uluwatu', '7 hari', addDays(today, -7), yesterday],
    ['Canggu', 'minggu lalu', addDays(today, -sinceMonday - 7), addDays(today, -sinceMonday - 1)],
    ['Ubud', 'bulan lalu', lastPrevMonth.slice(0, 8) + '01', lastPrevMonth],
    ['Uluwatu', '30 hari', addDays(today, -30), yesterday],
  ]) {
    const report = await answer(prompt(name, period));
    assert.equal(await answer(`Tampilkan Sales Production ${name} ${period} beserta funnel.`), report, 'kalimat formulir Reporting setara');
    assert.ok(report.includes(`Sales Production · GRÜN ${name} (sintetis)`));
    assert.ok(report.includes(`${start}–${end} WITA (Asia/Makassar)`));
    const call = calls.at(-1);
    assert.equal(call.property, 'GRÜN ' + name);
    assert.deepEqual(call.dates, start === end ? [start] : [start, end]);
    assert.deepEqual(call.url.searchParams.getAll('business_date'),
      start === end ? ['eq.' + start] : ['gte.' + start, 'lte.' + end]);
    assert.equal(call.url.searchParams.get('limit'), String((Date.parse(end) - Date.parse(start)) / 86_400_000 + 2));
    assert.deepEqual(call.url.searchParams.get('select').split(','), contract.items.required);
  }
  assert.ok(calls.every(({ method, authenticated }) => method === 'GET' && !authenticated));

  const day = await answer(prompt('Uluwatu', 'hari ini'));
  assert.ok(day.includes(`| ${today} | 2 | 4 | 900 | 225.00 |`));
  assert.match(day, /\| RSV BY WHATSAPP \| Direct \| 1 \| 3 \| 500 \|/);
  assert.match(day, /\| OTA \| OTA \| 1 \| 1 \| 400 \|/);
  assert.match(day, /\| Total \| \| 2 \| 4 \| 900 \|/);
  assert.doesNotMatch(day, /TRAVEL AGENT|1200/);
  // Periode bergulir berakhir kemarin, sesuai acuan, jadi booking hari ini tidak ikut.
  const week = await answer(prompt('Uluwatu', '7 hari'));
  assert.ok(week.includes(`| ${yesterday} | 1 | 3 | 700 | 233.33 |`) && !week.includes(`| ${today} |`));
  assert.match(week, /Total periode \(lengkap\): 1 booking · 3 room nights · revenue booked IDR 700 · ADR IDR 233\.33/);
  assert.match(week, /\| Kanal VHP \| Grup v3 \| Booking \|/);
  assert.equal(displayReply(week), week.replace('| Grup v3 |', '| Grup |'), 'hanya judul kolom yang berubah saat ditampilkan');
  const canggu = await answer(prompt('Canggu', 'hari ini'));
  assert.match(canggu, /\| TRAVEL AGENT \| B2B \| 1 \| 5 \| 1200 \|/);
  assert.doesNotMatch(canggu, /RSV BY WHATSAPP|\| OTA \|/);

  // Blok acuan pada beberapa tanggal: pembatalan, complimentary, dan duplikat tidak ikut dihitung.
  const blocks = await (await panel('Uluwatu', 'hari ini')).json();
  assert.deepEqual(blocks.totals, { bookings: 2, room_nights: 4, revenue_idr: 900, adr_idr: '225.00' });
  assert.deepEqual(blocks.channels.map((row) => [row.label, row.group, row.room_nights, row.share]), [['RSV BY WHATSAPP', 'Direct', 3, 55.6], ['OTA', 'OTA', 1, 44.4]]);
  assert.deepEqual(blocks.groups.map((row) => [row.label, row.room_nights, row.nights_share]), [['Direct', 3, 75], ['B2B', 0, 0], ['OTA', 1, 25]]);
  assert.deepEqual([blocks.days.length, blocks.days.at(-1), blocks.days.at(-2)], [14, { date: today, room_nights: 4 }, { date: yesterday, room_nights: 3 }]);
  assert.deepEqual([blocks.day_average, blocks.fill[0].need, blocks.fill[0].percent, blocks.status], [0.5, null, null, 'parsial']);
  // Properti lain dibaca terpisah. Canggu punya angkanya sendiri dan Ubud hari ini belum tersedia.
  assert.deepEqual(blocks.fill.map((row) => row.sold), [4, 5, null]);
  assert.deepEqual(blocks.matrix.map((column) => column.cells?.map((cell) => [cell.label, cell.adr_idr, cell.per_day, cell.thin]) ?? null), [
    [['OTA', '400.00', 1, false], ['RSV BY WHATSAPP', '166.67', 3, false], ['Semua kanal', '225.00', 4, false]],
    [['TRAVEL AGENT', '240.00', 5, false], ['Semua kanal', '240.00', 5, false]], null]);
  // Hari berjalan dibanding kemarin saja. Pekan penuh juga dibanding 52 minggu sebelumnya.
  assert.deepEqual(blocks.comparisons.map((row) => [row.label, row.start, row.room_nights, row.revenue, row.adr]), [['Periode sebelumnya', yesterday, 33, 29, -4]]);
  const seven = await (await panel('Uluwatu', '7 hari')).json();
  assert.deepEqual(seven.comparisons.map((row) => [row.start, row.end]),
    [[addDays(today, -14), addDays(today, -8)], [addDays(today, -371), addDays(yesterday, -364)]]);
  const [lastYear, lastMonth, month] = seven.by_channel.periods;
  assert.deepEqual(month, [yesterday.slice(0, 8) + '01', yesterday]);
  assert.ok(lastMonth[0].endsWith('-01') && lastYear[0].endsWith(yesterday.slice(4, 8) + '01'));
  assert.deepEqual(seven.by_channel.rows.map((row) => [row.label, row.total, row.room_nights[2]]), [['OTA', false, 3], ['Total OTA', true, 3], ['Total', true, 3]]);
  assert.ok(!seven.gaps.some((gap) => /MoM|tahun lalu/.test(gap.block)));
  const sample = await readFile(new URL('./fixtures/sales-production-report.json', import.meta.url), 'utf8').then(JSON.parse);
  for (const pick of [(r) => r.comparisons[0], (r) => r.by_channel, (r) => r.by_channel.rows[0], (r) => r.matrix[0].cells[0]]) {
    assert.deepEqual(Object.keys(pick(sample)).sort(), Object.keys(pick(seven)).sort(), 'fixture tampilan mengikuti respons Rust');
  }
  assert.match(await answer('Tampilkan Sales Production lengkap Uluwatu hari ini.'), /\| GRÜN Uluwatu \| 4 \| belum terverifikasi \| — \|[\s\S]*\| Total \| \| 2 \| 4 \| 900 \| 225\.00 \|/);
  assert.match(await answer('Tampilkan Sales by Channels Uluwatu.'), /MoM\)[\s\S]*\| Total OTA \| 3 \| 700 \|/);

  const zero = await answer(prompt('Canggu', 'kemarin'));
  assert.match(zero, /0 \| 0 \| 0 \| data belum tersedia .*nol terkonfirmasi/);
  assert.match(zero, /\| Total \| \| 0 \| 0 \| 0 \|/);
  for (const period of ['hari ini', 'kemarin', '7 hari']) {
    const missing = await answer(prompt('Ubud', period));
    assert.match(missing, /Total periode: data belum tersedia/);
    assert.doesNotMatch(missing, /\| Total \|/);
  }

  for (const mutateScope of [
    ([row]) => [{ ...row, property: properties[1] }],
    ([row]) => [{ ...row, business_date: yesterday }],
    ([row]) => [row, row],
  ]) {
    mutate = mutateScope;
    const mismatch = await answer(prompt('Uluwatu', 'hari ini'));
    assert.match(mismatch, /Sales Production: data belum tersedia/);
    assert.doesNotMatch(mismatch, /RSV BY WHATSAPP|Total periode/);
  }
  for (const alterPickUp of [
    (pickUp) => ({ ...pickUp, last_loaded_at: new Date(now.valueOf() - 1000).toISOString() }),
    (pickUp) => ({ ...pickUp, channels: pickUp.channels.map((row) => ({ ...row, bookings: row.bookings + 1 })) }),
    (pickUp) => ({ ...pickUp, channels: [...pickUp.channels, pickUp.channels[0]] }),
    () => null,
  ]) {
    mutate = ([row]) => [{ ...row, pick_up: alterPickUp(row.pick_up) }];
    const mismatch = await answer(prompt('Uluwatu', 'hari ini'));
    assert.match(mismatch, /Total periode \(parsial\): 2 booking/);
    assert.match(mismatch, /Pick Up Report\s+data belum tersedia/);
    assert.doesNotMatch(mismatch, /RSV BY WHATSAPP|\| Total \|/);
  }
});

test('Pick Up Report pilot mempertahankan label VHP dan memeriksa total serta pemuatan harian', async (t) => {
  const property = 'GRÜN Uluwatu';
  const date = '2026-12-22';
  const dailyView = 'ai_office_sales_uluwatu_pilot';
  const pickUpView = 'ai_office_sales_uluwatu_pickup_pilot';
  const daily = { property, business_date: date, bookings: 5, room_nights: 17,
    revenue_booked_idr: '2510000.00', last_loaded_at: '2026-12-22T01:00:00Z' };
  const channels = [
    { source_of_business: 'WhAtSaPp', bookings: 1, room_nights: 2, revenue_booked_idr: '350000.00' },
    { source_of_business: 'Travel Agent', bookings: 1, room_nights: 3, revenue_booked_idr: '420000.00' },
    { source_of_business: 'Agoda', bookings: 1, room_nights: 4, revenue_booked_idr: '640000.00' },
    { source_of_business: 'Kanal | fixture', bookings: 1, room_nights: 5, revenue_booked_idr: '700000.00' },
    { source_of_business: null, bookings: 1, room_nights: 3, revenue_booked_idr: '400000.00' },
  ];
  const pickup = { source: 'VHP fixture', period_start: date, period_end: date,
    updated_at: '2026-12-22T09:00:00+08:00', is_complete: false, data: channels };
  const calls = [];
  const mock = http.createServer((req, res) => {
    const url = new URL(req.url, 'http://127.0.0.1');
    calls.push({ url, method: req.method, credentials: req.headers.authorization || req.headers.apikey });
    const value = url.pathname === `/rest/v1/${dailyView}` ? daily :
      { property, business_date: date, pick_up_pilot: pickup };
    res.end(JSON.stringify([value]));
  });
  const { ask, answer, panel } = await coordinatorFixture(t, mock, dailyView, pickUpView);
  const prompt = 'Tampilkan Pick Up Report per kanal GRÜN Uluwatu pada 22 Desember 2026 WITA.';
  assert.equal((await ask(prompt, false)).status, 401);
  assert.equal(calls.length, 0);
  for (const period of [
    '20 sampai 22 Desember 2026 WITA',
    '20–22 Desember 2026 WITA',
    '22 Desember 2026 sampai 24 Desember WITA',
    '20 Desember 2026 sampai 22 Desember 2026 WITA',
    '2026-12-22/24 WITA',
    'mulai 22 Desember 2026 WITA',
    '22 Desember 2026 WITA dan kemarin',
  ]) {
    const response = await answer(`Tampilkan Pick Up Report Uluwatu ${period}.`);
    assert.equal(calls.length, 0, period);
    assert.match(response, /data belum tersedia/, period);
    assert.doesNotMatch(response, /\| Kanal VHP \||Revenue booked: IDR/, period);
  }
  const combined = await answer('Tampilkan Sales Production v3 Uluwatu 20 sampai 22 Desember 2026 WITA.');
  assert.equal(calls.length, 0);
  assert.match(combined, /data belum tersedia/);
  const report = await answer(prompt);
  assert.match(report, /Status: parsial \(kelengkapan belum terverifikasi\)/);
  assert.match(report, /\| WhAtSaPp \| Direct \| 1 \| 2 \| 350000 \|/);
  assert.match(report, /\| Travel Agent \| B2B \|/);
  assert.match(report, /\| Agoda \| OTA \|/);
  assert.ok(report.includes('| Kanal \\| fixture | Belum terpetakan |'));
  assert.match(report, /\| Belum tercatat \| Belum terpetakan \|/);
  assert.match(report, /\| Total \| \| 5 \| 17 \| 2510000 \|/);
  assert.match(report, /Total cocok dengan view harian pada pemuatan yang sama/);
  assert.doesNotMatch(report, /Pickup OTB|Revenue USD/);
  assert.equal(calls.length, 2);
  assert.ok(calls.every(({ method, credentials }) => method === 'GET' && credentials === undefined));
  assert.equal(calls[0].url.searchParams.get('booking_date'), `eq.${date}`);
  assert.equal(calls[1].url.pathname, `/rest/v1/${pickUpView}`);
  assert.deepEqual(Object.fromEntries(calls[1].url.searchParams), {
    select: 'property,business_date,pick_up_pilot', property: `eq.${property}`,
    business_date: `eq.${date}`, limit: '2',
  });

  // Blok Sales Production: panel dan chat memakai angka yang sama, dan cakupan lain tidak memicu kueri.
  const complete = 'Tampilkan Sales Production lengkap Uluwatu 22 Desember 2026.';
  assert.equal((await panel('Uluwatu', date, false)).status, 401);
  const before = calls.length;
  for (const [name, period] of [['Uluwatu', 'kemarin'], ['Uluwatu', '7 hari'], ['Canggu', date], ['Uluwatu', '23 Desember 2026']]) {
    const outside = await (await panel(name, period)).json();
    assert.deepEqual([outside.totals, outside.channels, outside.status], [null, null, 'belum tersedia'], `${name} ${period}`);
    assert.match(outside.coverage, /GRÜN Uluwatu · 2026-12-22 WITA/);
    assert.match(await answer(`Tampilkan Sales Production lengkap ${name} ${period}.`), /Produksi: data belum tersedia/);
  }
  assert.equal((await panel('Uluwatu', '20 sampai 22 Desember 2026')).status, 400);
  assert.match(await answer('Tampilkan Sales Production lengkap Uluwatu 20 sampai 22 Desember 2026.'), /data belum tersedia/);
  assert.match(await answer('Tampilkan on the books dan hour by hour Uluwatu.'), /### On the books\n\ndata belum tersedia[\s\S]*### Today, hour by hour\n\ndata belum tersedia/);
  assert.equal(calls.length, before);

  const blocks = await (await panel('Uluwatu', date)).json();
  const sample = JSON.parse(await readFile(new URL('./fixtures/sales-production-report.json', import.meta.url)));
  for (const pick of [(r) => r, (r) => r.totals, (r) => r.channels[0], (r) => r.fill[0], (r) => r.groups[0], (r) => r.matrix[0], (r) => r.days[0], (r) => r.gaps[0]]) {
    assert.deepEqual(Object.keys(pick(sample)).sort(), Object.keys(pick(blocks)).sort(), 'fixture tampilan mengikuti respons Rust');
  }
  assert.deepEqual(blocks.totals, { bookings: 5, room_nights: 17, revenue_idr: 2510000, adr_idr: '147647.06' });
  const chat = await answer(complete);
  assert.ok(chat.includes(`pemuatan ${blocks.loaded_at} · status ${blocks.status}`));
  assert.ok(chat.includes(`- Booking: 5\n- Room nights: 17\n- Revenue booked: IDR 2510000\n- ADR: IDR 147647.06`));
  for (const row of blocks.channels) {
    assert.ok(chat.includes(`| ${row.label.replace('|', '\\|')} | ${row.group} | ${row.bookings} | ${row.room_nights} | ${row.revenue_idr} | ${row.adr_idr} | ${row.share}% |`), row.label);
  }
  // Kapasitas resmi belum ada: room nights aktual tampil, target dan capaian tidak.
  assert.deepEqual(blocks.fill.map((row) => [row.rooms, row.need, row.percent]), [[null, null, null], [null, null, null], [null, null, null]]);
  assert.match(blocks.capacity_note, /belum terverifikasi/);
  // Pilot: properti dan tanggal pembanding di luar izin tetap kosong, tanpa kueri tambahan.
  assert.deepEqual([blocks.comparisons, blocks.by_channel, blocks.matrix.map((column) => Boolean(column.cells))], [[], null, [true, false, false]]);
  assert.equal(calls.length, before + 4, 'dua kueri untuk panel dan dua untuk chat');
  assert.ok(chat.includes(`| GRÜN Uluwatu | ${blocks.fill[0].sold} | belum terverifikasi | — |`));
  assert.ok(chat.includes(`| ${date} | ${blocks.days.at(-1).room_nights} |`));

  pickup.data = channels.map((row, index) => ({
    ...row, source_of_business: ['RSV BY WHATSAPP', 'TRAVEL AGENT', 'OTA'][index] ?? row.source_of_business,
  }));
  const vhpLabels = await answer(prompt);
  assert.match(vhpLabels, /\| RSV BY WHATSAPP \| Direct \| 1 \| 2 \| 350000 \|/);
  assert.match(vhpLabels, /\| TRAVEL AGENT \| B2B \| 1 \| 3 \| 420000 \|/);
  assert.match(vhpLabels, /\| OTA \| OTA \| 1 \| 4 \| 640000 \|/);
  pickup.data = channels;

  daily.revenue_booked_idr = '2510001.00';
  assert.match(await answer(prompt), /total atau pemuatan belum cocok/);
  daily.revenue_booked_idr = '2510000.00';
  pickup.updated_at = '2026-12-22T09:01:00+08:00';
  const wrongLoad = await answer(prompt);
  assert.match(wrongLoad, /total atau pemuatan belum cocok/);
  assert.doesNotMatch(wrongLoad, /\| WhAtSaPp \|/);
});
