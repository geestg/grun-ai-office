import assert from 'node:assert/strict';
import test from 'node:test';
import { createArchive } from '../src/conversations.js';
import { createSeen, toPop } from '../src/notifications.js';
import { adopt, carried, requestText } from '../src/ask.js';
import { pageHash, placeOf, readHash } from '../src/functions.js';
import { dateLabel } from '../src/report.js';
import { arrange, moves } from '../src/desk.js';
import { filterOf, groupsOf, kindsOf, pageOf, witaDay } from '../src/archive.js';
import { between, measure, reels } from '../src/motion.js';
import { dataDate, meaningful, shortDate } from '../src/reports.js';
import { leads, ranked } from '../src/briefing.js';
import { streamChat } from '../src/chat.js';
import { startOffice } from './support/office.js';

function storage(limit = Infinity) {
  const data = new Map();
  return { getItem: (key) => data.get(key) ?? null, setItem(key, value) { if (value.length > limit) throw new Error('QuotaExceededError'); data.set(key, value); } };
}
const talk = (content) => [{ role: 'user', content }, { role: 'assistant', content: 'Jawaban.' }];

test('Percakapan baru menyimpan yang lama, dan membukanya kembali memindahkannya dari arsip', () => {
  const archive = createArchive(storage());
  assert.equal(archive.save([]), null);
  assert.equal(archive.save([{ role: 'assistant', content: 'Briefing.', briefing: '2026-12-30.1' }]), null, 'briefing saja bukan percakapan');
  const first = archive.save(talk('Pick Up Uluwatu'), 'tugas-1');
  const second = archive.save(talk('Harga tampil '.repeat(20)));
  assert.deepEqual(archive.list().map((item) => item.id), [second, first]);
  assert.ok(archive.list()[0].title.length <= 64);
  const opened = archive.take(first);
  assert.deepEqual([opened.messages, opened.taskId], [talk('Pick Up Uluwatu'), 'tugas-1']);
  assert.deepEqual(archive.list().map((item) => item.id), [second]);
  assert.equal(archive.take(first), null);
  archive.remove(second);
  assert.deepEqual(archive.list(), []);
});

test('Ruang simpan penuh melepas percakapan terlama, bukan yang baru disimpan', () => {
  const archive = createArchive(storage(700));
  for (const name of ['satu', 'dua', 'tiga', 'empat', 'lima']) archive.save(talk(name));
  const kept = archive.list().map((item) => item.title);
  assert.equal(kept[0], 'lima');
  assert.ok(kept.length >= 2 && kept.length < 5, kept.join());
  const many = createArchive(storage());
  for (let at = 0; at < 35; at += 1) many.save(talk(`percakapan ${at}`));
  assert.deepEqual([many.list().length, many.list()[0].title], [30, 'percakapan 34']);
});

test('Halaman Koordinator: laporan terbaru, hasil terakhir setiap fungsi bisnis, dan fungsi tanpa hasil', () => {
  const entry = (id, agent, kind, created_at, scheduled = true) => ({ id, agent, kind, created_at, scheduled });
  const reports = [
    entry('7', 'coordinator', 'morning-board', '2026-12-30T05:13:00Z'), entry('7.rate-parity', 'rate-parity', 'prices', '2026-12-30T05:13:00Z'),
    entry('khusus', 'reporting-desk', 'sales-production', '2026-12-30T04:00:00Z', false), entry('6', 'coordinator', 'morning-board', '2026-12-30T03:00:00Z'),
    entry('6.revenue-yield', 'revenue-yield', 'pick-up', '2026-12-30T03:00:00Z'), entry('6.social-media', 'social-media', 'linkedin', '2026-12-30T03:00:00Z'),
  ];
  const agents = [{ agent: 'google-ads', reason: 'Belum dibaca.' }, { agent: 'meta-ads', reason: 'Belum dihubungkan.' }];
  const found = arrange({ reports, agents, functions: [{ id: 'repeat-guest', reason: 'Menunggu persetujuan.' }] });
  assert.equal(found.latest.id, '7.rate-parity', 'Morning Board punya tempat sendiri');
  // Pick Up dan Sales Production satu fungsi; LinkedIn berada di Social Media.
  assert.deepEqual(found.results.map(({ fn, entry: { id } }) => [fn.id, id]), [['sales-pick-up', 'khusus'], ['pricing-yielding', '7.rate-parity'], ['social-media', '6.social-media']]);
  const reasons = Object.fromEntries(found.waiting.map(({ fn, reason }) => [fn.id, reason]));
  assert.equal(reasons['repeat-guest'], 'Menunggu persetujuan.');
  assert.match(reasons['paid-media'], /Belum dibaca.*Belum dihubungkan/s);
  assert.equal(arrange({ reports: [], agents: [] }).latest, null);
});

test('Percakapan lama setiap agen pindah ke riwayat Koordinator tanpa hilang', () => {
  const archive = createArchive(storage());
  const kept = new Map([['social-media', talk('Tayangan pekan ini')], ['coordinator', talk('Pick Up')]]);
  const histories = { getHistory: (id) => kept.get(id) || [], clearHistory: (id) => kept.delete(id) };
  adopt(archive, histories);
  adopt(archive, histories);
  assert.deepEqual(archive.list().map(({ title }) => title), ['Tayangan pekan ini']);
  assert.deepEqual([...kept.keys()], ['coordinator']);
});

test('Popup hanya sekali per kejadian, yang terpenting dulu, tanpa mengulang balon briefing', () => {
  const notice = (id, priority) => ({ id, priority });
  const all = [notice('laporan:1', 'rendah'), notice('briefing:2026-12-30.1', 'tinggi'), notice('temuan:b2b:a', 'sedang'), notice('sumber-gagal:1', 'tinggi')];
  const seen = createSeen(storage());
  assert.deepEqual(toPop(all, seen.read()).map(({ id }) => id), ['sumber-gagal:1', 'temuan:b2b:a', 'laporan:1']);
  seen.add('popped', ['sumber-gagal:1', 'temuan:b2b:a']);
  seen.add('read', ['laporan:1', 'laporan:1']);
  assert.deepEqual(toPop(all, seen.read()), []);
  assert.deepEqual(seen.read(), { read: ['laporan:1'], popped: ['sumber-gagal:1', 'temuan:b2b:a'] });
  assert.deepEqual(toPop([...all, notice('sumber-gagal:2', 'tinggi')], seen.read()).map(({ id }) => id), ['sumber-gagal:2']);
});

test('Arsip: kelompok menurut jenis, properti, dan periode memuat setiap versi sekali, lima entri per halaman', () => {
  const entry = (id, kind, period, property = 'GRÜN Uluwatu') => ({ id, kind, property, period, created_at: '2026-12-29T15:00:00Z' });
  const entries = [...Array.from({ length: 7 }, (_, at) => entry(`p${at}`, 'pick-up', '22 Desember 2026')), entry('q', 'pick-up', '21 Desember 2026'), entry('r', 'pick-up', '22 Desember 2026', 'GRÜN Canggu'), entry('s', 'prices', '22 Desember 2026')];
  const groups = groupsOf(entries);
  assert.deepEqual(groups.map(({ versions }) => versions.length), [7, 1, 1, 1]);
  assert.deepEqual(groups.flatMap(({ versions }) => versions), entries, 'tidak ada versi yang hilang atau berulang');
  assert.deepEqual(kindsOf(entries).map(({ kind, properties, total }) => [kind, properties.length, total]), [['pick-up', 2, 9], ['prices', 1, 1]]);
  const pages = [0, 1].map((page) => pageOf(groups[0].versions, page));
  assert.deepEqual(pages.map(({ rows, start, end, total }) => [rows.length, start, end, total]), [[5, 1, 5, 7], [2, 6, 7, 7]]);
  assert.deepEqual(pages.flatMap(({ rows }) => rows), groups[0].versions);
  // Halaman yang sudah tidak ada, misalnya setelah disaring, jatuh ke halaman terakhir.
  assert.deepEqual([pageOf(groups, 9).page, pageOf([], 3)], [0, { rows: [], page: 0, pages: 1, start: 0, end: 0, total: 0 }]);
  assert.deepEqual(groupsOf([]), []);
});

test('Arsip: pencarian, jenis, dan rentang tanggal terbit WITA', () => {
  const entry = (id, kind, created_at, more = {}) => ({ id, kind, property: 'GRÜN Uluwatu', period: '22 Desember 2026', created_at, title: '', source: '', finding: null, ...more });
  // 16.30 UTC sudah tanggal berikutnya di WITA.
  const entries = [entry('a', 'pick-up', '2026-12-30T16:30:00Z'), entry('b', 'prices', '2026-12-30T15:00:00Z', { source: 'Google Hotels' }), entry('c', 'pick-up', '2026-12-29T03:00:00Z', { property: 'GRÜN Canggu', finding: 'Direct membawa 11 malam.' })];
  assert.equal(witaDay(entries[0].created_at), '2026-12-31');
  const ids = (filter) => filterOf(entries, filter).map(({ id }) => id).join('');
  assert.equal(ids({}), 'abc');
  assert.deepEqual([ids({ query: 'grun canggu' }), ids({ query: ' HOTELS  uluwatu ' }), ids({ query: 'direct 11' }), ids({ query: 'ubud' })], ['c', 'b', 'c', '']);
  assert.deepEqual([ids({ kind: 'pick-up' }), ids({ from: '2026-12-31' }), ids({ to: '2026-12-30' }), ids({ from: '2026-12-30', to: '2026-12-30' }), ids({ kind: 'pick-up', to: '2026-12-30', query: 'canggu' })], ['ac', 'a', 'bc', 'b', 'c']);
});

test('Morning Board per fungsi bisnis: LinkedIn di dalam Social Media, briefing resmi memimpin angka terkini', () => {
  const item = (topic, weight, more = {}) => ({ topic, weight, title: topic, source: '', ...more });
  const topics = (items, direct = null) => ranked({ items, direct }).map(({ fn }) => fn.id).join();
  assert.equal(topics([item('sosial', 60), item('penjualan', 90), item('b2b', 70)]), 'sales-pick-up,b2b-mail,social-media');
  assert.equal(topics([item('penjualan', 90), item('sosial', 0)]), 'sales-pick-up', 'yang bukan prioritas tidak mengisi tempat kosong');
  assert.equal(topics([item('sosial', 0)]), 'social-media');
  assert.equal(topics([]), '');
  // Yielding dan harga inap satu fungsi, jadi tidak menjadi dua baris.
  const [pricing] = ranked({ items: [item('inap', 60), item('yielding', 80)], direct: null });
  assert.deepEqual([pricing.fn.id, pricing.lead.topic, pricing.others.map(({ topic }) => topic)], ['pricing-yielding', 'yielding', ['inap']]);
  // Angka VHP langsung menyusul di bawah temuan resmi dan tidak menggantikannya.
  const [sales] = ranked({ items: [item('penjualan', 10)], direct: item('langsung', 99) });
  assert.deepEqual([sales.lead.topic, sales.live.topic], ['penjualan', 'langsung']);
  const place = placeOf(item('sosial', 60, { title: 'LinkedIn organik', headline: 'Stilt Studios: 75 tayangan.', lead: { value: '75', unit: 'tayangan Stilt Studios' } }));
  assert.deepEqual([place.fn.name, place.scope, place.unit], ['Social Media', 'LinkedIn · Stilt Studios', 'tayangan']);
});

test('Konteks pertanyaan mengikuti laporan aktif, dapat dilepas, dan tidak menyela tugas yang berjalan', () => {
  const social = { key: 'fungsi:social-media?brand=stilt-studios', module: 'social-media', query: 'platform=linkedin&brand=stilt-studios&periode=30', label: 'Social Media · LinkedIn · Stilt Studios · 30 hari' };
  const stored = { key: 'laporan:2026-12-31.2.revenue-yield', report: '2026-12-31.2.revenue-yield', label: 'Pick Up · versi 2026-12-31.2' };
  assert.deepEqual(carried({ subject: social }), { context: { module: 'social-media', query: social.query }, about: social.label });
  assert.deepEqual(carried({ subject: stored, dropped: social.key }), { context: { report: stored.report }, about: stored.label }, 'melepas satu laporan tidak melepas laporan berikutnya');
  assert.deepEqual(carried({ subject: stored, dropped: stored.key }), {});
  assert.deepEqual(carried({ subject: stored, pending: 'tugas-1' }), { taskId: 'tugas-1' });
  assert.deepEqual(carried({ subject: null }), {});
});

test('Tanggal bisnis ditulis lengkap', () => assert.equal(dateLabel('2026-12-21'), 'Senin, 21 Desember 2026'));

test('Angka hanya bergerak bila metrik, properti, periode, dan satuannya sama', () => {
  const entry = (values, scope = {}) => ({ property: 'GRÜN Uluwatu', period: '22 Desember 2026', synthetic: false, kpis: Object.entries(values).map(([label, value]) => ({ label, value })), ...scope });
  const before = entry({ Booking: '12', 'Room nights': '31', 'Revenue booked': 'Rp120.840.255', ADR: 'Rp3.554.125', Kanal: '4' });
  const after = { Booking: '12', 'Room nights': '34', 'Revenue booked': 'Rp121.000.000', ADR: '3.558.824', Kanal: '5' };
  assert.deepEqual([...moves(before, entry(after))], [['Room nights', '31'], ['Revenue booked', 'Rp120.840.255']], 'nilai sama, satuan lain, dan metrik lain diam');
  for (const scope of [{ property: 'GRÜN Canggu' }, { period: '23 Desember 2026' }, { synthetic: true }]) assert.equal(moves(before, entry(after, scope)).size, 0, JSON.stringify(scope));
  assert.deepEqual([moves(null, before).size, moves(before, before).size, moves(before, entry({ Booking: null })).size], [0, 0, 0]);
  for (const text of ['Rp120.840.255', '31', '1.164', '3,5', '67,4%', '−6%', '0']) assert.ok(Number.isFinite(measure(text).value), text);
  for (const text of ['belum tersedia', '12 dari 30', '', null]) assert.equal(measure(text), null);
});

test('Digit bergulir dari nilai lama ke nilai baru, dan yang sama diam', () => {
  const show = (before, after) => reels(before, after)?.map(({ char, steps }) => (steps ? `[${steps.join('')}]` : char)).join('');
  assert.equal(show('31', '34'), '3[1234]');
  assert.equal(show('34', '31'), '3[1234]', 'turun memakai kolom yang sama ke arah sebaliknya');
  assert.equal(reels('34', '31')[1].up, false);
  assert.equal(show('98', '102'), '[1][90][89012]');
  assert.equal(show('Rp120.840.255', 'Rp120.840.260'), 'Rp120.840.2[56][567890]');
  assert.deepEqual([reels('31', '31'), reels('31', 'Rp31'), reels('3,5', '31'), reels('belum tersedia', '31')], [null, null, null, null]);
  for (const [before, after] of [['31', '34'], ['98', '102'], ['102', '98'], ['Rp9.900', 'Rp12.000'], ['67,4%', '61,8%']]) {
    const columns = reels(before, after);
    assert.equal(columns.map(({ char }) => char).join(''), after, `${before} ke ${after}`);
    for (const { char, steps, up } of columns) if (steps) assert.equal(up ? steps.at(-1) : steps[0], char, `${before} ke ${after} berhenti di digit yang benar`);
  }
});

test('Angka Morning Board hanya bergerak untuk temuan dengan cakupan yang sama', () => {
  const board = (value, scope = {}) => ({ synthetic: false, items: [{ topic: 'penjualan', property: 'GRÜN Uluwatu', basis: 'tanggal booking', period_start: '2026-12-22', period_end: '2026-12-22', lead: { value, unit: 'room nights' }, ...scope }] });
  assert.deepEqual(leads(board('31'), board('34')), [['penjualan', '31']]);
  assert.deepEqual([leads(null, board('34')), leads(board('31'), board('31')), leads(board('31'), { ...board('34'), synthetic: true })], [[], [], []]);
  for (const scope of [{ property: 'GRÜN Canggu' }, { period_end: '2026-12-23' }, { basis: 'tanggal inap' }, { lead: { value: '34', unit: 'booking' } }, { lead: null }]) assert.deepEqual(leads(board('31'), board('34', scope)), [], JSON.stringify(scope));
  // Pick Up dari VHP langsung ikut bergerak, dan munculnya pertama kali bukan perubahan.
  const beside = (value) => ({ ...board('31'), direct: { ...board(value).items[0], topic: 'langsung' } });
  assert.deepEqual([leads(beside('4'), beside('7')), leads(board('31'), beside('7')), leads(beside('4'), board('31'))], [[['langsung', '4']], [], []]);
});

test('Koneksi yang diam tanpa pernah ditutup berakhir sebagai galat, dan tanda hidup menjaganya', async (t) => {
  const real = globalThis.fetch;
  t.after(() => { globalThis.fetch = real; });
  const encode = (text) => new TextEncoder().encode(text);
  let canceled = false;
  globalThis.fetch = async () => new Response(new ReadableStream({ start(c) { c.enqueue(encode('data: {"t":"Mulai"}\n\n')); }, cancel() { canceled = true; } }));
  await assert.rejects(streamChat('coordinator', [], { onText() {}, silentMs: 80 }), /Respons terputus/);
  assert.equal(canceled, true, 'pembacanya ikut ditutup');
  globalThis.fetch = async () => new Response(new ReadableStream({ async start(c) {
    for (let at = 0; at < 6; at += 1) { await new Promise((go) => setTimeout(go, 60)); c.enqueue(encode(':\n\n')); }
    c.enqueue(encode('data: {"t":"Selesai"}\n\ndata: {"done":true}\n\n')); c.close(); } }));
  assert.equal(await streamChat('coordinator', [], { onText() {}, silentMs: 200 }), 'Selesai');
});

test('Temuan penting melewati kalimat yang hanya menyalin KPI', () => {
  const kpis = [{ label: 'Booking', value: '14' }, { label: 'Room nights', value: '34' }, { label: 'Revenue booked', value: 'Rp120.840.255' }, { label: 'ADR', value: null }];
  assert.deepEqual(meaningful(['34 room nights dari 14 booking, revenue booked Rp120.840.255.', 'Kanal terbesar OTA: revenue Rp81.446.255, 67,4% dari total.', 'Pick Up 22 Desember 2026: 34 room nights. Direct membawa 11 malam.', 'Data tahun lalu belum tersedia.'], kpis),
    ['Kanal terbesar OTA: revenue Rp81.446.255, 67,4% dari total.', 'Direct membawa 11 malam.', 'Data tahun lalu belum tersedia.']);
});

test('Hasil per fungsi memakai laporan yang ringkasannya dipilih backend, dan hasil tanpa berkas membawa kepalanya sendiri', () => {
  const entry = (id, kind) => ({ id, kind, agent: 'revenue-yield' });
  const reports = [entry('baru', 'pick-up'), entry('lama', 'pick-up')];
  const brief = { report: 'lama', kpi: { label: 'Room nights', value: '34' }, chart: {} };
  const found = arrange({ reports, agents: [], functions: [{ id: 'sales-pick-up', brief }, { id: 'operations', brief: { ...brief, report: undefined, entry: { id: 'operations', status: 'parsial' } } }, { id: 'b2b-mail', reason: 'Menunggu.' }] });
  assert.equal(found.latest.id, 'baru');
  assert.deepEqual(found.results.map(({ fn, entry: { id, module }, brief: { kpi } }) => [fn.id, id, module, kpi.value]), [['sales-pick-up', 'lama', undefined, '34'], ['operations', 'operations', 'operations', '34']]);
  assert.equal(found.waiting.find(({ fn }) => fn.id === 'b2b-mail').reason, 'Menunggu.');
  // Laporan yang sudah keluar dari daftar diganti hasil terakhir fungsinya.
  assert.equal(arrange({ reports, agents: [], functions: [{ id: 'sales-pick-up', brief: { ...brief, report: 'hilang' } }] }).results[0].entry.id, 'baru');
});

test('Isi area laporan utama punya alamat sendiri, hanya untuk fungsi dan versi yang dikenal', () => {
  for (const id of ['social-media', '2026-12-30.1.revenue-yield', '0b7f1f0e-7c1c-4d0e-9d6a-6a7f5d3b2c1a']) assert.deepEqual(readHash(pageHash('pilihan', id)), { view: 'pilihan', id, query: '' });
  for (const id of ['tidak-ada', '../rahasia', '']) assert.notEqual(readHash(`#ruang-koordinator/pilihan/${id}`)?.view, 'pilihan', id);
});

test('Garis grafik bergerak dari nilai lama ke nilai baru dan berhenti tepat di sana', () => {
  assert.equal(between('M10 80L20 -4.5', 'M10 40L20 10.5', 0.5), 'M10.000 60.000L20.000 3.000');
  assert.equal(between('M10 80L20 -4.5', 'M10 40L20 10.5', 1), 'M10.000 40.000L20.000 10.500');
});

test('Tanggal data ringkas, juga untuk rentang lintas bulan dan tahun', () => {
  for (const [period, text] of [['22 Desember 2026 · tanggal booking WITA', '22 Desember 2026'], ['23 Desember 2026 sampai 29 Desember 2026 · tanggal UTC', '23–29 Desember 2026'],
    ['28 November 2026 sampai 4 Desember 2026', '28 November–4 Desember 2026'], ['28 Desember 2026 sampai 3 Januari 2027', '28 Desember 2026–3 Januari 2027'], ['', '']]) assert.equal(dataDate(period), text);
  // Di daftar sempit tahunnya hanya disebut bila tanggalnya dapat tertukar, termasuk sesudah pergantian tahun.
  const now = Date.UTC(2027, 0, 1);
  for (const [period, text] of [['25 Desember 2026 sampai 31 Desember 2026 · tanggal booking WITA', '25–31 Des'], ['28 Desember 2026 sampai 3 Januari 2027', '28 Des–3 Jan'], ['1 Mei 2026', '1 Mei'.concat(' 2026')], ['21 Agustus 2026', '21 Agu'], ['', '']]) assert.equal(shortDate(period, now), text);
});

test('Setiap pilihan formulir laporan dipahami backend tanpa pertanyaan tambahan', async (t) => {
  const app = await startOffice();
  t.after(app.stop);
  const base = { property: 'Canggu', period: 'kemarin', start: '', end: '', format: '' };
  const dated = { period: 'tanggal', start: '2026-12-01', end: '2026-12-07' };
  for (const [choice, kind, formats] of [
    [{ kind: 'Sales Production', period: '7 hari' }, 'sales-production', ['pdf', 'html']],
    [{ kind: 'Pick Up', ...dated, format: 'pdf' }, 'pick-up', ['pdf']],
    [{ kind: 'Channels', period: 'bulan lalu', format: 'html' }, 'channels', ['html']],
    [{ kind: 'Channels', period: 'minggu lalu' }, 'channels', ['pdf', 'html']],
    [{ kind: 'Prioritas B2B' }, 'b2b', ['pdf', 'html']],
  ]) {
    const text = requestText({ ...base, ...choice });
    const answer = await app.ask(text);
    assert.deepEqual([answer.report?.kind, answer.report?.formats], [kind, formats], text);
    if (choice.start) assert.match(answer.report.period, /^1 Desember 2026 sampai 7 Desember 2026/);
  }
  // Sumbernya kosong di fixture ini, tetapi permintaannya tetap dipahami.
  for (const choice of [{ kind: 'Harga tampil' }, { kind: 'Harga tampil', period: 'tanggal', start: '2026-12-22' }, { kind: 'Social Media' }, { kind: 'Morning Board' }]) {
    const text = requestText({ ...base, ...choice });
    const { report, text: reply } = await app.ask(text);
    assert.ok(report || /^Laporan .* belum dapat dibuat\./.test(reply), `${text}: ${reply}`);
  }
});
