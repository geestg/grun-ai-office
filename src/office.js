import * as THREE from 'three';
import { AGENTS, DIVISIONS } from '../shared/roster.js';
import { box, mat, createCharacter } from './character.js';
import * as F from './furniture.js';
import { mergeGeometries } from 'three/examples/jsm/utils/BufferGeometryUtils.js';
import { officePlan, walkPath, meetingChairAngles, plantSpots, DESK, SIGN } from './layout.js';

const FLOOR_TOP = 0.1;
const MAX_AWAY = 2;

function tint(hex, amount) {
  const c = new THREE.Color(hex);
  c.offsetHSL(0, 0, amount);
  return `#${c.getHexString()}`;
}
// Warna karpet zona: lantai dicampur sedikit warna divisi, supaya area terbaca tanpa mencolok.
const FLOOR_COLOR = '#dfe3d6';
const rugTone = (hex, k = 0.3) => `#${new THREE.Color(FLOOR_COLOR).lerp(new THREE.Color(hex), k).getHexString()}`;

// Papan nama kecil: teks putih tebal di atas warna zona.
function makeSign(text, color, w, h) {
  const canvas = document.createElement('canvas');
  canvas.width = 1024;
  canvas.height = Math.round((1024 * h) / w);
  const ctx = canvas.getContext('2d');
  ctx.fillStyle = color;
  ctx.fillRect(0, 0, canvas.width, canvas.height);
  ctx.fillStyle = '#ffffff';
  let size = Math.round(canvas.height * 0.62);
  do {
    ctx.font = `800 ${size}px system-ui, -apple-system, "Segoe UI", sans-serif`;
    size -= 4;
  } while (size > 30 && ctx.measureText(text.toUpperCase()).width > 940);
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  ctx.fillText(text.toUpperCase(), 512, canvas.height / 2 + 4);
  const tex = new THREE.CanvasTexture(canvas);
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.anisotropy = 4;
  return new THREE.Mesh(new THREE.PlaneGeometry(w, h), new THREE.MeshBasicMaterial({ map: tex }));
}

// Papan laporan (layar dinding): kanvas yang digambar ulang saat laporan dimuat.
function makeBoard(w, h, color) {
  const canvas = document.createElement('canvas');
  canvas.width = 1024;
  canvas.height = Math.round((1024 * h) / w);
  const ctx = canvas.getContext('2d');
  const tex = new THREE.CanvasTexture(canvas);
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.anisotropy = 4;
  const mesh = new THREE.Mesh(new THREE.PlaneGeometry(w, h), new THREE.MeshBasicMaterial({ map: tex }));
  function draw(lines) {
    const H = canvas.height;
    ctx.fillStyle = '#1f2a2e';
    ctx.fillRect(0, 0, 1024, H);
    ctx.fillStyle = color;
    ctx.fillRect(0, 0, 1024, 18);
    ctx.textBaseline = 'top';
    let y = 44;
    lines.slice(0, 5).forEach((line, index) => {
      const size = index === 0 ? 46 : 34;
      ctx.font = `${index === 0 ? 800 : 500} ${size}px system-ui, -apple-system, "Segoe UI", sans-serif`;
      ctx.fillStyle = index === 0 ? '#ffffff' : '#cfe0d6';
      let out = String(line);
      while (out.length > 4 && ctx.measureText(out).width > 950) out = out.slice(0, -2);
      if (out !== String(line)) out = out.slice(0, -1) + '…';
      ctx.fillText(out, 38, y);
      y += size + 22;
    });
    tex.needsUpdate = true;
  }
  draw(['Memuat laporan…']);
  return { mesh, draw };
}

// Furnitur statis digabung per material: ratusan balok menjadi puluhan draw call, tampilan sama.
// Karakter (bergerak) tidak ikut digabung. Papan laporan tetap bisa digambar ulang karena materialnya sama.
function mergeStatic(group, keep) {
  group.updateMatrixWorld(true);
  const toLocal = new THREE.Matrix4().copy(group.matrixWorld).invert();
  const buckets = new Map();
  const stack = [...group.children];
  while (stack.length) {
    const o = stack.pop();
    if (keep.has(o)) continue;
    stack.push(...o.children);
    if (!o.isMesh || !o.visible) continue;
    const key = `${o.material.uuid}|${o.castShadow}|${o.receiveShadow}`;
    if (!buckets.has(key)) buckets.set(key, []);
    buckets.get(key).push(o);
  }
  const m = new THREE.Matrix4();
  for (const meshes of buckets.values()) {
    if (meshes.length < 2) continue;
    const geos = meshes.map((o) => {
      const g = o.geometry.index ? o.geometry.clone() : o.geometry.toNonIndexed();
      for (const name of Object.keys(g.attributes)) if (!['position', 'normal', 'uv'].includes(name)) g.deleteAttribute(name);
      return g.applyMatrix4(m.multiplyMatrices(toLocal, o.matrixWorld));
    });
    const merged = mergeGeometries(geos.every((g) => g.index) ? geos : geos.map((g) => (g.index ? g.toNonIndexed() : g)));
    if (!merged) continue;
    const mesh = new THREE.Mesh(merged, meshes[0].material);
    mesh.castShadow = meshes[0].castShadow;
    mesh.receiveShadow = meshes[0].receiveShadow;
    for (const o of meshes) o.removeFromParent();
    group.add(mesh);
  }
}

function place(parent, obj, x, y, z, ry = 0) {
  obj.position.set(x, y, z);
  obj.rotation.y = ry;
  parent.add(obj);
  return obj;
}

// Cangkang ruang: lantai, dinding tinggi belakang dan kiri (berjendela), dinding rendah depan dan kanan.
function buildShell(inner, room) {
  const w = room.maxX - room.minX;
  const d = room.maxZ - room.minZ;
  const H = room.wallH;
  const wall = '#e9ece3';
  const trim = '#c9d1c4';
  inner.add(box(w, 0.2, d, FLOOR_COLOR, 0, -FLOOR_TOP, 0));
  // garis papan lantai halus supaya ruang luas tidak polos
  for (let i = 1; i < 8; i += 1) inner.add(box(0.03, 0.005, d, '#d4d9ca', room.minX + (w / 8) * i, 0.001, 0));
  inner.add(box(w + 0.3, H, 0.3, wall, 0, H / 2, room.minZ - 0.15));
  inner.add(box(0.3, H, d + 0.3, wall, room.minX - 0.15, H / 2, 0));
  inner.add(box(w + 0.3, 0.14, 0.34, trim, 0, H + 0.07, room.minZ - 0.15));
  inner.add(box(0.34, 0.14, d + 0.3, trim, room.minX - 0.15, H + 0.07, 0));
  inner.add(box(w, 0.22, 0.05, trim, 0, 0.11, room.minZ + 0.03));
  inner.add(box(0.05, 0.22, d, trim, room.minX + 0.03, 0.11, 0));
  inner.add(box(w, 0.45, 0.2, wall, 0, 0.225, room.maxZ + 0.1));
  inner.add(box(0.2, 0.45, d + 0.2, wall, room.maxX + 0.1, 0.225, 0.1));
  // jendela: dua di dinding kiri, tiga di dinding belakang
  for (const z of [-8, 8.5]) place(inner, F.windowPane(2.2, 1.5), room.minX + 0.03, 2.0, z, Math.PI / 2);
  for (const x of [-15.4, -13.2, 13.0]) place(inner, F.windowPane(1.6, 1.3), x, 2.15, room.minZ + 0.03);
}

// Meja + kursi. Meja kosong (untuk agen berikutnya) hanya kursi dan meja, tanpa laptop atau label.
function addDesk(inner, seat, laptopColor, index, empty) {
  place(inner, F.chair(empty ? '#8d978f' : tint(seat.color, -0.18)), seat.x, 0, seat.z);
  const desk = place(inner, F.desk(DESK.w, DESK.d), seat.x, 0, seat.z + DESK.gap);
  if (!empty) {
    place(desk, F.laptop(laptopColor), 0, 0, -0.2);
    place(desk, F.mug(['#ffffff', '#ffd68a', '#cde8ff', '#f7c6d9'][index % 4]), DESK.w / 2 - 0.4, 0, 0.1);
  }
  return desk;
}

// Membangun kantor satu ruang (open-plan). Area kerja dibedakan oleh karpet dan papan nama, bukan tembok.
export function buildOffice(scene, ops) {
  const plan = officePlan(DIVISIONS, AGENTS, ops);
  const { room, amenity } = plan;
  const inner = new THREE.Group();
  inner.position.y = FLOOR_TOP;
  scene.add(inner);
  // alas di bawah ruang
  const base = box(room.maxX - room.minX + 2.4, 0.4, room.maxZ - room.minZ + 2.4, '#d3dccb', 0, -0.3, 0);
  base.castShadow = false;
  scene.add(base);

  buildShell(inner, room);

  // zona: karpet berwarna + papan nama kecil bertiang rendah, tepat di atas tengah karpet di layar
  for (const zone of plan.zones) {
    const rug = F.rug(zone.rug.w, zone.rug.d, rugTone(zone.color, zone.id === 'operations' ? 0.38 : 0.3));
    rug.position.set(zone.rug.x, 0, zone.rug.z);
    inner.add(rug);
    // Papan rendah diputar ke arah kamera: kaki pendek + alas, pelat berbingkai, teks di sisi depan.
    const { x, z, w, h, y0, yaw } = zone.sign;
    const cy = y0 + h / 2;
    const nx = Math.sin(yaw) * 0.04;
    const nz = Math.cos(yaw) * 0.04;
    place(inner, box(0.36, 0.04, 0.24, '#3b4252', 0, 0, 0), x, 0.02, z, yaw);
    inner.add(box(0.08, y0, 0.08, '#3b4252', x, y0 / 2, z));
    place(inner, box(w + SIGN.frame, h + SIGN.frame, 0.06, tint(zone.color, -0.25), 0, 0, 0), x, cy, z, yaw);
    place(inner, makeSign(zone.name, tint(zone.color, -0.12), w, h), x + nx, cy, z + nz, yaw);
  }

  // meja: terisi oleh agen, atau kosong (kursi dan meja saja) untuk agen berikutnya
  const chars = [];
  let emptyDesks = 0;
  const characterOf = new Map([...AGENTS.map((a) => [a.id, a]), ...(ops ? [[ops.id, ops]] : [])]);
  plan.seats.forEach((seat, index) => {
    const agent = seat.agentId && characterOf.get(seat.agentId);
    const desk = addDesk(inner, seat, tint(seat.color, 0.32), index, !agent);
    if (!agent) { emptyDesks += 1; return; }
    if (agent.leader) desk.add(box(0.5, 0.1, 0.04, seat.color, -DESK.w / 2 + 0.55, 0.96, DESK.d / 2 - 0.12));
    const ch = createCharacter(agent, seat.color, index);
    ch.setHome(seat.x, 0, seat.z);
    ch.worldHome = ch.home.clone();
    // Sesekali berjalan ke coffee bar atau meja rapat, bergantian, lalu kembali ke kursi.
    // Berangkatnya berselang dan tiap karakter punya titik berhenti sendiri.
    const n = chars.length;
    ch.roamPath = walkPath(seat, n % 2 ? 'meeting' : 'coffee', Math.floor(n / 2));
    ch.routineT = 6 + n * 7 + Math.random() * 4;
    inner.add(ch.root);
    chars.push(ch);
  });

  // coffee bar
  const { coffee, meeting, lounge } = amenity;
  inner.add(box(coffee.counter.w, 0.92, coffee.counter.d, '#7a5c43', coffee.counter.x, 0.46, coffee.counter.z));
  inner.add(box(coffee.counter.w + 0.1, 0.06, coffee.counter.d + 0.1, '#e9d8bd', coffee.counter.x, 0.95, coffee.counter.z));
  place(inner, F.coffeeMachine(), coffee.counter.x - 0.9, 0.98, coffee.counter.z);
  place(inner, F.mug('#ffffff'), coffee.counter.x + 0.4, 0.98, coffee.counter.z + 0.1);
  place(inner, F.mug('#ffd68a'), coffee.counter.x + 0.8, 0.98, coffee.counter.z - 0.1);
  place(inner, F.waterCooler(), coffee.counter.x + 2.4, 0, coffee.counter.z);

  // meja rapat bundar dengan enam kursi menghadap ke tengah
  {
    const rug = F.rug(6.4, 6.4, '#e4dccb');
    rug.position.set(meeting.x, 0, meeting.z);
    inner.add(rug);
    const top = new THREE.Mesh(new THREE.CylinderGeometry(meeting.r, meeting.r, 0.08, 40), mat('#e9d8bd'));
    top.position.set(meeting.x, 0.78, meeting.z);
    top.castShadow = true;
    top.receiveShadow = true;
    inner.add(top);
    inner.add(box(0.18, 0.74, 0.18, '#8a6f48', meeting.x, 0.37, meeting.z));
    inner.add(box(1.0, 0.05, 1.0, '#8a6f48', meeting.x, 0.03, meeting.z));
    for (const a of meetingChairAngles()) {
      const x = meeting.x + Math.cos(a) * meeting.chairR;
      const z = meeting.z + Math.sin(a) * meeting.chairR;
      place(inner, F.chair('#5d6d65'), x, 0, z, Math.atan2(meeting.x - x, meeting.z - z));
    }
  }

  // area sofa
  {
    const rug = F.rug(lounge.rug.w, lounge.rug.d, '#d9cdb8');
    rug.position.set(lounge.x, 0, lounge.z);
    inner.add(rug);
    place(inner, F.sofa(3.0, '#6f8a7d'), lounge.x, 0, lounge.z + 1.6, Math.PI);
    place(inner, F.table(1.8, 0.9), lounge.x, 0, lounge.z);
    place(inner, F.chair('#9c8466'), lounge.x - 2.4, 0, lounge.z, Math.PI / 2);
    place(inner, F.chair('#9c8466'), lounge.x + 2.4, 0, lounge.z, -Math.PI / 2);
  }

  // rak buku, tanaman, jam
  for (const x of [-4.5, 4.5]) place(inner, F.bookshelf(2.0, 2.0), x, 0, room.minZ + 0.4);
  place(inner, F.bookshelf(2.0, 2.0), room.minX + 0.4, 0, 5, Math.PI / 2);
  plantSpots().forEach(([x, z], i) => place(inner, F.plant(1 + (i % 3) * 0.15), x, 0, z));
  place(inner, F.clock(), -4.5, 2.9, room.minZ + 0.05);

  // layar dinding: laporan Sales (dinding kiri) dan laporan Operations (sudut Operations)
  const boards = new Map();
  {
    const b = amenity.salesBoard;
    const board = makeBoard(b.w, b.h, DIVISIONS[0].color);
    inner.add(box(0.08, b.h + 0.3, b.w + 0.3, '#2a2f3a', room.minX + 0.04, 1.9, b.z));
    place(inner, board.mesh, room.minX + 0.1, 1.9, b.z, Math.PI / 2);
    boards.set('sales', board);
  }
  if (ops) {
    const b = amenity.opsBoard;
    const board = makeBoard(b.w, b.h, ops.color);
    inner.add(box(b.w + 0.3, b.h + 0.3, 0.08, '#2a2f3a', b.x, 1.55, room.minZ + 0.04));
    place(inner, board.mesh, b.x, 1.55, room.minZ + 0.1);
    boards.set('operations', board);
  }

  mergeStatic(inner, new Set(chars.map((c) => c.root)));

  return {
    plan,
    chars,
    byId: new Map(chars.map((c) => [c.agent.id, c])),
    emptyDesks,
    bounds: room,
    roomTop: room.wallH,
    pickables: chars.map((c) => c.hit),
    setBoard(key, lines) { boards.get(key)?.draw(lines); },
    update(dt, t) {
      // Paling banyak dua karakter di luar meja sekaligus; yang lain tetap mengetik di kursinya.
      const away = chars.filter((c) => c.routine !== 'seated').length;
      for (const c of chars) {
        c.roams = c.routine === 'seated' ? away < MAX_AWAY : c.roams;
        c.update(dt, t);
      }
    },
  };
}

