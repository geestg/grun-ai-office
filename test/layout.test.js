import assert from 'node:assert/strict';
import test from 'node:test';
import { DIVISIONS } from '../shared/roster.js';
import { roomCells, floorGap, boxExt, fitScale, placeWindow, overlaps, GRID } from '../src/layout.js';

test('Lantai 1 tetap berisi enam ruang divisi yang sama, disusun 3×2 tanpa sel ganda', () => {
  const cells = roomCells(DIVISIONS);
  assert.deepEqual([...cells.keys()].sort(), DIVISIONS.map((d) => d.id).sort());
  const keys = [...cells.values()].map((c) => `${c.col}:${c.row}`);
  assert.equal(new Set(keys).size, DIVISIONS.length);
  assert.ok([...cells.values()].every((c) => c.col < GRID.cols && c.row < GRID.rows));
  assert.deepEqual(cells.get('coordination'), { col: 1, row: 0 }, 'Koordinasi di tengah baris belakang');
});

test('Gedung: lantai 2 tampil utuh di atas lantai 1 tanpa tumpang-tindih di layar', () => {
  const b = { minX: -5, maxX: 35.6, minZ: -4, maxZ: 14.5 };
  const h = 4.6;
  const gap = floorGap(b, b, h, 4.2);
  const lower = boxExt({ ...b, y0: 0, y1: h });
  const upper = boxExt({ ...b, y0: gap, y1: gap + h });
  assert.equal(overlaps(lower, upper), false);
  assert.ok(upper.minY - lower.maxY >= 4.1, 'ada celah yang memisahkan kedua lantai');
});

test('Fokus lantai: jendela kamera selalu memuat lantai fokus dan bergeser ke arah gedung', () => {
  // gedung 0..100, lantai fokus 0..40, jendela 70 → lantai muat, jendela condong ke tengah gedung
  const c = placeWindow(0, 100, 0, 40, 70);
  assert.ok(c - 35 <= 0 && c + 35 >= 40);
  assert.equal(c, 35);
  // jendela lebih kecil dari lantai: pusat di lantai
  assert.equal(placeWindow(0, 100, 0, 40, 30), 20);
  assert.equal(fitScale({ minX: 0, maxX: 10, minY: 0, maxY: 5 }, 248, 1000, 24), 20);
});
