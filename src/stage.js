import * as THREE from 'three';
import { buildOffice } from './office.js';
import { FLOORS } from '../shared/roster.js';
import { CAM_DIR as DIR, SCREEN_RIGHT, SCREEN_UP, boxExt, fitScale, placeWindow, unionExt } from './layout.js';

const damp = (cur, target, rate, dt) => cur + (target - cur) * (1 - Math.exp(-rate * dt));
const clamp = (v, a, b) => Math.min(b, Math.max(a, v));

// Kamera isometrik (orthographic). Gedung dua lantai selalu dalam satu tampilan; kamera hanya
// menggeser dan memperbesar ke lantai yang difokuskan. Kanvas hanya mengisi kolom tengah halaman.
const CAM_DIR = new THREE.Vector3(...DIR);
const RIGHT = new THREE.Vector3(...SCREEN_RIGHT);
const UP = new THREE.Vector3(...SCREEN_UP);
const CAM_DIST = 160;
const DIM = 0.62; // seberapa pudar lantai yang tidak difokuskan
const PREVIEW = 0.3; // pudar lantai fokus saat lantai lain di-hover

function addLights(scene, y, small) {
  scene.add(new THREE.HemisphereLight('#ffffff', '#b8c4d8', 1.55));
  const sun = new THREE.DirectionalLight('#fff6e8', 2.1);
  sun.position.set(26, y + 46, 40);
  sun.target.position.set(14, y, 6);
  scene.add(sun.target);
  sun.castShadow = true;
  sun.shadow.mapSize.set(small ? 1024 : 2048, small ? 1024 : 2048);
  const sc = sun.shadow.camera;
  sc.left = -34; sc.right = 34; sc.top = 34; sc.bottom = -34; sc.near = 1; sc.far = 140;
  sun.shadow.bias = -0.0006;
  sun.shadow.normalBias = 0.03;
  scene.add(sun);
}

export function createStage(canvas) {
  const renderer = new THREE.WebGLRenderer({ canvas, antialias: true, alpha: true, powerPreference: 'high-performance' });
  const small = Math.min(window.innerWidth, window.innerHeight) < 600;
  renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = THREE.PCFSoftShadowMap;
  renderer.autoClear = false;

  // Tiap lantai punya scene dan cahaya sendiri supaya bayangan lantai 2 tidak jatuh di lantai 1.
  const scenes = { lower: new THREE.Scene(), upper: new THREE.Scene() };
  const camera = new THREE.OrthographicCamera(-10, 10, 10, -10, -50, 600);
  const office = buildOffice(scenes, FLOORS);
  addLights(scenes.lower, 0, small);
  addLights(scenes.upper, office.levels.get(FLOORS[1].level).y, small);

  // Bentang layar per lantai (unit dunia di bidang layar), termasuk alas dan label di atas dinding.
  const extents = new Map([...office.levels.values()].map(({ level, bounds: b, y }) => [level, boxExt({
    minX: b.minX - 2.2, maxX: b.maxX + 2.2, minZ: b.minZ - 2.2, maxZ: b.maxZ + 2.2, y0: y - 0.7, y1: y + office.roomTop + 1.6,
  })]));
  const allExt = unionExt([...extents.values()]);

  // cincin penanda karakter terpilih
  const ring = new THREE.Mesh(
    new THREE.RingGeometry(0.62, 0.82, 40),
    new THREE.MeshBasicMaterial({ color: '#4f7cff', transparent: true, opacity: 0.9, side: THREE.DoubleSide, depthWrite: false }),
  );
  ring.rotation.x = -Math.PI / 2;
  ring.visible = false;
  ring.renderOrder = 2;
  scenes.upper.add(ring);
  let ringTarget = null;
  const ringPos = new THREE.Vector3();

  // ---------- state kamera ----------
  // (x, y): titik pusat di bidang layar (unit dunia); scale: piksel per unit dunia.
  const cam = { x: 0, y: 0, gx: 0, gy: 0, scale: 1, goalScale: 1, min: 0.5, max: 200 };
  let focused = FLOORS[0].level;
  let hovered = null;
  const dims = new Map([...office.levels.keys()].map((level) => [level, 0]));

  let W = 1;
  let H = 1;
  function frameFor(level) {
    const part = extents.get(level);
    const pad = Math.min(28, W * 0.04);
    const whole = fitScale(allExt, W, H, pad);
    // Lantai fokus tampil utuh dan lebih besar; jendela digeser supaya lantai lain tetap terlihat.
    const scale = Math.min(fitScale(part, W, H, pad), whole * 1.12);
    return {
      scale,
      x: placeWindow(allExt.minX, allExt.maxX, part.minX, part.maxX, W / scale, pad / scale),
      y: placeWindow(allExt.minY, allExt.maxY, part.minY, part.maxY, H / scale, pad / scale),
      whole,
    };
  }
  function focusFloor(level, instant = false) {
    if (!extents.has(level)) return;
    focused = level;
    const f = frameFor(level);
    cam.gx = f.x; cam.gy = f.y; cam.goalScale = f.scale;
    cam.min = f.whole * 0.8; cam.max = f.whole * 4;
    if (instant) { cam.x = f.x; cam.y = f.y; cam.scale = f.scale; }
  }

  const resize = () => {
    const w = canvas.clientWidth || window.innerWidth;
    const h = canvas.clientHeight || window.innerHeight;
    if (w === W && h === H) return;
    W = w; H = h;
    renderer.setSize(W, H, false);
    focusFloor(focused, true);
  };
  resize();
  new ResizeObserver(resize).observe(canvas);
  cam.scale *= 0.7; // intro: zoom-in halus

  function applyCamera() {
    const hw = W / 2 / cam.scale;
    const hh = H / 2 / cam.scale;
    camera.left = -hw; camera.right = hw; camera.top = hh; camera.bottom = -hh;
    const target = new THREE.Vector3().addScaledVector(RIGHT, cam.x).addScaledVector(UP, cam.y);
    camera.position.copy(target).addScaledVector(CAM_DIR, CAM_DIST);
    camera.lookAt(target);
    camera.updateProjectionMatrix();
    camera.updateMatrixWorld();
  }

  // ---------- input: geser, zoom, klik, hover ----------
  const pointers = new Map();
  let drag = null;
  let pinch = null;
  const ray = new THREE.Raycaster();
  const ndc = new THREE.Vector2();
  const listeners = { click: [], hover: [] };
  const targets = [...office.pickables, ...office.volumes];
  const levelOfHit = new Map([...office.levels.values()].flatMap((l) => l.chars.map((c) => [c.hit, l.level])));

  // Hasil: { agentId, room, level } (bisa null). Karakter menang atas ruang, ruang atas lantai.
  function pick(cx, cy) {
    const r = canvas.getBoundingClientRect();
    ndc.set(((cx - r.left) / r.width) * 2 - 1, -((cy - r.top) / r.height) * 2 + 1);
    ray.setFromCamera(ndc, camera);
    const hits = ray.intersectObjects(targets, false);
    const agent = hits.find((h) => h.object.userData.agentId);
    const room = hits.find((h) => h.object.userData.room);
    const floor = hits.find((h) => h.object.userData.level);
    return {
      agentId: agent?.object.userData.agentId ?? null,
      room: room?.object.userData.room ?? null,
      level: (agent && levelOfHit.get(agent.object)) ?? room?.object.userData.level ?? floor?.object.userData.level ?? null,
    };
  }

  const clampGoal = () => {
    cam.gx = clamp(cam.gx, allExt.minX, allExt.maxX);
    cam.gy = clamp(cam.gy, allExt.minY, allExt.maxY);
  };

  canvas.addEventListener('pointerdown', (e) => {
    canvas.setPointerCapture(e.pointerId);
    pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (pointers.size === 1) {
      drag = { lx: e.clientX, ly: e.clientY, moved: 0, t: performance.now() };
    } else if (pointers.size === 2) {
      const [a, b] = [...pointers.values()];
      pinch = { d: Math.hypot(a.x - b.x, a.y - b.y), s: cam.goalScale };
      drag = null;
    }
  });

  canvas.addEventListener('pointermove', (e) => {
    const p = pointers.get(e.pointerId);
    if (p) { p.x = e.clientX; p.y = e.clientY; }
    if (pinch && pointers.size >= 2) {
      const [a, b] = [...pointers.values()];
      cam.goalScale = clamp(pinch.s * (Math.hypot(a.x - b.x, a.y - b.y) / pinch.d), cam.min, cam.max);
      return;
    }
    if (drag && pointers.size === 1) {
      const dx = e.clientX - drag.lx;
      const dy = e.clientY - drag.ly;
      drag.lx = e.clientX;
      drag.ly = e.clientY;
      drag.moved += Math.abs(dx) + Math.abs(dy);
      if (drag.moved > 6) {
        canvas.classList.add('grab');
        cam.gx -= dx / cam.scale;
        cam.gy += dy / cam.scale;
        clampGoal();
      }
      return;
    }
    if (e.pointerType === 'mouse' && !e.buttons) {
      const hit = pick(e.clientX, e.clientY);
      hovered = hit.level;
      canvas.classList.toggle('point', Boolean(hit.agentId || (hit.level && hit.level !== focused)));
      listeners.hover.forEach((fn) => fn(hit));
    }
  });

  const endPointer = (e) => {
    const was = drag;
    pointers.delete(e.pointerId);
    if (pointers.size < 2) pinch = null;
    canvas.classList.remove('grab');
    if (pointers.size === 0) {
      drag = null;
      if (was && was.moved <= 6 && performance.now() - was.t < 600 && e.type === 'pointerup') {
        const hit = pick(e.clientX, e.clientY);
        listeners.click.forEach((fn) => fn(hit, e));
      }
    }
  };
  canvas.addEventListener('pointerup', endPointer);
  canvas.addEventListener('pointercancel', endPointer);
  canvas.addEventListener('pointerleave', () => {
    hovered = null;
    listeners.hover.forEach((fn) => fn({ agentId: null, room: null, level: null }));
  });

  canvas.addEventListener(
    'wheel',
    (e) => {
      e.preventDefault();
      const unit = e.deltaMode === 1 ? 16 : 1;
      cam.goalScale = clamp(cam.goalScale * Math.exp(-e.deltaY * unit * 0.0016), cam.min, cam.max);
    },
    { passive: false },
  );

  // ---------- loop ----------
  const clock = new THREE.Clock();
  const frameHooks = [];
  let elapsed = 0;
  let frames = 0;

  function frame() {
    const dt = Math.min(clock.getDelta(), 0.05);
    elapsed += dt;

    cam.x = damp(cam.x, cam.gx, 5.5, dt);
    cam.y = damp(cam.y, cam.gy, 5.5, dt);
    cam.scale = damp(cam.scale, cam.goalScale, 5, dt);

    // Sorot: lantai fokus penuh warna, lantai lain pudar. Hover pada lantai lain memberi pratinjau.
    const preview = hovered && hovered !== focused;
    for (const [level, item] of office.levels) {
      const goal = level === focused ? (preview ? PREVIEW : 0) : (preview && level === hovered ? 0.12 : DIM);
      const value = damp(dims.get(level), goal, 7, dt);
      dims.set(level, value);
      item.dim(value);
    }

    office.update(dt, elapsed);

    if (ringTarget) {
      ring.visible = true;
      ringTarget.root.getWorldPosition(ringPos);
      ring.position.set(ringPos.x, ringPos.y + 0.04, ringPos.z);
      const s = 1 + Math.sin(elapsed * 3.2) * 0.07;
      ring.scale.set(s, s, s);
    } else {
      ring.visible = false;
    }

    applyCamera();
    renderer.clear();
    renderer.render(scenes.lower, camera);
    renderer.render(scenes.upper, camera);
    frameHooks.forEach((fn) => fn(dt, elapsed));
    frames += 1;
    requestAnimationFrame(frame);
  }
  applyCamera();
  requestAnimationFrame(frame);

  const projected = new THREE.Vector3();
  return {
    office,
    camera,
    renderer,
    get size() { return { w: W, h: H }; },
    // piksel per unit dunia: tag memakainya untuk memutuskan label mana yang muat
    get scale() { return cam.scale; },
    get frames() { return frames; },
    get floor() { return focused; },
    focusFloor,
    pick,
    // Titik dunia → koordinat kanvas (px).
    project(v) {
      projected.copy(v).project(camera);
      const x = (projected.x * 0.5 + 0.5) * W;
      const y = (-projected.y * 0.5 + 0.5) * H;
      return { x, y, visible: x > -60 && x < W + 60 && y > -40 && y < H + 40 };
    },
    setRing(char, color) {
      ringTarget = char;
      if (char) ring.material.color.set(color);
    },
    onClick: (fn) => listeners.click.push(fn),
    onHover: (fn) => listeners.hover.push(fn),
    onFrame: (fn) => frameHooks.push(fn),
  };
}
