// Perhitungan tata letak gedung tanpa three.js, supaya bisa diuji dengan node --test.

// Lantai 1 disusun 3 kolom × 2 baris. Divisi pertama menurut (row, col) di roster menjadi pusat
// di tengah baris belakang; sisanya mengisi sel lain berurutan. Roster sendiri tidak diubah.
export const GRID = { cols: 3, rows: 2 };
const ORDER = [[1, 0], [0, 0], [2, 0], [0, 1], [1, 1], [2, 1]];

export function roomCells(divisions) {
  if (divisions.length > ORDER.length) throw new Error(`Maksimal ${ORDER.length} ruang di lantai 1`);
  const sorted = [...divisions].sort((a, b) => a.row - b.row || a.col - b.col);
  return new Map(sorted.map((division, index) => [division.id, { col: ORDER[index][0], row: ORDER[index][1] }]));
}

// Skala (px per unit dunia) supaya bentang layar ext muat di viewport w×h dengan padding.
export function fitScale(ext, w, h, pad = 24) {
  const ew = Math.max(ext.maxX - ext.minX, 1e-6);
  const eh = Math.max(ext.maxY - ext.minY, 1e-6);
  return Math.max(Math.min((w - 2 * pad) / ew, (h - 2 * pad) / eh), 1e-6);
}

// Pusat jendela selebar size pada satu sumbu: bagian fokus [a0, a1] selalu masuk, lalu jendela
// digeser sedekat mungkin ke pusat seluruh gedung [b0, b1] supaya lantai lain ikut terlihat.
export function placeWindow(b0, b1, a0, a1, size, pad = 0) {
  const half = size / 2;
  const lo = a1 + pad - half;
  const hi = a0 - pad + half;
  if (lo > hi) return (a0 + a1) / 2;
  return Math.min(hi, Math.max(lo, (b0 + b1) / 2));
}

export const unionExt = (list) => ({
  minX: Math.min(...list.map((e) => e.minX)), maxX: Math.max(...list.map((e) => e.maxX)),
  minY: Math.min(...list.map((e) => e.minY)), maxY: Math.max(...list.map((e) => e.maxY)),
});

// Kamera isometrik: arah dari target ke kamera, lalu sumbu kanan dan atas bidang layar (unit dunia).
const n = Math.hypot(1, 0.82, 1);
export const CAM_DIR = [1 / n, 0.82 / n, 1 / n];
const R = [Math.SQRT1_2, 0, -Math.SQRT1_2];
const upRaw = [-CAM_DIR[0] * CAM_DIR[1], 1 - CAM_DIR[1] * CAM_DIR[1], -CAM_DIR[2] * CAM_DIR[1]];
const un = Math.hypot(...upRaw);
export const SCREEN_RIGHT = R;
export const SCREEN_UP = upRaw.map((v) => v / un);
export const toScreen = (x, y, z) => ({
  x: x * R[0] + z * R[2],
  y: x * SCREEN_UP[0] + y * SCREEN_UP[1] + z * SCREEN_UP[2],
});

// Bentang layar sebuah balok dunia {minX, maxX, minZ, maxZ, y0, y1}.
export function boxExt(b) {
  const pts = [];
  for (const x of [b.minX, b.maxX]) for (const z of [b.minZ, b.maxZ]) for (const y of [b.y0, b.y1]) pts.push(toScreen(x, y, z));
  return {
    minX: Math.min(...pts.map((p) => p.x)), maxX: Math.max(...pts.map((p) => p.x)),
    minY: Math.min(...pts.map((p) => p.y)), maxY: Math.max(...pts.map((p) => p.y)),
  };
}

// Jarak vertikal terkecil supaya lantai atas (tapak upper, tinggi h) tampil utuh di atas lantai bawah
// dengan celah margin unit layar. Kedua lantai berbagi sumbu tegak yang sama (gedung).
export function floorGap(lower, upper, h, margin) {
  const lo = boxExt({ ...lower, y0: 0, y1: h });
  const up = boxExt({ ...upper, y0: 0, y1: h });
  return (lo.maxY - up.minY + margin) / SCREEN_UP[1];
}

export const overlaps =(a, b) => a.minX < b.maxX && b.minX < a.maxX && a.minY < b.maxY && b.minY < a.maxY;
