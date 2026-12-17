// Rencana kantor open-plan dan proyeksi kamera, tanpa three.js supaya bisa diuji dengan node --test.
// Koordinat dunia: x ke kanan, z ke depan (ke arah kamera), satuan meter kasar. Lantai ruang di y = 0.

// ---------- ruang ----------
export const ROOM = { minX: -20, maxX: 20, minZ: -12, maxZ: 12, wallH: 3.6 };

// Zona divisi: 3 kolom × 2 baris meja; kursi menghadap +z, meja di depannya.
const ZONE_X = [-9, 0, 9];
const CHAIR_Z = [-7.5, 0];
const SLOT_DX = [-2, 2];
export const DESK = { w: 2.4, d: 1.3, gap: 1.0 }; // pusat meja = kursi.z + gap
// Lorong untuk berjalan (tidak ada furnitur di garis ini).
const BEHIND_Z = [-9.6, -3.0]; // di belakang kursi baris belakang / depan
const CORRIDORS = [-13.6, -4.5, 4.5, 14.0];
const FRONT_WALK_Z = 5.0;

export const AMENITY = {
  coffee: { counter: { x: -16.5, z: -10.9, w: 3.2, d: 0.9 }, stop: { x: -16, z: -9.6 } },
  meeting: { x: -6, z: 8.2, r: 1.5, chairR: 2.35, stop: { x: -2.9, z: 8.2 } },
  lounge: { x: 9, z: 8.6, rug: { w: 7.2, d: 5 } },
  salesBoard: { wall: 'left', z: -1, w: 5.2, h: 2.3 },
  opsBoard: { wall: 'back', x: 17, w: 4.6, h: 2.0 },
};

// Papan nama tiang rendah di dalam karpet zonanya. Di layar, x = (x − z)·√½ (tidak bergantung pada tinggi),
// jadi papan pada kedalaman z tampak tepat di atas tengah karpet bila x = karpet.x + (z − karpet.z).
// Papan di dinding belakang (z = −12) harus digeser ±4,8 m dan menabrak jendela, rak, dan jam, bahkan
// papan Operations akan jatuh di belakang area Social Media; karena itu semua zona memakai papan tiang.
export function standSign(rug, z) {
  return { kind: 'stand', x: rug.x + (z - rug.z), z };
}

// Rencana lengkap: zona (warna karpet + papan nama), kursi (agen atau kosong), dan furnitur.
// divisions/agents dari roster; ops = karakter Operations dari floors.json (opsional).
export function officePlan(divisions, agents, ops = null) {
  const sorted = [...divisions].sort((a, b) => a.row - b.row || a.col - b.col);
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
    const rug = { x: cx, z: cz + 0.3, w: 8, d: 4.4 };
    zones.push({ id: division.id, name: division.name, color: division.color, row, rug, sign: standSign(rug, cz + 2.1) });
    SLOT_DX.forEach((dx, k) => seats.push({ x: cx + dx, z: cz, row, zone: division.id, color: division.color, agentId: members[k]?.id ?? null }));
  });
  // Sudut Operations di kanan: satu meja Operations dan satu meja kosong di belakangnya.
  const opsRug = { x: 17, z: -3.6, w: 5.6, d: 12.4 };
  const opsZone = ops ? {
    id: 'operations', name: ops.zoneName || 'Operations', color: ops.color, row: 0, rug: opsRug, sign: standSign(opsRug, opsRug.z),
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
  for (const z of plan.zones) add('sign', z.sign.x, z.sign.z, 2.6, 0.3);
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
