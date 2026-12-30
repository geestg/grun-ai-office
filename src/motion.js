import { animate } from 'motion';
import Lenis from 'lenis';

// Gerak antarmuka: buka-tutup di tempat, panel, permukaan kaca yang mengembang dari tombolnya, dan angka.
// Teks tidak pernah diskalakan. Dengan prefers-reduced-motion semuanya langsung ke keadaan akhir.
const EASE = [0.22, 1, 0.36, 1];
const OPEN = 0.3;
const CLOSE = 0.2;
const calm = () => matchMedia('(prefers-reduced-motion: reduce)').matches;

// Satu gerak per elemen. Gerak baru menghentikan yang lama, jadi buka-tutup cepat tidak menumpuk animasi.
const running = new WeakMap();
function play(node, keyframes, options, done) {
  halt(node);
  const controls = animate(node, keyframes, { ease: EASE, ...options });
  running.set(node, controls);
  controls.then(() => {
    if (running.get(node) !== controls) return;
    running.delete(node);
    done?.();
  });
}
function halt(node) {
  const controls = running.get(node);
  running.delete(node);
  controls?.stop();
}
function clear(node, ...names) {
  for (const name of names) node.style.removeProperty(name);
}

// ---------- buka dan tutup di tempat ----------
function resize(node, from, show, done) {
  const dim = from ? Number(getComputedStyle(node).opacity) : 0;
  halt(node);
  node.hidden = false;
  node.inert = !show;
  clear(node, 'height', 'overflow', 'opacity');
  const settle = () => { clear(node, 'height', 'overflow', 'opacity'); node.hidden = !show; done?.(); };
  if (calm() || !node.getClientRects().length) { settle(); return; }
  // Laporan panjang tidak menggulung sampai ujungnya: yang di luar layar langsung berada di tempatnya.
  const to = show ? Math.min(node.offsetHeight, from + innerHeight) : 0;
  node.style.overflow = 'clip';
  play(node, { height: [`${Math.min(from, to + innerHeight)}px`, `${to}px`], opacity: [dim, show ? 1 : 0] }, { duration: show ? OPEN : CLOSE }, settle);
}
const heightOf = (node) => (node.hidden ? 0 : node.getBoundingClientRect().height);
export const expand = (node, done) => resize(node, heightOf(node), true, done);
export const collapse = (node, done) => resize(node, heightOf(node), false, done);
// Isi berganti, tingginya mengikuti.
export function swap(node, change) {
  const from = heightOf(node);
  change();
  resize(node, from, true);
}
export function shut(node) {
  halt(node);
  clear(node, 'height', 'overflow', 'opacity');
  node.hidden = true;
}
// Hasil agen yang baru datang.
export function appear(node) {
  if (calm()) return;
  const to = node.offsetHeight;
  node.style.overflow = 'clip';
  play(node, { height: ['0px', `${to}px`], opacity: [0, 1] }, { duration: OPEN }, () => clear(node, 'height', 'overflow', 'opacity'));
}

// Status yang berubah pada laporan yang sama memudar masuk.
export function fade(node) {
  if (!calm()) play(node, { opacity: [0, 1] }, { duration: OPEN }, () => clear(node, 'opacity'));
}

// ---------- panel di samping kantor ----------
export function slide(panel, show) {
  if (show === (panel.dataset.shown === 'true')) return;
  panel.dataset.shown = String(show);
  panel.hidden = false;
  const settle = () => { clear(panel, 'transform', 'opacity'); panel.hidden = !show; };
  if (calm()) { halt(panel); settle(); return; }
  const away = matchMedia('(max-width: 760px)').matches ? 'translate(0px, 16px)' : 'translate(16px, 0px)';
  if (show && !running.has(panel)) Object.assign(panel.style, { transform: away, opacity: '0' });
  play(panel, { transform: show ? 'translate(0px, 0px)' : away, opacity: show ? 1 : 0 }, { duration: show ? OPEN : CLOSE }, settle);
}
// Kolom laporan bergeser ke tempat barunya tanpa menyusun ulang teksnya.
export function glide(node, change) {
  halt(node);
  clear(node, 'transform');
  const before = node.getBoundingClientRect().left;
  change();
  const by = Math.round(before - node.getBoundingClientRect().left);
  if (!by || !node.offsetWidth || calm()) return;
  play(node, { transform: [`translateX(${by}px)`, 'translateX(0px)'] }, { duration: OPEN }, () => clear(node, 'transform'));
}

// ---------- kaca yang mengembang dari tombol pemicu ----------
// Panel berisi .glass (permukaannya) dan .glass-body (isinya). Yang berubah ukuran hanya permukaan dan
// potongan isinya; teks tetap pada ukuran dan tempat akhirnya.
export function createMorph(panel) {
  const glass = panel.querySelector('.glass');
  const body = panel.querySelector('.glass-body');
  let shown = false;
  const settle = () => {
    clear(glass, 'left', 'top', 'width', 'height', 'border-radius', 'opacity');
    clear(body, 'clip-path', 'opacity');
    panel.hidden = !shown;
  };
  const cut = (box, frame) => `inset(${[box.top, frame.width - box.left - box.width, frame.height - box.top - box.height, box.left].map((n) => `${Math.round(n)}px`).join(' ')} round ${box.radius}px)`;
  const pixels = (box) => ({ left: `${box.left}px`, top: `${box.top}px`, width: `${box.width}px`, height: `${box.height}px`, borderRadius: `${box.radius}px` });
  function seed(trigger, frame) {
    const at = trigger?.getBoundingClientRect();
    // Tanpa tombol yang terlihat, kacanya tumbuh dari sudut kanan atas panel.
    if (!at?.width || at.bottom < 0 || at.top > innerHeight) return { left: frame.width - 40, top: 0, width: 40, height: 40, radius: 8 };
    return { left: at.left - frame.left, top: at.top - frame.top, width: at.width, height: at.height, radius: 8 };
  }
  return {
    get shown() { return shown; },
    // `from` dan `to` adalah tombolnya. `change` mengubah tata letak halaman di antara dua pengukuran.
    open(trigger, change) {
      if (shown) return;
      shown = true;
      const moving = running.has(glass);
      const start = trigger?.getBoundingClientRect();
      panel.hidden = false;
      panel.inert = false;
      change?.();
      if (calm()) { halt(glass); halt(body); settle(); return; }
      const frame = panel.getBoundingClientRect();
      const full = { left: 0, top: 0, width: frame.width, height: frame.height, radius: 16 };
      if (!moving) {
        const from = seed(start && { getBoundingClientRect: () => start }, frame);
        Object.assign(glass.style, pixels(from), { opacity: '1' });
        Object.assign(body.style, { clipPath: cut(from, frame), opacity: '0' });
      }
      play(glass, { ...pixels(full), opacity: 1 }, { duration: OPEN + 0.04 }, settle);
      play(body, { clipPath: cut(full, frame), opacity: 1 }, { duration: OPEN + 0.04, opacity: { duration: 0.18, delay: 0.08, ease: 'linear' } });
    },
    close(trigger, { instant = false } = {}) {
      if (!shown) return;
      shown = false;
      panel.inert = true;
      if (instant || calm()) { halt(glass); halt(body); settle(); return; }
      const frame = panel.getBoundingClientRect();
      const to = seed(trigger, frame);
      if (!glass.style.width) {
        const full = { left: 0, top: 0, width: frame.width, height: frame.height, radius: 16 };
        Object.assign(glass.style, pixels(full), { opacity: '1' });
        Object.assign(body.style, { clipPath: cut(full, frame), opacity: '1' });
      }
      play(glass, { ...pixels(to), opacity: 0 }, { duration: CLOSE + 0.04, opacity: { duration: 0.08, delay: CLOSE - 0.04, ease: 'linear' } }, settle);
      play(body, { clipPath: cut(to, frame), opacity: 0 }, { duration: CLOSE + 0.04, opacity: { duration: 0.1, ease: 'linear' } });
    },
  };
}

// ---------- angka ----------
// "Rp120.840.255", "31", "3,5", atau "−6%" menjadi nilai dan bentuknya. Teks lain tidak bergerak.
export function measure(text) {
  const found = /^([−-]?)(Rp)?(\d{1,3}(?:\.\d{3})*|\d+)(?:,(\d+))?(%)?$/.exec(text ?? '');
  if (!found) return null;
  const [, sign, prefix = '', whole, fraction = '', suffix = ''] = found;
  return { value: Number(`${whole.replaceAll('.', '')}.${fraction || 0}`) * (sign ? -1 : 1), unit: `${prefix}|${suffix}`, prefix, suffix, digits: fraction.length };
}
export function spell(value, { prefix, suffix, digits }) {
  const rounded = Number(Math.abs(value).toFixed(digits));
  return `${value < 0 && rounded ? '−' : ''}${prefix}${rounded.toLocaleString('id-ID', { minimumFractionDigits: digits, maximumFractionDigits: digits })}${suffix}`;
}
export function tick(node, before, after) {
  halt(node);
  node.textContent = after;
  const [from, to] = [measure(before), measure(after)];
  if (!from || !to || from.unit !== to.unit || from.value === to.value || calm()) return;
  node.textContent = before;
  const controls = animate(from.value, to.value, {
    duration: 0.7, ease: EASE,
    onUpdate: (value) => { if (node.isConnected) node.textContent = spell(value, to); else controls.stop(); },
  });
  running.set(node, controls);
  controls.then(() => { if (running.get(node) === controls) { running.delete(node); node.textContent = after; } });
}

// ---------- gulir halaman Koordinator ----------
// Lenis hanya menghaluskan roda tetikus, dan hanya hidup selama isinya melampaui layar. Sentuhan, keyboard,
// batang gulir, dan tabel memakai gulir bawaan browser. Loop-nya berhenti sendiri saat gulir selesai.
const SCROLL_KEYS = new Set(['PageDown', 'PageUp', 'Home', 'End', 'ArrowDown', 'ArrowUp', ' ']);
export function createScroller(root, content) {
  const reduced = matchMedia('(prefers-reduced-motion: reduce)');
  let lenis = null;
  function sync() {
    const wanted = !reduced.matches && root.clientHeight > 0 && root.scrollHeight > root.clientHeight + 1;
    root.dataset.scroll = wanted ? 'halus' : 'bawaan';
    if (wanted === Boolean(lenis)) return;
    if (wanted) lenis = new Lenis({ wrapper: root, content, autoRaf: true, lerp: 0.14, allowNestedScroll: true });
    else { lenis.destroy(); lenis = null; }
  }
  // Ekor gulir halus tidak boleh menimpa gulir bawaan: tombol keyboard, batang gulir, dan sentuhan langsung mengambil alih.
  const release = () => { if (lenis?.isScrolling === 'smooth') lenis.reset(); };
  addEventListener('keydown', (e) => { if (SCROLL_KEYS.has(e.key)) release(); }, { capture: true });
  root.addEventListener('pointerdown', release);
  const observer = new ResizeObserver(() => requestAnimationFrame(sync));
  observer.observe(root);
  observer.observe(content);
  reduced.addEventListener('change', sync);
  return {
    // Langsung ke posisi itu, tanpa sisa gulir sebelumnya.
    jump(top) { root.scrollTop = top; lenis?.reset(); },
    glide(top) {
      if (!lenis) { root.scrollTop = top; return; }
      lenis.resize();
      lenis.scrollTo(top, { duration: 0.5 });
    },
  };
}
