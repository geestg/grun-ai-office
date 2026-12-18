import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';
import { summarize, boardLines, opsBriefing } from '../src/report.js';

// Fixture sintetis disalin dari repo backend; lihat test/fixtures/README.md.
const fixture = async (name) => JSON.parse(await readFile(new URL(`./fixtures/${name}.json`, import.meta.url), 'utf8'));

test('Kartu Sales menampilkan laporan demo apa adanya', async () => {
  const sales = summarize(await fixture('sales-marketing'));
  assert.equal(sales.room, 'sales-marketing');
  assert.equal(sales.title, 'Laporan demo Sales & Marketing');
  assert.deepEqual(sales.badges, ['Sintetis']);
  assert.match(sales.text, /Merek A 12, Merek B 8/);
  assert.deepEqual(boardLines(sales), [sales.title, sales.text]);
});

test('Kartu Operations menampilkan fixture, tanggal bisnis, status aturan, dan sumber', async () => {
  const ops = summarize(await fixture('operations-lengkap'));
  assert.deepEqual(ops.badges, ['Sintetis', 'OPS-UL-FX-LENGKAP', 'USULAN: belum dikonfirmasi pemilik proses']);
  assert.ok(ops.meta.some(([label, value]) => label === 'Tanggal bisnis' && value === '2026-12-21'));
  assert.equal(ops.sources.length, 7);
  assert.ok(ops.sources.every((source) => source.status === 'ok'));
  assert.equal(boardLines(ops)[0], 'Briefing Operations demo — data lengkap');
  assert.equal(boardLines(ops)[2], 'Sumber terbaca: 7 dari 7');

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
