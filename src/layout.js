// Rencana kantor open-plan dan proyeksi kamera, tanpa three.js supaya bisa diuji dengan node --test.
// Koordinat dunia: x ke kanan, z ke depan (ke arah kamera), satuan meter kasar. Lantai ruang di y = 0.

// ---------- ruang ----------
export const ROOM = { minX: -20, maxX: 20, minZ: -12, maxZ: 12, wallH: 3.6 };

// Zona divisi: 3 kolom × 2 baris meja; kursi menghadap +z, meja di depannya.
const ZONE_X = [-9, 0, 9];
const CHAIR_Z = [-7.5, 1.5];
const SLOT_DX = [-2, 2];
export const DESK = { w: 2.4, d: 1.3, gap: 1.0 }; // pusat meja = kursi.z + gap
// Lorong untuk berjalan (tidak ada furnitur di garis ini).
const BEHIND_Z = [-9.6, -1.5]; // di belakang kursi baris belakang / depan (lorong tengah)
const CORRIDORS = [-13.6, -4.5, 4.5, 14.0];
const FRONT_WALK_Z = 5.0;

export const AMENITY = {
  coffee: { counter: { x: -16.5, z: -10.9, w: 3.2, d: 0.9 }, stop: { x: -16, z: -9.6 } },
  meeting: { x: -6, z: 8.2, r: 1.5, chairR: 2.35, stop: { x: -2.9, z: 8.2 } },
  lounge: { x: 9, z: 8.6, rug: { w: 7.2, d: 5 } },
  salesBoard: { wall: 'left', z: -1, w: 5.2, h: 2.3 },
  opsBoard: { wall: 'back', x: 17, w: 4.6, h: 2.0 },
};

// Papan nama rendah di dalam karpet zonanya: pelat kecil yang hampir duduk di lantai (kaki 0,05–0,15 m),
// diputar 45° sehingga menghadap kamera. Di layar, x = (x − z)·√½ tidak bergantung pada tinggi, jadi papan pada
// kedalaman z tampak tepat di atas tengah karpet bila x = karpet.x + (z − karpet.z).
// Letaknya dipilih supaya kotak layarnya tidak bertumpuk dengan meja (dan laptop), kursi, karakter yang duduk,
// maupun tag nama karakter (lihat test/layout.test.js): baris belakang di lantai lapang di depan mejanya,
// baris depan di antara lorong tengah dan kursi. Papan di dinding belakang ditolak karena harus digeser
// ±3–5 m dari zonanya, keluar dari karpet, dan menabrak jendela, rak, dan jam.
// yaw: sudut sumbu lebar pelat dari +x ke −z (45° = menghadap kamera penuh).
export const SIGN = { frame: 0.08 };
export function standSign(rug, z, { w, h, lift, yaw = Math.PI / 4 }) {
  return { kind: 'stand', x: rug.x + (z - rug.z), z, w, h, y0: lift, yaw };
}
// Sudut pelat papan (termasuk bingkai) di dunia: [x, y, z].
export function signCorners(sign) {
  const hw = sign.w / 2 + SIGN.frame / 2;
  const ux = Math.cos(sign.yaw) * hw;
  const uz = -Math.sin(sign.yaw) * hw;
  const y0 = sign.y0 - SIGN.frame / 2;
  const y1 = sign.y0 + sign.h + SIGN.frame / 2;
  return [[sign.x - ux, y0, sign.z - uz], [sign.x + ux, y0, sign.z + uz], [sign.x - ux, y1, sign.z - uz], [sign.x + ux, y1, sign.z + uz]];
}

// Karpet zona per baris (kedalaman z, dari belakang ke depan) dan papannya. Karpet baris belakang memanjang ke
// depan sampai dekat lorong tengah supaya papan di depan meja tetap di dalamnya; jarak antarkarpet 0,3 m.
const ROW_RUG = [{ back: -10.3, front: -2.4 }, { back: -2.1, front: 3.2 }];
const ROW_SIGN = [{ z: -3.55, w: 3.0, h: 0.55, lift: 0.05 }, { z: -0.05, w: 2.6, h: 0.65, lift: 0.15 }];

// Rencana lengkap: zona (warna karpet + papan nama), kursi (agen atau kosong), dan furnitur.
// divisions/agents dari roster; ops = karakter Operations dari floors.json (opsional).
export function officePlan(divisions, agents, ops = null) {
  // Zona dengan lebih banyak agen di baris belakang: di depan mejanya ada lantai lapang untuk papan nama,
  // sedangkan di baris depan tag nama dua agen akan menutup papan. Dalam jumlah yang sama, urut roster.
  const size = (d) => agents.filter((a) => a.division === d.id).length;
  const sorted = [...divisions].sort((a, b) => size(b) - size(a) || a.row - b.row || a.col - b.col);
  if (sorted.length > ZONE_X.length * CHAIR_Z.length) throw new Error('Terlalu banyak divisi untuk satu ruang');
  const zones = [];
  const seats = [];
  sorted.forEach((division, index) => {
    const col = index % ZONE_X.length;
    const row = Math.floor(index / ZONE_X.length);
    const cx = ZONE_X[col];
    const cz = CHAIR_Z[row];
    const members = agents.filter((a) => a.division === division.id).sort((a, b) => Number(Boolean(b.leader)) - Number(Boolean(a.leader)));
    if (members.length > SLOT_DX.length) throw new Error(`Divisi ${division.id} melebihi ${SLOT_DX.length} meja`);
    const rr = ROW_RUG[row];
    const rug = { x: cx, z: (rr.back + rr.front) / 2, w: 8, d: rr.front - rr.back };
    zones.push({ id: division.id, name: division.name, color: division.color, row, rug, sign: standSign(rug, ROW_SIGN[row].z, ROW_SIGN[row]) });
    SLOT_DX.forEach((dx, k) => seats.push({ x: cx + dx, z: cz, row, zone: division.id, color: division.color, agentId: members[k]?.id ?? null }));
  });
  // Sudut Operations di kanan: satu meja Operations dan satu meja kosong di belakangnya.
  // Papannya di lantai antara meja Operations dan meja kosong.
  const opsRug = { x: 17, z: -3.9, w: 5.6, d: 14.2 };
  const opsZone = ops ? {
    id: 'operations', name: ops.zoneName || 'Operations', color: ops.color, row: 0, rug: opsRug, sign: standSign(opsRug, -3.15, { w: 3.2, h: 0.65, lift: 0.05 }),
  } : null;
  if (opsZone) {
    zones.push(opsZone);
    seats.push({ x: 17, z: CHAIR_Z[0], row: 0, zone: 'operations', color: ops.color, agentId: ops.id });
    seats.push({ x: 17, z: CHAIR_Z[1], row: 1, zone: 'operations', color: ops.color, agentId: null });
  }
  return { room: ROOM, zones, seats, amenity: AMENITY };
}

// Titik berhenti: beberapa per tujuan supaya dua karakter tidak berdiri di titik yang sama.
export const STOPS = {
  coffee: [-17.2, -16.4, -15.6, -14.8].map((x) => ({ x, z: AMENITY.coffee.stop.z })),
  meeting: [7.2, 8.2, 9.2].map((z) => ({ x: AMENITY.meeting.stop.x, z })),
};

// Jalur jalan seorang karakter dari kursinya ke coffee bar atau meja rapat (titik balik di ujung).
// Karakter keluar lewat belakang kursi, menyusuri lorong, lalu ke tujuan. Kembali lewat jalur yang sama.
export function walkPath(seat, to, slot = 0) {
  const behind = BEHIND_Z[seat.row];
  const out = [[seat.x, behind]];
  const stops = STOPS[to === 'coffee' ? 'coffee' : 'meeting'];
  const stop = stops[slot % stops.length];
  if (to === 'coffee') {
    if (seat.row === 1) out.push([CORRIDORS[0], behind], [CORRIDORS[0], stop.z]);
    out.push([stop.x, stop.z]);
  } else {
    const c = CORRIDORS.slice(1).reduce((best, x) => (Math.abs(x - seat.x) < Math.abs(best - seat.x) ? x : best));
    out.push([c, behind], [c, FRONT_WALK_Z], [stop.x, FRONT_WALK_Z], [stop.x, stop.z]);
  }
  return out;
}

// Kotak tapak (AABB di bidang xz) semua furnitur lantai, untuk uji tabrakan jalur dan jarak meja.
export function footprints(plan) {
  const list = [];
  const add = (kind, x, z, w, d, extra = {}) => list.push({ kind, minX: x - w / 2, maxX: x + w / 2, minZ: z - d / 2, maxZ: z + d / 2, ...extra });
  for (const s of plan.seats) {
    add('chair', s.x, s.z, 0.7, 0.7, { seat: s });
    add('desk', s.x, s.z + DESK.gap, DESK.w, DESK.d, { seat: s });
  }
  for (const z of plan.zones) {
    const c = signCorners(z.sign);
    const xs = c.map((p) => p[0]);
    const zs = c.map((p) => p[2]);
    list.push({ kind: 'sign', minX: Math.min(...xs) - 0.05, maxX: Math.max(...xs) + 0.05, minZ: Math.min(...zs) - 0.05, maxZ: Math.max(...zs) + 0.05 });
  }
  const { coffee, meeting, lounge } = plan.amenity;
  add('counter', coffee.counter.x, coffee.counter.z, coffee.counter.w, coffee.counter.d);
  add('cooler', coffee.counter.x + 2.4, coffee.counter.z, 0.5, 0.5);
  add('table', meeting.x, meeting.z, meeting.r * 2, meeting.r * 2);
  for (const a of meetingChairAngles()) add('chair', meeting.x + Math.cos(a) * meeting.chairR, meeting.z + Math.sin(a) * meeting.chairR, 0.7, 0.7);
  add('lounge', lounge.x, lounge.z, lounge.rug.w - 0.6, lounge.rug.d - 0.4);
  for (const x of [-4.5, 4.5]) add('bookshelf', x, ROOM.minZ + 0.4, 2.0, 0.5);
  add('bookshelf', ROOM.minX + 0.4, 5, 0.5, 2.0);
  for (const [x, z] of plantSpots()) add('plant', x, z, 0.5, 0.5);
  return list;
}

export const meetingChairAngles = () => [30, 90, 150, 210, 270, 330].map((d) => (d * Math.PI) / 180);
export const plantSpots = () => [[-19.2, -11.2], [19.2, 11.2], [-19.2, 11.2], [13.4, -11.2], [-13.2, 11.2], [19.2, 3.6]];

// ---------- kamera isometrik ----------
// Arah dari target ke kamera, lalu sumbu kanan dan atas bidang layar (unit dunia).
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

// Skala (px per unit dunia) supaya bentang layar ext muat di viewport w×h dengan padding.
export function fitScale(ext, w, h, pad = 24) {
  const ew = Math.max(ext.maxX - ext.minX, 1e-6);
  const eh = Math.max(ext.maxY - ext.minY, 1e-6);
  return Math.max(Math.min((w - 2 * pad) / ew, (h - 2 * pad) / eh), 1e-6);
}

export const overlaps = (a, b) => a.minX < b.maxX && b.minX < a.maxX && a.minZ < b.maxZ && b.minZ < a.maxZ;
