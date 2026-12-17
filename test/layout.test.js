import assert from 'node:assert/strict';
import test from 'node:test';
import { AGENTS, DIVISIONS, FLOORS } from '../shared/roster.js';
import { officePlan, walkPath, footprints, overlaps, boxExt, fitScale, toScreen, signCorners, CAM_DIR, ROOM, DESK, STOPS } from '../src/layout.js';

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

const SIZES = [[1366, 768], [1440, 900], [1920, 1080]];
const ROOM_EXT = boxExt({ minX: ROOM.minX - 1.4, maxX: ROOM.maxX + 1.4, minZ: ROOM.minZ - 1.4, maxZ: ROOM.maxZ + 1.4, y0: -0.6, y1: ROOM.wallH + 0.6 });
const screenScales = () => SIZES.flatMap(([w, h]) => [0, 352].map((panel) => ({ label: `${w}×${h} panel ${panel}`, scale: fitScale(ROOM_EXT, w - 32 - panel, h - 126, 24) })));
const signMid = (z) => toScreen(z.sign.x, z.sign.y0 + z.sign.h / 2, z.sign.z);

test('Papan nama tiap zona sejajar dengan tengah karpetnya di layar (selisih ≤ 12 px) di 1366, 1440, 1920', () => {
  for (const { label, scale } of screenScales()) {
    for (const z of plan.zones) {
      // tengah papan vs tengah karpet di lantai: hanya posisi horizontal yang dibandingkan
      const dx = Math.abs(signMid(z).x - toScreen(z.rug.x, 0, z.rug.z).x) * scale;
      assert.ok(dx <= 12, `${label}: papan ${z.id} bergeser ${dx.toFixed(1)} px`);
    }
  }
  for (const z of plan.zones) {
    // seluruh pelat papan (dengan bingkai) tetap di dalam karpet zonanya
    for (const [x, , zz] of signCorners(z.sign)) {
      assert.ok(Math.abs(x - z.rug.x) <= z.rug.w / 2 && Math.abs(zz - z.rug.z) <= z.rug.d / 2, `papan ${z.id} keluar dari karpetnya`);
    }
  }
});

// Kotak layar (satuan dunia di bidang layar) dari sekumpulan titik dunia.
function screenBox(points) {
  const s = points.map(([x, y, z]) => toScreen(x, y, z));
  return { l: Math.min(...s.map((p) => p.x)), r: Math.max(...s.map((p) => p.x)), b: Math.min(...s.map((p) => p.y)), t: Math.max(...s.map((p) => p.y)) };
}
const corners = (x0, x1, y0, y1, z0, z1) => [x0, x1].flatMap((x) => [y0, y1].flatMap((y) => [z0, z1].map((z) => [x, y, z])));
// Kedalaman ke arah kamera: makin besar makin dekat ke kamera (digambar di depan).
const depth = ([x, y, z]) => x * CAM_DIR[0] + y * CAM_DIR[1] + z * CAM_DIR[2];
// Jarak antara dua kotak layar dalam piksel (negatif = bertumpuk).
const pxGap = (a, b, scale) => Math.max(b.l - a.r, a.l - b.r, b.b - a.t, a.b - b.t) * scale;

// Tag nama karakter (HTML) berdiri di atas kepala: titik bawah-tengahnya di kepala + 0,62 m (y ≈ 1,76 saat duduk).
// Lebarnya bergantung pada nama: ±30 px untuk titik status dan padding, ±6,8 px per huruf (11 px tebal); tinggi 23 px.
// E2E membandingkan juga dengan kotak tag yang sebenarnya di browser.
const NAMES = new Map([...AGENTS.map((a) => [a.id, a.name]), [OPS.id, OPS.name]]);
const tagBox = (seat, scale) => {
  const a = toScreen(seat.x, 1.76, seat.z);
  const half = (30 + 6.8 * NAMES.get(seat.agentId).length) / 2 / scale;
  return { l: a.x - half, r: a.x + half, b: a.y, t: a.y + 23 / scale };
};

test('Papan nama tidak menutupi meja, laptop, kursi, karakter yang duduk, atau tag nama di layar 1366, 1440, 1920', () => {
  const things = [];
  for (const s of plan.seats) {
    const dz = s.z + DESK.gap;
    // meja beserta laptop di atasnya (tinggi 1,35 m)
    const desk = corners(s.x - DESK.w / 2, s.x + DESK.w / 2, 0, 1.35, dz - DESK.d / 2, dz + DESK.d / 2);
    things.push({ what: `meja ${s.agentId ?? `kosong ${s.zone}`}`, box: screenBox(desk), near: Math.min(...desk.map(depth)) });
    // kursi; bila terisi, beserta karakter yang duduk (kepala sampai 1,8 m)
    const body = corners(s.x - 0.45, s.x + 0.45, 0, s.agentId ? 1.8 : 1.2, s.z - 0.45, s.z + 0.45);
    things.push({ what: s.agentId ? `karakter ${s.agentId}` : `kursi kosong ${s.zone}`, box: screenBox(body), near: Math.min(...body.map(depth)) });
  }
  for (const { label, scale } of screenScales()) {
    // teks tetap terbaca: pelat menghadap kamera, minimal 48 × 10 px di layar (papan lama: ±43 × 10 px,
    // miring karena menghadap +z)
    for (const z of plan.zones) {
      const plate = screenBox(signCorners(z.sign));
      const [pw, ph] = [(plate.r - plate.l) * scale, (plate.t - plate.b) * scale];
      assert.ok(pw >= 48 && ph >= 10, `${label}: papan ${z.id} terlalu kecil (${pw.toFixed(0)} × ${ph.toFixed(0)} px)`);
      // kaki papan (tiang 0,08 m dari lantai ke pelat): boleh lewat di belakang meja atau karakter, karena
      // tertutup olehnya, tetapi tidak boleh berada di depannya
      const leg = [[z.sign.x, 0, z.sign.z], [z.sign.x, z.sign.y0, z.sign.z]];
      const foot = screenBox(leg);
      foot.l -= 0.04;
      foot.r += 0.04;
      const legNear = Math.max(...leg.map(depth)) + 0.04;
      for (const s of plan.seats.filter((x) => x.agentId)) {
        const g = pxGap(plate, tagBox(s, scale), scale);
        assert.ok(g >= 1, `${label}: tag nama ${s.agentId} menutupi papan ${z.id} (${g.toFixed(1)} px)`);
      }
      for (const t of things) {
        assert.ok(pxGap(plate, t.box, scale) >= 1, `${label}: papan ${z.id} menutupi ${t.what} (${pxGap(plate, t.box, scale).toFixed(1)} px)`);
        assert.ok(pxGap(foot, t.box, scale) >= 1 || legNear < t.near, `${label}: kaki papan ${z.id} menutupi ${t.what}`);
      }
    }
  }
});
