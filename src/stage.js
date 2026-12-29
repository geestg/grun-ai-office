import * as THREE from 'three';
import { buildOffice } from './office.js';
import { CAM_DIR as DIR, SCREEN_RIGHT, SCREEN_UP, boxExt, fitScale, signCorners } from './layout.js';

const damp = (cur, target, rate, dt) => cur + (target - cur) * (1 - Math.exp(-rate * dt));
const clamp = (v, a, b) => Math.min(b, Math.max(a, v));

// Kamera isometrik (orthographic) untuk satu ruang kantor. Saat dibuka, seluruh ruang dipaskan ke kanvas;
// geser dan scroll tetap bisa. Ukuran kanvas hanya mengikuti jendela: saat panel dibuka atau ditutup, kamera bergeser halus
// ke area bebas (setInsets) tanpa mengubah ukuran renderer.
const CAM_DIR = new THREE.Vector3(...DIR);
const RIGHT = new THREE.Vector3(...SCREEN_RIGHT);
const UP = new THREE.Vector3(...SCREEN_UP);
const CAM_DIST = 160;

export function createStage(canvas, { ops = null } = {}) {
  const renderer = new THREE.WebGLRenderer({ canvas, antialias: true, alpha: true, powerPreference: 'high-performance' });
  const small = Math.min(window.innerWidth, window.innerHeight) < 600;
  // WebGL tanpa GPU (SwiftShader/llvmpipe, mis. laptop tanpa akselerasi atau browser headless): piksel 1:1 dan
  // peta bayangan lebih kecil supaya animasi tetap lancar. Dengan GPU biasa tampilan tidak berubah.
  const gl = renderer.getContext();
  const info = gl.getExtension('WEBGL_debug_renderer_info');
  const software = /swiftshader|llvmpipe|software/i.test(String(info ? gl.getParameter(info.UNMASKED_RENDERER_WEBGL) : ''));
  renderer.setPixelRatio(software ? 1 : Math.min(window.devicePixelRatio || 1, 2));
  renderer.shadowMap.enabled = true;
  canvas.dataset.renderer = software ? 'software' : 'gpu';
  renderer.shadowMap.type = THREE.PCFSoftShadowMap;

  const scene = new THREE.Scene();
  const camera = new THREE.OrthographicCamera(-10, 10, 10, -10, -50, 600);

  scene.add(new THREE.HemisphereLight('#ffffff', '#b8c4d8', 1.55));
  const sun = new THREE.DirectionalLight('#fff6e8', 2.1);
  sun.position.set(14, 46, 30);
  sun.castShadow = true;
  const shadowSize = small || software ? 1024 : 2048;
  sun.shadow.mapSize.set(shadowSize, shadowSize);
  const sc = sun.shadow.camera;
  sc.left = -34; sc.right = 34; sc.top = 34; sc.bottom = -34; sc.near = 1; sc.far = 140;
  sun.shadow.bias = -0.0006;
  sun.shadow.normalBias = 0.03;
  scene.add(sun);

  const office = buildOffice(scene, ops);
  const b = office.bounds;
  // Bentang layar ruang: alas, dinding, dan ruang untuk tag nama di atas kepala.
  const ext = boxExt({ minX: b.minX - 1.4, maxX: b.maxX + 1.4, minZ: b.minZ - 1.4, maxZ: b.maxZ + 1.4, y0: -0.6, y1: b.wallH + 0.6 });
  const center = { x: (ext.minX + ext.maxX) / 2, y: (ext.minY + ext.maxY) / 2 };

  // cincin penanda karakter terpilih
  const ring = new THREE.Mesh(
    new THREE.RingGeometry(0.62, 0.82, 40),
    new THREE.MeshBasicMaterial({ color: '#4f7cff', transparent: true, opacity: 0.9, side: THREE.DoubleSide, depthWrite: false }),
  );
  ring.rotation.x = -Math.PI / 2;
  ring.renderOrder = 2;
  scene.add(ring);
  let ringTarget = null;
  // Cincin muncul sekali saat karakter dipilih, lalu diam. Selalu ikut digambar (transparan) supaya
  // klik pertama tidak menunggu kompilasi shader.
  let ringIn = 0;
  const ringPos = new THREE.Vector3();

  // (x, y): pusat pandangan di bidang layar (unit dunia); scale: piksel per unit dunia.
  const cam = { x: center.x, y: center.y, gx: center.x, gy: center.y, scale: 1, goalScale: 1, fit: 1, ox: 0, oy: 0 }; // (ox, oy): titik tengah area bebas, px kanvas
  let W = 0;
  let H = 0;
  const inset = { right: 0, bottom: 0 };
  const free = () => ({ w: Math.max(W - inset.right, 1), h: Math.max(H - inset.bottom, 1) });
  const calm = matchMedia('(prefers-reduced-motion: reduce)');
  function fitRoom(instant = false) {
    const { w, h } = free();
    cam.fit = fitScale(ext, w, h, Math.min(24, w * 0.03));
    cam.gx = center.x;
    cam.gy = center.y;
    cam.goalScale = cam.fit;
    if (instant) { cam.x = cam.gx; cam.y = cam.gy; cam.scale = cam.fit; cam.ox = w / 2; cam.oy = h / 2; }
  }
  const resize = () => {
    const w = canvas.clientWidth || window.innerWidth;
    const h = canvas.clientHeight || window.innerHeight;
    if (w === W && h === H) return;
    const first = W === 0;
    W = w; H = h;
    renderer.setSize(W, H, false);
    fitRoom(!first);
    if (first) { cam.scale = cam.fit * 0.8; cam.x = cam.gx; cam.y = cam.gy; cam.ox = W / 2; cam.oy = H / 2; } // intro: zoom-in halus
  };
  resize();
  new ResizeObserver(resize).observe(canvas);

  function applyCamera() {
    camera.left = -cam.ox / cam.scale;
    camera.right = (W - cam.ox) / cam.scale;
    camera.top = cam.oy / cam.scale;
    camera.bottom = (cam.oy - H) / cam.scale;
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

  function pick(cx, cy) {
    const r = canvas.getBoundingClientRect();
    ndc.set(((cx - r.left) / r.width) * 2 - 1, -((cy - r.top) / r.height) * 2 + 1);
    ray.setFromCamera(ndc, camera);
    const hits = ray.intersectObjects(office.pickables, false);
    return hits.length ? hits[0].object.userData.agentId : null;
  }
  const clampGoal = () => {
    cam.gx = clamp(cam.gx, ext.minX, ext.maxX);
    cam.gy = clamp(cam.gy, ext.minY, ext.maxY);
  };

  canvas.addEventListener('pointerdown', (e) => {
    canvas.setPointerCapture(e.pointerId);
    pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (pointers.size === 1) {
      drag = { lx: e.clientX, ly: e.clientY, moved: 0, t: performance.now() };
    } else if (pointers.size === 2) {
      const [a, c] = [...pointers.values()];
      pinch = { d: Math.hypot(a.x - c.x, a.y - c.y), s: cam.goalScale };
      drag = null;
    }
  });
  canvas.addEventListener('pointermove', (e) => {
    const p = pointers.get(e.pointerId);
    if (p) { p.x = e.clientX; p.y = e.clientY; }
    if (pinch && pointers.size >= 2) {
      const [a, c] = [...pointers.values()];
      cam.goalScale = clamp(pinch.s * (Math.hypot(a.x - c.x, a.y - c.y) / pinch.d), cam.fit * 0.85, cam.fit * 4);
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
      const id = pick(e.clientX, e.clientY);
      canvas.classList.toggle('point', Boolean(id));
      listeners.hover.forEach((fn) => fn(id));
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
        const id = pick(e.clientX, e.clientY);
        listeners.click.forEach((fn) => fn(id, e));
      }
    }
  };
  canvas.addEventListener('pointerup', endPointer);
  canvas.addEventListener('pointercancel', endPointer);
  canvas.addEventListener('pointerleave', () => listeners.hover.forEach((fn) => fn(null)));
  canvas.addEventListener('wheel', (e) => {
    e.preventDefault();
    const unit = e.deltaMode === 1 ? 16 : 1;
    cam.goalScale = clamp(cam.goalScale * Math.exp(-e.deltaY * unit * 0.0016), cam.fit * 0.85, cam.fit * 4);
  }, { passive: false });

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
    const area = free();
    cam.ox = damp(cam.ox, area.w / 2, 5.5, dt);
    cam.oy = damp(cam.oy, area.h / 2, 5.5, dt);
    office.update(dt, elapsed);
    if (ringTarget) {
      ringTarget.root.getWorldPosition(ringPos);
      ring.position.set(ringPos.x, ringPos.y + 0.04, ringPos.z);
    }
    const ringGoal = ringTarget ? 1 : 0;
    ringIn = calm.matches ? ringGoal : damp(ringIn, ringGoal, 14, dt);
    ring.scale.setScalar(0.7 + ringIn * 0.3);
    ring.material.opacity = ringIn * 0.9;
    applyCamera();
    renderer.render(scene, camera);
    frameHooks.forEach((fn) => fn(dt, elapsed));
    frames += 1;
    requestAnimationFrame(frame);
  }
  applyCamera();
  requestAnimationFrame(frame);

  const projected = new THREE.Vector3();
  const project = (v) => {
    projected.copy(v).project(camera);
    const x = (projected.x * 0.5 + 0.5) * W;
    const y = (-projected.y * 0.5 + 0.5) * H;
    return { x, y, visible: x > -60 && x < W + 60 && y > -40 && y < H + 40 };
  };
  return {
    office,
    camera,
    renderer,
    get size() { return { w: W, h: H }; },
    get scale() { return cam.scale; },
    get frames() { return frames; },
    pick,
    project,
    // Bagian kanvas (px) di kanan dan bawah yang tertutup panel atau kolom pesan.
    setInsets(right, bottom) {
      if (right === inset.right && bottom === inset.bottom) return;
      Object.assign(inset, { right, bottom });
      fitRoom(calm.matches);
    },
    reset: () => fitRoom(),
    // Kotak layar (px kanvas) dari sudut lantai dan puncak dinding ruang: dipakai uji "ruang terlihat utuh".
    roomBox() {
      const pts = [];
      for (const x of [b.minX, b.maxX]) for (const z of [b.minZ, b.maxZ]) for (const y of [0, b.wallH]) pts.push(project(new THREE.Vector3(x, y, z)));
      return { l: Math.min(...pts.map((p) => p.x)), r: Math.max(...pts.map((p) => p.x)), t: Math.min(...pts.map((p) => p.y)), b: Math.max(...pts.map((p) => p.y)), ...free() };
    },
    // Kotak layar (px kanvas) pelat papan nama tiap zona: dipakai uji "papan tidak tertutup tag nama".
    signBoxes() {
      return office.plan.zones.map((z) => {
        const pts = signCorners(z.sign).map(([x, y, zz]) => project(new THREE.Vector3(x, y, zz)));
        return { id: z.id, l: Math.min(...pts.map((p) => p.x)), r: Math.max(...pts.map((p) => p.x)), t: Math.min(...pts.map((p) => p.y)), b: Math.max(...pts.map((p) => p.y)) };
      });
    },
    setRing(char, color) {
      if (char && char !== ringTarget) ringIn = 0;
      ringTarget = char;
      if (char) ring.material.color.set(color);
    },
    onClick: (fn) => listeners.click.push(fn),
    onHover: (fn) => listeners.hover.push(fn),
    onFrame: (fn) => frameHooks.push(fn),
  };
}
