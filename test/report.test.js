import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';
import { summarize, boardLines, opsBriefing, opsDetails, dateLabel } from '../src/report.js';

// Fixture sintetis disalin dari repo backend; lihat test/fixtures/README.md.
const fixture = async (name) => JSON.parse(await readFile(new URL(`./fixtures/${name}.json`, import.meta.url), 'utf8'));

test('Kartu Sales menampilkan laporan demo apa adanya', async () => {
  const sales = summarize(await fixture('sales-marketing'));
  assert.equal(sales.room, 'sales-marketing');
  assert.equal(sales.title, 'Laporan demo Sales & Marketing');
  assert.deepEqual(sales.badges, ['Sintetis']);
  assert.match(sales.text, /Merek A 12, Merek B 8/);
  assert.deepEqual(boardLines(sales, 'Sales & Marketing'), ['Sales & Marketing', 'Fixture sintetis', sales.text]);
});

test('Kartu Operations menampilkan fixture, tanggal bisnis, status aturan, dan sumber', async () => {
  const ops = summarize(await fixture('operations-lengkap'));
  assert.deepEqual(ops.badges, ['Sintetis', 'OPS-UL-FX-LENGKAP', 'USULAN: belum dikonfirmasi pemilik proses']);
  assert.ok(ops.meta.some(([label, value]) => label === 'Tanggal bisnis' && value === '2026-12-21'));
  assert.equal(ops.sources.length, 7);
  assert.ok(ops.sources.every((source) => source.status === 'ok'));
  assert.equal(ops.title, 'Briefing Operations demo — data lengkap', 'judul sumber tetap');
  assert.deepEqual(boardLines(ops, 'Operations & Performance').slice(0, 4),
    ['Operations & Performance', 'Fixture sintetis', 'Senin, 21 Desember 2026', 'Sumber terbaca: 7 dari 7']);

  const bundled = summarize(await fixture('operations-performance'));
  assert.equal(bundled.title, 'Morning Board demo');
  assert.deepEqual(bundled.badges, ['Sintetis']);
});

test('Sumber yang gagal dibaca tetap terlihat sebagai gagal', async () => {
  const failed = summarize(await fixture('operations-gagal-dibaca'));
  assert.ok(failed.sources.some((source) => source.status !== 'ok'));
  assert.equal(summarize(null), null);
  assert.equal(summarize('teks'), null);
  assert.deepEqual(boardLines(null), ['Laporan belum tersedia']);
});

test('Panel karakter Operations: judul, sumber, tanggal, tiga prioritas sesuai urutan, aturan usulan', async () => {
  const report = await fixture('operations-lengkap');
  const brief = opsBriefing(report);
  assert.equal(brief.title, report.title);
  assert.equal(brief.source, 'Fixture sintetis');
  assert.equal(brief.businessDate, '2026-12-21');
  assert.deepEqual(brief.priorities.map((p) => p.id), report.derived.priority.slice(0, 3));
  assert.equal(brief.priorities[0].category, 'kebisingan konstruksi');
  assert.equal(brief.proposal, true);
  assert.match(brief.rules, /^USULAN/);

  const bundled = opsBriefing(await fixture('operations-performance'));
  assert.deepEqual(bundled.priorities, []);
  assert.equal(bundled.proposal, false);
  assert.equal(bundled.rules, 'Status aturan tidak tercantum');
  assert.equal(opsBriefing(null), null);
});

const derived = async (name) => JSON.parse(await readFile(new URL(`../rooms/operations-performance/fixtures/derived/${name}.json`, import.meta.url), 'utf8'));

test('Rincian Operations: hanya bagian berisi, prioritas tidak diulang, sumber terkini tanpa status', async () => {
  const report = await derived('lengkap');
  const details = opsDetails(report);
  assert.deepEqual(details.map((s) => s.title), ['Kasus lain', 'Status follow-up [USULAN]', 'Kesiapan', 'Indikator', 'Perlu diperiksa', 'Sumber']);
  const rows = (title) => details.find((s) => s.title === title).rows;
  assert.deepEqual(rows('Kasus lain').map((r) => r.id), ['GH-UL-002', 'GH-UL-003']);
  assert.equal(rows('Sumber').length, 7);
  assert.ok(rows('Sumber').every((r) => !r.value && !/sintetis/i.test(r.label)));
  assert.deepEqual(rows('Indikator').map((r) => r.value),
    ['15%', 'Rp300.000', '1,1 makan', '1 · belum dijawab: 0 (terkonfirmasi)', '7 · tanpa solved-by: 3']);
  assert.equal(dateLabel(report.business_date), 'Senin, 21 Desember 2026');
});

test('Rincian Operations: masalah sumber, konflik, dan data kosong tetap terlihat apa adanya', async () => {
  const rows = (details, title) => details.find((s) => s.title === title)?.rows;
  const failed = opsDetails(await derived('gagal-dibaca'));
  assert.deepEqual(rows(failed, 'Sumber').filter((r) => r.value), [{ label: 'Review Database', value: 'gagal dibaca' }]);
  assert.equal(rows(failed, 'Perlu diperiksa'), undefined, 'celah sumber tidak diulang');
  assert.ok(!rows(failed, 'Indikator').some((r) => r.label === 'Tingkat ulasan'));

  const conflict = opsDetails(await derived('bertentangan'));
  assert.equal(rows(conflict, 'Perlu diperiksa').length, 3);
  assert.equal(rows(conflict, 'Perlu diperiksa')[0].note, 'Ringkasan PMS: 5 · Skor check-out: 6');
  assert.match(rows(conflict, 'Indikator')[1].value, /perlu verifikasi/);

  const empty = await derived('kosong');
  assert.equal(opsBriefing(empty).noPriorities, '0 kasus terbuka (terkonfirmasi)');
  assert.deepEqual(rows(opsDetails(empty), 'Kesiapan').map((r) => r.value), ['18', '0 (terkonfirmasi)', 'belum tersedia']);
  assert.equal(rows(opsDetails(empty), 'Kasus lain'), undefined);

  assert.match(rows(opsDetails(await derived('terlambat')), 'Indikator')[0].value, /historis/);
  assert.deepEqual(opsDetails(await fixture('operations-performance')), []);
  assert.deepEqual(opsDetails(null), []);
});
