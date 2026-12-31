import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';
import { reading, runs } from '../src/chart.js';

const { charts } = JSON.parse(await readFile(new URL('./fixtures/sales-production-report.json', import.meta.url)));

test('Garis grafik terputus pada tanggal tanpa data, dan nol tetap sebuah titik', () => {
  assert.deepEqual(runs([3, 4, null, 0, null, null, 7, 8]), [[0, 1], [3], [6, 7]]);
  assert.deepEqual(runs([null, null]), []);
});

test('Keterangan grafik menyebut satuan, keadaan data, dan titik acuannya', () => {
  const prices = charts.prices;
  const [lowest] = prices.measures[0].order;
  assert.deepEqual(reading(prices, 0, lowest), { name: 'Penjual A', values: [{ label: 'Selisih', shown: '−12%', zero: false }], states: [] });
  const revenue = charts.channels.measures.findIndex(({ unit }) => unit === 'idr');
  assert.match(reading(charts.channels, revenue, 0).values[0].shown, /^Rp2\.160\.000$/);

  const days = { form: 'line', labels: ['2026-12-01', '2026-12-02', '2026-12-03'], partial: [2], neutral: 0,
    measures: [{ outliers: [], series: [{ label: 'Room nights', values: [0, null, 4], shown: ['0', null, '4'] }] }] };
  assert.deepEqual(reading(days, 0, 0).states, ['Nol tercatat di sumber.']);
  assert.deepEqual(reading(days, 0, 1), { name: '2 Desember 2026', values: [{ label: 'Room nights', shown: 'belum tersedia', zero: false }], states: [] });
  assert.deepEqual(reading(days, 0, 2).states, ['Masih parsial, nilainya bisa berubah.']);
});

test('Sel heatmap menyebut kanal dan propertinya', () => {
  const { grid } = charts.matrix;
  const row = grid.cells[0].find((cell) => cell !== null);
  assert.equal(reading(charts.matrix, 0, row).name, `${grid.rows[0]}, ${grid.columns[grid.cells[0].indexOf(row)]}`);
});
