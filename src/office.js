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
  ctx.font = '800 92px system-ui, -apple-system, "Segoe UI", sans-serif';
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  ctx.fillText(text.toUpperCase(), 512, 88);
  const tex = new THREE.CanvasTexture(canvas);
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.anisotropy = 4;
  return new THREE.Mesh(new THREE.PlaneGeometry(4.6, 0.86), new THREE.MeshBasicMaterial({ map: tex }));
}

function place(parent, obj, x, y, z, ry = 0) {
  obj.position.set(x, y, z);
  obj.rotation.y = ry;
  parent.add(obj);
  return obj;
}

function buildShell(inner, color, title) {
  const wall = tint(color, 0.36);
  const trim = tint(color, -0.08);
  const floor = tint(color, 0.42);

  inner.add(box(ROOM_W, 0.2, ROOM_D, floor, 0, -FLOOR_TOP, 0));

  // dinding belakang & kiri
  inner.add(box(ROOM_W + 0.3, WALL_H, 0.3, wall, 0, WALL_H / 2, -ROOM_D / 2 - 0.15));
  inner.add(box(0.3, WALL_H, ROOM_D + 0.3, wall, -ROOM_W / 2 - 0.15, WALL_H / 2, 0));
  inner.add(box(ROOM_W + 0.3, 0.14, 0.34, trim, 0, WALL_H + 0.07, -ROOM_D / 2 - 0.15));
  inner.add(box(0.34, 0.14, ROOM_D + 0.3, trim, -ROOM_W / 2 - 0.15, WALL_H + 0.07, 0));
  inner.add(box(ROOM_W, 0.22, 0.05, trim, 0, 0.11, -ROOM_D / 2 + 0.03));
  inner.add(box(0.05, 0.22, ROOM_D, trim, -ROOM_W / 2 + 0.03, 0.11, 0));

  // dinding rendah depan (ada pintu) & kanan
  const seg = ROOM_W / 2 - 1;
  inner.add(box(seg, 0.5, 0.2, wall, -(1 + seg / 2), 0.25, ROOM_D / 2 + 0.1));
  inner.add(box(seg, 0.5, 0.2, wall, 1 + seg / 2, 0.25, ROOM_D / 2 + 0.1));
  inner.add(box(0.2, 0.5, ROOM_D + 0.2, wall, ROOM_W / 2 + 0.1, 0.25, 0.1));
  inner.add(box(2.0, 0.04, 0.9, '#3b4252', 0, 0.02, ROOM_D / 2 + 0.1));

  // papan nama divisi
  inner.add(box(4.8, 1.0, 0.08, trim, 0, 3.0, -ROOM_D / 2 + 0.04));
  place(inner, makeSign(title, tint(color, -0.02)), 0, 3.0, -ROOM_D / 2 + 0.1);

  // jendela di dinding kiri
  place(inner, F.windowPane(1.6, 1.3), -ROOM_W / 2 + 0.03, 2.0, -1.4, Math.PI / 2);
  place(inner, F.windowPane(1.6, 1.3), -ROOM_W / 2 + 0.03, 2.0, 1.8, Math.PI / 2);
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

function buildDivisionRoom(div, scene, chars) {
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
  scene.add(room);
  return { id: div.id, center: new THREE.Vector3(cx, 0, cz), group: room };
}

export function buildOffice(scene) {
  const chars = [];
  const rooms = new Map();

  DIVISIONS.forEach((division) => rooms.set(division.id, buildDivisionRoom(division, scene, chars)));
  const centers = [...rooms.values()].map((room) => room.center);
  const bounds = {
    minX: Math.min(...centers.map((center) => center.x)) - ROOM_W / 2,
    maxX: Math.max(...centers.map((center) => center.x)) + ROOM_W / 2,
    minZ: Math.min(...centers.map((center) => center.z)) - ROOM_D / 2,
    maxZ: Math.max(...centers.map((center) => center.z)) + ROOM_D / 2,
  };
  const baseW = bounds.maxX - bounds.minX + 3;
  const baseD = bounds.maxZ - bounds.minZ + 3;
  const centerX = (bounds.minX + bounds.maxX) / 2;
  const centerZ = (bounds.minZ + bounds.maxZ) / 2;
  const base = box(baseW, .4, baseD, '#d1d8c7', centerX, -.3, centerZ);
  base.castShadow = false;
  scene.add(base);
  const edge = box(baseW + 1.2, .3, baseD + 1.2, '#a5b39e', centerX, -.55, centerZ);
  edge.castShadow = false;
  scene.add(edge);
  // Fokus memakai koordinat dunia. Animasi karakter tetap memakai kursi lokal.
  for (const room of rooms.values()) {
    for (const character of chars.filter((item) => item.agent.division === room.id)) {
      character.worldHome = character.home.clone().add(room.center);
    }
  }

  const byId = new Map(chars.map((c) => [c.agent.id, c]));
  const pickables = chars.map((c) => c.hit);

  return {
    chars,
    byId,
    rooms,
    pickables,
    bounds,
    update(dt, t) {
      for (const c of chars) c.update(dt, t);
    },
  };
}

export { AGENTS, mat };
