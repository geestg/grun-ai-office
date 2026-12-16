import * as THREE from 'three';
import { AGENTS, DIVISIONS, agentsOf } from '../shared/roster.js';
import { box, mat, createCharacter } from './character.js';
import * as F from './furniture.js';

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
  return new THREE.Mesh(new THREE.PlaneGeometry(4.6, 0.86), new THREE.MeshBasicMaterial({ map: tex }));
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
  inner.add(box(4.8, 1.0, 0.08, trim, 0, 3.0, -d / 2 + 0.04));
  place(inner, makeSign(title, tint(color, -0.02)), 0, 3.0, -d / 2 + 0.1);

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

function buildDivisionRoom(div, parent, chars) {
  const room = new THREE.Group();
  const cx = (div.col - 1) * PITCH_X;
  const cz = (div.row - 1) * PITCH_Z;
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
  place(inner, F.clock(), 0, 2.3, -ROOM_D / 2 + 0.05);
  place(inner, F.plant(1), -4.3, 0, 3.3);
  place(inner, F.plant(1.1), 4.3, 0, 3.3);

  place(inner, F.whiteboard(2.4, 1.2), -3.3, 1.9, -ROOM_D / 2 + 0.06);
  place(inner, F.bookshelf(2.0, 2.0), 3.5, 0, -3.6);
  parent.add(room);
  return { id: div.id, center: new THREE.Vector3(cx, 0, cz), group: room };
}

function addBase(parent, bounds, color = '#d1d8c7', edgeColor = '#a5b39e') {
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
  inner.add(box(6.7, 2.4, 0.08, tint(floor.color, -0.12), -6.2, 1.5, -D / 2 + 0.04));
  place(inner, board.mesh, -6.2, 1.5, -D / 2 + 0.1);
  { const rug = F.rug(9, 4, tint(floor.color, 0.3)); rug.position.set(0, 0, 1.6); inner.add(rug); }
  [-6, -2, 2, 6].forEach((x, index) => {
    const z = index % 2 ? -0.6 : 0.4;
    place(inner, F.chair(tint(floor.color, -0.18)), x, 0, z + 1.6);
    const desk = place(inner, F.desk(2.4, 1.3), x, 0, z + 1.6 + 1.0);
    place(desk, F.laptop(tint(floor.color, 0.32)), 0, 0, -0.2);
    place(desk, F.paperStack(), 0.8, 0, 0.1);
  });
  place(inner, F.chartWall(3.4, 1.9), 5.6, 1.9, -D / 2 + 0.06);
  place(inner, F.filingCabinet(), 9.6, 0, -5.4);
  place(inner, F.coffeeMachine(), -9.8, 0, 5.2);
  place(inner, F.sofa(2.6, tint(floor.color, -0.05)), 7.6, 0, 4.8, Math.PI);
  place(inner, F.table(1.4, 0.8), 7.6, 0, 3.4);
  place(inner, F.plant(1.2), -9.9, 0, -5.4);
  place(inner, F.plant(1), 10, 0, 5.6);
  place(inner, F.clock(), 3.1, 2.1, -D / 2 + 0.05);
  // Karakter Operations memakai komponen karakter yang sama dengan lantai 1, duduk di meja kedua.
  let character = null;
  if (floor.character) {
    character = createCharacter(floor.character, floor.color, 1);
    character.setHome(-2, 0, 1.0);
    inner.add(character.root);
    character.worldHome = character.home.clone().add(room.position);
  }
  parent.add(room);
  return {
    board,
    character,
    bounds: { minX: center.x - W / 2, maxX: center.x + W / 2, minZ: center.z - D / 2, maxZ: center.z + D / 2 },
  };
}

export const FLOOR_GAP = 7;

export function buildOffice(scene, floors) {
  const chars = [];
  const rooms = new Map();
  const ground = new THREE.Group();
  scene.add(ground);

  DIVISIONS.forEach((division) => rooms.set(division.id, buildDivisionRoom(division, ground, chars)));
  const centers = [...rooms.values()].map((room) => room.center);
  const bounds = {
    minX: Math.min(...centers.map((center) => center.x)) - ROOM_W / 2,
    maxX: Math.max(...centers.map((center) => center.x)) + ROOM_W / 2,
    minZ: Math.min(...centers.map((center) => center.z)) - ROOM_D / 2,
    maxZ: Math.max(...centers.map((center) => center.z)) + ROOM_D / 2,
  };
  addBase(ground, bounds);
  // Fokus memakai koordinat dunia. Animasi karakter tetap memakai kursi lokal.
  for (const room of rooms.values()) {
    for (const character of chars.filter((item) => item.agent.division === room.id)) {
      character.worldHome = character.home.clone().add(room.center);
    }
  }
  const middle = new THREE.Vector3((bounds.minX + bounds.maxX) / 2, 0, (bounds.minZ + bounds.maxZ) / 2);
  const used = new Set(DIVISIONS.map((division) => `${division.row}:${division.col}`));
  const free = [[1, 3], [1, 1], [3, 3]].find(([row, col]) => !used.has(`${row}:${col}`)) ?? [1, 3];
  const [first, second] = floors;

  const levels = new Map();
  levels.set(first.level, {
    level: first.level, group: ground, bounds, y: 0,
    board: buildKiosk(ground, (free[1] - 1) * PITCH_X, (free[0] - 1) * PITCH_Z, first.color),
    chars,
  });
  const upper = new THREE.Group();
  upper.position.y = FLOOR_GAP;
  upper.visible = false;
  scene.add(upper);
  const ops = buildOperationsFloor(upper, second, middle);
  addBase(upper, ops.bounds, '#cfd6dc', '#9eabb6');
  const upperChars = ops.character ? [ops.character] : [];
  levels.set(second.level, { level: second.level, group: upper, bounds: ops.bounds, y: FLOOR_GAP, board: ops.board, chars: upperChars });
  for (const item of levels.values()) item.pickables = item.chars.map((c) => c.hit);

  const byId = new Map(chars.map((c) => [c.agent.id, c]));
  if (ops.character) byId.set(ops.character.agent.id, ops.character);
  const pickables = chars.map((c) => c.hit);
  let active = first.level;

  return {
    chars,
    byId,
    rooms,
    pickables,
    bounds,
    levels,
    get activeFloor() { return active; },
    setFloor(level) {
      if (!levels.has(level)) return;
      active = level;
      for (const item of levels.values()) item.group.visible = item.level === level;
    },
    setBoard(level, lines) { levels.get(level)?.board.draw(lines); },
    update(dt, t) {
      for (const c of levels.get(active).chars) c.update(dt, t);
    },
  };
}

export { AGENTS, mat };
