import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';
import { summarize, boardLines } from '../src/report.js';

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
