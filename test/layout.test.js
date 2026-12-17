import assert from 'node:assert/strict';
import test from 'node:test';
import { AGENTS, DIVISIONS, FLOORS } from '../shared/roster.js';
import { officePlan, walkPath, footprints, overlaps, boxExt, fitScale, toScreen, ROOM, DESK, STOPS } from '../src/layout.js';

const opsFloor = FLOORS.find((f) => f.character);
const OPS = { ...opsFloor.character, color: opsFloor.color };
const plan = officePlan(DIVISIONS, AGENTS, OPS);

test('Satu ruang: semua divisi Sales dan sudut Operations sebagai area kerja, bukan ruang bersekat', () => {
  assert.deepEqual(plan.zones.map((z) => z.id).sort(), [...DIVISIONS.map((d) => d.id), 'operations'].sort());
  // setiap area kerja di dalam ruang yang sama
  for (const z of plan.zones) {
    assert.ok(z.rug.x - z.rug.w / 2 >= ROOM.minX && z.rug.x + z.rug.w / 2 <= ROOM.maxX, `${z.id} keluar ruang (x)`);
    assert.ok(z.rug.z - z.rug.d / 2 >= ROOM.minZ && z.rug.z + z.rug.d / 2 <= ROOM.maxZ, `${z.id} keluar ruang (z)`);
  }
  // karpet zona tidak saling tumpuk, jadi warna tiap area terbaca jelas
  const rugs = plan.zones.map((z) => ({ id: z.id, minX: z.rug.x - z.rug.w / 2, maxX: z.rug.x + z.rug.w / 2, minZ: z.rug.z - z.rug.d / 2, maxZ: z.rug.z + z.rug.d / 2 }));
  rugs.forEach((a, i) => rugs.slice(i + 1).forEach((b) => assert.ok(!overlaps(a, b), `karpet ${a.id} dan ${b.id} bertumpuk`)));
  assert.equal(plan.zones.find((z) => z.id === 'operations').color, opsFloor.color, 'sudut Operations memakai aksen warnanya');
});

test('Karakter: 9 agen Sales + Operations, masing-masing di mejanya; 3–4 meja kosong untuk agen berikutnya', () => {
  const taken = plan.seats.filter((s) => s.agentId).map((s) => s.agentId);
  assert.equal(taken.length, AGENTS.length + 1);
  assert.deepEqual(taken.filter((id) => id !== OPS.id).sort(), AGENTS.map((a) => a.id).sort());
  assert.ok(taken.includes(OPS.id));
  assert.equal(new Set(taken).size, taken.length, 'satu karakter satu meja');
  for (const s of plan.seats.filter((x) => x.agentId && x.agentId !== OPS.id)) {
    assert.equal(s.zone, AGENTS.find((a) => a.id === s.agentId).division, `${s.agentId} duduk di area divisinya`);
  }
  const empty = plan.seats.filter((s) => !s.agentId).length;
  assert.ok(empty >= 3 && empty <= 4, `meja kosong ${empty}`);
});

test('Meja berjarak lega dan tidak ada furnitur yang bertumpuk', () => {
  const desks = plan.seats.map((s) => ({ minX: s.x - DESK.w / 2, maxX: s.x + DESK.w / 2, minZ: s.z + DESK.gap - DESK.d / 2, maxZ: s.z + DESK.gap + DESK.d / 2 }));
  let minGap = Infinity;
  desks.forEach((a, i) => desks.slice(i + 1).forEach((b) => {
    const gx = Math.max(b.minX - a.maxX, a.minX - b.maxX);
    const gz = Math.max(b.minZ - a.maxZ, a.minZ - b.maxZ);
    minGap = Math.min(minGap, Math.max(gx, gz));
  }));
  assert.ok(minGap >= 1.5, `jarak meja terdekat ${minGap.toFixed(2)} m`);
  const fp = footprints(plan);
  fp.forEach((a, i) => fp.slice(i + 1).forEach((b) => assert.ok(!overlaps(a, b), `${a.kind} dan ${b.kind} bertumpuk`)));
  for (const f of fp) assert.ok(f.minX >= ROOM.minX && f.maxX <= ROOM.maxX && f.minZ >= ROOM.minZ && f.maxZ <= ROOM.maxZ, `${f.kind} di luar ruang`);
});

// Segmen [a,b] memotong AABB (diperbesar r untuk badan karakter)? Uji dengan sampel rapat.
function hits(a, b, box, r = 0.25) {
  const n = Math.ceil(Math.hypot(b[0] - a[0], b[1] - a[1]) / 0.05) + 1;
  for (let i = 0; i <= n; i += 1) {
    const x = a[0] + ((b[0] - a[0]) * i) / n;
    const z = a[1] + ((b[1] - a[1]) * i) / n;
    if (x > box.minX - r && x < box.maxX + r && z > box.minZ - r && z < box.maxZ + r) return true;
  }
  return false;
}

test('Jalan ke coffee bar dan meja rapat lalu kembali tanpa menabrak furnitur', () => {
  const fp = footprints(plan);
  for (const seat of plan.seats.filter((s) => s.agentId)) {
    for (const [to, slot] of [...STOPS.coffee.map((_, i) => ['coffee', i]), ...STOPS.meeting.map((_, i) => ['meeting', i])]) {
      const pts = [[seat.x, seat.z], ...walkPath(seat, to, slot)];
      const goal = STOPS[to][slot];
      assert.deepEqual(pts.at(-1), [goal.x, goal.z]);
      // jalur kembali adalah jalur yang sama dibalik, jadi cukup diuji satu arah
      for (let i = 1; i < pts.length; i += 1) {
        for (const f of fp) {
          if (f.seat === seat && f.kind === 'chair') continue; // berangkat dari kursinya sendiri
          assert.ok(!hits(pts[i - 1], pts[i], f), `${seat.agentId} → ${to}: segmen ${i} menabrak ${f.kind} di ${f.minX.toFixed(1)},${f.minZ.toFixed(1)}`);
        }
        for (const p of [pts[i - 1], pts[i]]) assert.ok(p[0] > ROOM.minX && p[0] < ROOM.maxX && p[1] > ROOM.minZ && p[1] < ROOM.maxZ);
      }
    }
  }
});

test('Seluruh ruang muat di kanvas 1366×768, 1440×900, 1920×1080, juga saat panel kanan terbuka', () => {
  const ext = boxExt({ minX: ROOM.minX - 1.4, maxX: ROOM.maxX + 1.4, minZ: ROOM.minZ - 1.4, maxZ: ROOM.maxZ + 1.4, y0: -0.6, y1: ROOM.wallH + 0.6 });
  for (const [w, h] of [[1366, 768], [1440, 900], [1920, 1080]]) {
    for (const panel of [0, 352]) {
      const cw = w - 32 - panel;
      const ch = h - 126;
      const s = fitScale(ext, cw, ch, 24);
      assert.ok((ext.maxX - ext.minX) * s <= cw - 47 && (ext.maxY - ext.minY) * s <= ch - 47);
      assert.ok(s > 12, `${w}×${h} panel ${panel}: skala ${s.toFixed(1)} px/m terlalu kecil`);
    }
  }
});

test('Papan nama tiap zona sejajar dengan tengah karpetnya di layar (selisih ≤ 12 px) di 1366, 1440, 1920', () => {
  const ext = boxExt({ minX: ROOM.minX - 1.4, maxX: ROOM.maxX + 1.4, minZ: ROOM.minZ - 1.4, maxZ: ROOM.maxZ + 1.4, y0: -0.6, y1: ROOM.wallH + 0.6 });
  for (const [w, h] of [[1366, 768], [1440, 900], [1920, 1080]]) {
    for (const panel of [0, 352]) {
      const scale = fitScale(ext, w - 32 - panel, h - 126, 24);
      for (const z of plan.zones) {
        // tengah papan (tinggi 1,25 m) vs tengah karpet di lantai: hanya posisi horizontal yang dibandingkan
        const dx = Math.abs(toScreen(z.sign.x, 1.25, z.sign.z).x - toScreen(z.rug.x, 0, z.rug.z).x) * scale;
        assert.ok(dx <= 12, `${w}×${h} panel ${panel}: papan ${z.id} bergeser ${dx.toFixed(1)} px`);
      }
    }
  }
  for (const z of plan.zones) {
    // papan tetap di dalam karpet zonanya
    assert.ok(Math.abs(z.sign.x - z.rug.x) + 1.3 <= z.rug.w / 2 && Math.abs(z.sign.z - z.rug.z) <= z.rug.d / 2, `papan ${z.id} di luar karpetnya`);
  }
});
