import * as THREE from 'three';
import { AGENTS, DIVISIONS, agentsOf } from '../shared/roster.js';
import { box, mat, createCharacter } from './character.js';
import * as F from './furniture.js';
import { roomCells, floorGap } from './layout.js';

export const ROOM_W = 10;
export const ROOM_D = 8;
export const PITCH_X = 12.5;
export const PITCH_Z = 10.5;
export const WALL_H = 3.6;
const FLOOR_TOP = 0.1;

function tint(hex, amount) {
  const c = new THREE.Color(hex);
  c.offsetHSL(0, 0, amount);
  return `#${c.getHexString()}`;
}

function makeSign(text, color) {
  const canvas = document.createElement('canvas');
  canvas.width = 1024;
  canvas.height = 192;
  const ctx = canvas.getContext('2d');
  ctx.fillStyle = color;
  ctx.fillRect(0, 0, 1024, 192);
  ctx.fillStyle = 'rgba(255,255,255,0.18)';
  ctx.fillRect(0, 150, 1024, 42);
  ctx.fillStyle = '#ffffff';
  let size = 92;
  do {
    ctx.font = `800 ${size}px system-ui, -apple-system, "Segoe UI", sans-serif`;
    size -= 4;
  } while (size > 40 && ctx.measureText(text.toUpperCase()).width > 960);
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  ctx.fillText(text.toUpperCase(), 512, 88);
  const tex = new THREE.CanvasTexture(canvas);
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.anisotropy = 4;
  return new THREE.Mesh(new THREE.PlaneGeometry(6.2, 1.16), new THREE.MeshBasicMaterial({ map: tex }));
}

// Papan laporan: kanvas yang digambar ulang saat laporan lantai dimuat.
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

function place(parent, obj, x, y, z, ry = 0) {
  obj.position.set(x, y, z);
  obj.rotation.y = ry;
  parent.add(obj);
  return obj;
}

function buildShell(inner, color, title, w = ROOM_W, d = ROOM_D) {
  const wall = tint(color, 0.36);
  const trim = tint(color, -0.08);
  const floor = tint(color, 0.42);

  inner.add(box(w, 0.2, d, floor, 0, -FLOOR_TOP, 0));

  // dinding belakang & kiri
  inner.add(box(w + 0.3, WALL_H, 0.3, wall, 0, WALL_H / 2, -d / 2 - 0.15));
  inner.add(box(0.3, WALL_H, d + 0.3, wall, -w / 2 - 0.15, WALL_H / 2, 0));
  inner.add(box(w + 0.3, 0.14, 0.34, trim, 0, WALL_H + 0.07, -d / 2 - 0.15));
  inner.add(box(0.34, 0.14, d + 0.3, trim, -w / 2 - 0.15, WALL_H + 0.07, 0));
  inner.add(box(w, 0.22, 0.05, trim, 0, 0.11, -d / 2 + 0.03));
  inner.add(box(0.05, 0.22, d, trim, -w / 2 + 0.03, 0.11, 0));

  // dinding rendah depan (ada pintu) & kanan
  const seg = w / 2 - 1;
  inner.add(box(seg, 0.5, 0.2, wall, -(1 + seg / 2), 0.25, d / 2 + 0.1));
  inner.add(box(seg, 0.5, 0.2, wall, 1 + seg / 2, 0.25, d / 2 + 0.1));
  inner.add(box(0.2, 0.5, d + 0.2, wall, w / 2 + 0.1, 0.25, 0.1));
  inner.add(box(2.0, 0.04, 0.9, '#3b4252', 0, 0.02, d / 2 + 0.1));

  // papan nama divisi
  inner.add(box(6.4, 1.32, 0.08, trim, 0, 3.0, -d / 2 + 0.04));
  place(inner, makeSign(title, tint(color, -0.14)), 0, 3.0, -d / 2 + 0.1);

  // jendela di dinding kiri
  place(inner, F.windowPane(1.6, 1.3), -w / 2 + 0.03, 2.0, -1.4, Math.PI / 2);
  place(inner, F.windowPane(1.6, 1.3), -w / 2 + 0.03, 2.0, 1.8, Math.PI / 2);
}

function addSeat(inner, chars, agent, x, z, opts) {
  const { deskW, deskD, color, index, laptopColor } = opts;
  const chairColor = tint(color, -0.18);
  place(inner, F.chair(chairColor), x, 0, z);
  const deskGroup = place(inner, F.desk(deskW, deskD), x, 0, z + deskD / 2 + 0.35);
  place(deskGroup, F.laptop(laptopColor), 0, 0, -0.2);
  place(deskGroup, F.mug(['#ffffff', '#ffd68a', '#cde8ff', '#f7c6d9'][index % 4]), deskW / 2 - 0.4, 0, 0.1);
  if (agent.leader) {
    deskGroup.add(box(0.5, 0.1, 0.04, color, -deskW / 2 + 0.55, 0.96, deskD / 2 - 0.12));
  }
  const ch = createCharacter(agent, color, index);
  ch.setHome(x, 0, z);
  inner.add(ch.root);
  chars.push(ch);
  return { ch, deskGroup };
}

function buildDivisionRoom(div, cell, parent, chars) {
  const room = new THREE.Group();
  const cx = cell.col * PITCH_X;
  const cz = cell.row * PITCH_Z;
  room.position.set(cx, 0, cz);
  const inner = new THREE.Group();
  inner.position.y = FLOOR_TOP;
  room.add(inner);

  buildShell(inner, div.color, div.name);
  { const rug = F.rug(5.2, 3.2, tint(div.color, 0.3)); rug.position.set(0, 0.0, 1.0); inner.add(rug); }

  const members = agentsOf(div.id);
  const spacing = 4.25;
  members.forEach((agent, index) => {
    const x = (index - (members.length - 1) / 2) * spacing;
    const z = agent.leader ? -2.2 : -1.6;
    const { ch } = addSeat(inner, chars, agent, x, z, {
      deskW: 2.4, deskD: 1.3, color: div.color, index, laptopColor: tint(div.color, 0.32),
    });
    ch.roams = members.length === 1 && !agent.leader;
    ch.roamPath = [[2.2, z], [2.2, 2.8]];
  });
  place(inner, F.clock(), 0, 1.75, -ROOM_D / 2 + 0.05);
  place(inner, F.plant(1), -4.3, 0, 3.3);
  place(inner, F.plant(1.1), 4.3, 0, 3.3);

  place(inner, F.whiteboard(2.4, 1.2), -3.3, 1.9, -ROOM_D / 2 + 0.06);
  place(inner, F.bookshelf(2.0, 2.0), 3.5, 0, -3.6);
  parent.add(room);
  return { id: div.id, name: div.name, level: 1, center: new THREE.Vector3(cx, 0, cz), w: ROOM_W, d: ROOM_D, members: members.map((a) => a.name), group: room };
}

function addBase(parent, bounds, color, edgeColor) {
  const baseW = bounds.maxX - bounds.minX + 3;
  const baseD = bounds.maxZ - bounds.minZ + 3;
  const centerX = (bounds.minX + bounds.maxX) / 2;
  const centerZ = (bounds.minZ + bounds.maxZ) / 2;
  const base = box(baseW, .4, baseD, color, centerX, -.3, centerZ);
  base.castShadow = false;
  parent.add(base);
  const edge = box(baseW + 1.2, .3, baseD + 1.2, edgeColor, centerX, -.55, centerZ);
  edge.castShadow = false;
  parent.add(edge);
}

// Kios laporan berdiri di sel kosong lantai 1.
function buildKiosk(parent, x, z, color) {
  const group = new THREE.Group();
  group.position.set(x, FLOOR_TOP, z);
  group.add(box(0.3, 2.2, 0.3, '#3b4252', 0, 1.1, 0));
  group.add(box(4.4, 2.5, 0.16, tint(color, -0.1), 0, 2.9, 0));
  const board = makeBoard(4.1, 2.2, color);
  place(group, board.mesh, 0, 2.9, 0.09);
  place(group, F.plant(0.9), -2.6, 0, 0.4);
  parent.add(group);
  return board;
}

// Lantai 2: ruang Operations & Performance. Agen Operations berjalan di Hermes, bukan di roster Rust ini.
function buildOperationsFloor(parent, floor, center) {
  const W = 22;
  const D = 13;
  const room = new THREE.Group();
  room.position.set(center.x, 0, center.z);
  const inner = new THREE.Group();
  inner.position.y = FLOOR_TOP;
  room.add(inner);
  buildShell(inner, floor.color, floor.name, W, D);
  const board = makeBoard(6.4, 2.1, floor.color);
  inner.add(box(6.7, 2.4, 0.08, tint(floor.color, -0.12), -6.6, 1.5, -D / 2 + 0.04));
  place(inner, board.mesh, -6.6, 1.5, -D / 2 + 0.1);
  { const rug = F.rug(9, 4, tint(floor.color, 0.3)); rug.position.set(0, 0, 1.6); inner.add(rug); }
  [-6, -2, 2, 6].forEach((x, index) => {
    const z = index % 2 ? -0.6 : 0.4;
    place(inner, F.chair(tint(floor.color, -0.18)), x, 0, z + 1.6);
    const desk = place(inner, F.desk(2.4, 1.3), x, 0, z + 1.6 + 1.0);
    place(desk, F.laptop(tint(floor.color, 0.32)), 0, 0, -0.2);
    place(desk, F.paperStack(), 0.8, 0, 0.1);
  });
  place(inner, F.chartWall(3.4, 1.9), 6.4, 1.6, -D / 2 + 0.06);
  place(inner, F.filingCabinet(), 9.6, 0, -5.4);
  place(inner, F.coffeeMachine(), -9.8, 0, 5.2);
  place(inner, F.sofa(2.6, tint(floor.color, -0.05)), 7.6, 0, 4.8, Math.PI);
  place(inner, F.table(1.4, 0.8), 7.6, 0, 3.4);
  place(inner, F.plant(1.2), -9.9, 0, -5.4);
  place(inner, F.plant(1), 10, 0, 5.6);
  place(inner, F.clock(), 3.9, 1.75, -D / 2 + 0.05);
  // Karakter Operations memakai komponen karakter yang sama dengan lantai 1, duduk di meja kedua.
  let character = null;
  if (floor.character) {
    character = createCharacter(floor.character, floor.color, 1);
    character.setHome(-2, 0, 1.0);
    inner.add(character.root);
  }
  parent.add(room);
  return {
    board,
    character,
    room: { id: floor.room, name: floor.name, level: floor.level, center: room.position.clone(), w: W, d: D, members: floor.character ? [floor.character.name] : [], group: room },
  };
}

// Lantai yang tidak difokuskan diredupkan dengan memudarkan warna materialnya ke warna latar.
// Material three.js dipakai bersama (cache), jadi tiap lantai mendapat salinannya sendiri.
const FADE = new THREE.Color('#edf1e9');
function ownMaterials(group) {
  const copies = new Map();
  group.traverse((object) => {
    if (!object.isMesh || !object.material || object.material.visible === false) return;
    if (!copies.has(object.material)) {
      const copy = object.material.clone();
      copy.userData.base = copy.color.clone();
      copies.set(object.material, copy);
    }
    object.material = copies.get(object.material);
  });
  const list = [...copies.values()];
  let current = 0;
  return (amount) => {
    if (Math.abs(amount - current) < 0.002) return;
    current = amount;
    for (const m of list) m.color.copy(m.userData.base).lerp(FADE, amount);
  };
}

// Volume tak terlihat untuk raycast: per ruang (label lengkap saat hover) dan per lantai (fokus).
const pickMat = new THREE.MeshBasicMaterial({ visible: false });
function volume(parent, b, y0, y1, data) {
  const mesh = new THREE.Mesh(new THREE.BoxGeometry(b.maxX - b.minX, y1 - y0, b.maxZ - b.minZ), pickMat);
  mesh.position.set((b.minX + b.maxX) / 2, (y0 + y1) / 2, (b.minZ + b.maxZ) / 2);
  mesh.userData = data;
  parent.add(mesh);
  return mesh;
}
const roomBounds = (r) => ({ minX: r.center.x - r.w / 2 - 0.3, maxX: r.center.x + r.w / 2 + 0.3, minZ: r.center.z - r.d / 2 - 0.3, maxZ: r.center.z + r.d / 2 + 0.3 });

// Garis bantu putus-putus di sudut kiri, belakang, dan kanan: dua lantai terbaca sebagai satu gedung.
function addRisers(parent, b, top, color) {
  const material = new THREE.LineDashedMaterial({ color, dashSize: 0.7, gapSize: 0.5, transparent: true, opacity: 0.7 });
  for (const [x, z] of [[b.minX - 2.1, b.maxZ + 2.1], [b.minX - 2.1, b.minZ - 2.1], [b.maxX + 2.1, b.minZ - 2.1]]) {
    const line = new THREE.Line(new THREE.BufferGeometry().setFromPoints([new THREE.Vector3(x, -0.4, z), new THREE.Vector3(x, top - 0.7, z)]), material);
    line.computeLineDistances();
    parent.add(line);
  }
}

// scenes: { lower, upper }. Tiap lantai punya scene dan cahaya sendiri supaya bayangan lantai 2 tidak jatuh di lantai 1.
export function buildOffice(scenes, floors) {
  const chars = [];
  const rooms = new Map();
  const [first, second] = floors;
  const ground = new THREE.Group();
  scenes.lower.add(ground);

  const cells = roomCells(DIVISIONS);
  DIVISIONS.forEach((division) => rooms.set(division.id, buildDivisionRoom(division, cells.get(division.id), ground, chars)));
  const centers = [...rooms.values()].map((room) => room.center);
  // Kios laporan lantai 1 berdiri di sisi kanan, di antara dua baris ruang.
  const kioskX = Math.max(...centers.map((c) => c.x)) + ROOM_W / 2 + 3.2;
  const kioskZ = (Math.min(...centers.map((c) => c.z)) + Math.max(...centers.map((c) => c.z))) / 2;
  const bounds = {
    minX: Math.min(...centers.map((center) => center.x)) - ROOM_W / 2,
    maxX: kioskX + 2.6,
    minZ: Math.min(...centers.map((center) => center.z)) - ROOM_D / 2,
    maxZ: Math.max(...centers.map((center) => center.z)) + ROOM_D / 2,
  };
  addBase(ground, bounds, '#d3dccb', tint(first.color, 0.18));
  const board1 = buildKiosk(ground, kioskX, kioskZ, first.color);
  for (const room of rooms.values()) {
    for (const character of chars.filter((item) => item.agent.division === room.id)) {
      character.worldHome = character.home.clone().add(room.center);
    }
  }
  const middle = new THREE.Vector3((bounds.minX + bounds.maxX) / 2, 0, (bounds.minZ + bounds.maxZ) / 2);

  // Lantai 2 memakai tapak yang sama (pelat gedung) dan diletakkan cukup tinggi agar tampil utuh di atas lantai 1.
  const FLOOR_GAP = floorGap(bounds, bounds, WALL_H + 1, 4.2);
  const upper = new THREE.Group();
  upper.position.y = FLOOR_GAP;
  scenes.upper.add(upper);
  const ops = buildOperationsFloor(upper, second, middle);
  addBase(upper, bounds, '#d0d7de', tint(second.color, 0.2));
  addRisers(scenes.lower, bounds, FLOOR_GAP, '#9aa89c');
  const upperChars = ops.character ? [ops.character] : [];
  if (ops.character) ops.character.worldHome = ops.character.home.clone().add(ops.room.center).setY(FLOOR_GAP);
  rooms.set(ops.room.id, ops.room);

  const levels = new Map([
    [first.level, { level: first.level, name: first.name, color: first.color, group: ground, bounds, y: 0, board: board1, chars }],
    [second.level, { level: second.level, name: second.name, color: second.color, group: upper, bounds, y: FLOOR_GAP, board: ops.board, chars: upperChars }],
  ]);
  for (const item of levels.values()) {
    item.dim = ownMaterials(item.group);
    volume(item.group, item.bounds, -0.6, WALL_H + 1.6, { level: item.level });
  }
  for (const room of rooms.values()) {
    const local = { ...room, center: new THREE.Vector3(room.center.x, 0, room.center.z) };
    volume(levels.get(room.level).group, roomBounds(local), 0, WALL_H + 1.2, { level: room.level, room: room.id });
  }
  const volumes = [...levels.values()].flatMap((item) => item.group.children.filter((c) => c.userData.level));

  const byId = new Map(chars.map((c) => [c.agent.id, c]));
  if (ops.character) byId.set(ops.character.agent.id, ops.character);
  const all = [...chars, ...upperChars];

  return {
    chars,
    byId,
    rooms,
    bounds,
    levels,
    pickables: all.map((c) => c.hit),
    volumes,
    roomTop: WALL_H,
    setBoard(level, lines) { levels.get(level)?.board.draw(lines); },
    update(dt, t) {
      for (const c of all) c.update(dt, t);
    },
  };
}

export { AGENTS, mat };
