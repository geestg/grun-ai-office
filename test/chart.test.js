import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';
import { clearSide, reading, runs } from '../src/chart.js';

const { charts } = JSON.parse(await readFile(new URL('./fixtures/sales-production-report.json', import.meta.url)));

test('Garis grafik terputus pada tanggal tanpa data, dan nol tetap sebuah titik', () => {
  assert.deepEqual(runs([3, 4, null, 0, null, null, 7, 8]), [[0, 1], [3], [6, 7]]);
  assert.deepEqual(runs([null, null]), []);
});

test('Keterangan grafik menyebut satuan, keadaan data, dan titik acuannya', () => {
  const prices = charts.prices;
  const [lowest] = prices.measures[0].order;
  assert.deepEqual(reading(prices, 0, lowest), { name: 'Penjual A', states: [], values: [
    { label: 'Selisih', shown: '−12%', zero: false }, { label: 'Harga tampil', shown: 'Rp880.000' }, { label: 'Selisih nominal', shown: '−Rp120.000' }, { label: 'Status harga tampil', shown: 'Undercut' },
  ] });
  const revenue = charts.channels.measures.findIndex(({ unit }) => unit === 'idr');
  assert.match(reading(charts.channels, revenue, 0).values[0].shown, /^Rp2\.160\.000$/);

  const days = { form: 'line', labels: ['2026-12-01', '2026-12-02', '2026-12-03'], partial: [2], neutral: 0,
    measures: [{ outliers: [], series: [{ label: 'Room nights', values: [0, null, 4], shown: ['0', null, '4'] }] }] };
  assert.deepEqual(reading(days, 0, 0).states, ['Nol tercatat di sumber.']);
  assert.deepEqual(reading(days, 0, 1), { name: '2 Desember 2026', values: [{ label: 'Room nights', shown: 'belum tersedia', zero: false }], states: [] });
  assert.deepEqual(reading(days, 0, 2).states, ['Masih parsial, nilainya bisa berubah.']);
});

test('Kotak kalender menyebut seri, tanggal, rincian, dan kelasnya', () => {
  const legend = ['Undercut 10% atau lebih', 'Undercut', 'Parity', 'Website unggul', 'Website unggul 10% atau lebih'];
  const prices = { form: 'calendar', labels: ['2027-01-05', '2027-01-06'], baseline: { label: 'Situs Resmi' }, calendar: { legend, levels: [[1, null], [2, 3]] },
    details: [{ label: 'Termurah Uluwatu', shown: ['Agoda', '—'] }, { label: 'Termurah Canggu', shown: ['Trip.com', 'Agoda'] }],
    measures: [{ outliers: [], series: [{ label: 'Uluwatu', values: [-4, null], shown: ['−4%', null] }, { label: 'Canggu', values: [1, 5], shown: ['+1%', '+5%'] }] }] };
  assert.deepEqual(reading(prices, 0, 0, 0), { name: 'Uluwatu, 5 Januari 2027', values: [{ label: 'Agoda', shown: '−4%' }], states: ['Undercut'] });
  assert.deepEqual(reading(prices, 0, 1, 1), { name: 'Canggu, 6 Januari 2027', values: [{ label: 'Agoda', shown: '+5%' }], states: ['Website unggul'] });
  // Check-in yang tersembunyi tidak punya posisi, tetapi tetap terbaca.
  const ranks = { ...prices, baseline: null, calendar: { legend: ['Tersembunyi', '', 'Posisi 61 ke bawah', 'Posisi 16–60', 'Posisi 1–15'], levels: [[4, 0]] }, details: undefined,
    measures: [{ outliers: [], series: [{ label: 'Traveloka', values: [7, null], shown: ['7', null] }] }] };
  assert.deepEqual(reading(ranks, 0, 0, 0).states, ['Posisi 1–15']);
  assert.deepEqual(reading(ranks, 0, 1, 0), { name: 'Traveloka, 6 Januari 2027', values: [{ label: 'Posisi', shown: 'Tersembunyi' }], states: [] });
});

test('Sel heatmap menyebut kanal dan propertinya', () => {
  const { grid } = charts.matrix;
  const row = grid.cells[0].find((cell) => cell !== null);
  assert.equal(reading(charts.matrix, 0, row).name, `${grid.rows[0]}, ${grid.columns[grid.cells[0].indexOf(row)]}`);
});

test('Nama garis acuan ditempatkan di bagian yang tidak dilewati garis', () => {
  // Garis menyeberangi rata-rata di kedua tepi; hanya lembah di tengah yang lengang.
  const days = [15, 17, 16, 15, 20, 7, 7, 7, 7, 7, 18, 16, 15, 20];
  const { start, under, count } = clearSide([{ values: days }], 16, 20);
  assert.equal(count, 0);
  assert.ok(start > 0.3 && start < 0.6, `mulai ${start}, ${under ? 'di bawah' : 'di atas'}`);
  // Di tepi yang sudah lengang, namanya tetap di kiri.
  assert.deepEqual(clearSide([{ values: [20, 20, 20, 20, 20, 5, 20] }], 12, 20), { start: 0, under: false, count: 0 });
});
