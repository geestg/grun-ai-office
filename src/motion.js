import { animate, frame } from 'motion';
import Lenis from 'lenis';

// Gerak antarmuka: kartu yang menjadi panel, kaca yang mengembang dari tombolnya, digit yang bergulir, batang grafik,
// dan perpindahan dari kantor ke halaman Koordinator. Gerak hanya menjelaskan kejadian yang benar-benar terjadi.
// Dengan prefers-reduced-motion semuanya langsung ke keadaan akhir.
const SPRING = { type: 'spring', visualDuration: 0.4, bounce: 0.14 };
const BACK = { duration: 0.32, ease: [0.32, 0.08, 0.1, 1] }; // tanpa ekor pegas, jadi kartu asal tampil tepat saat panelnya tiba
const EASE = [0.22, 1, 0.36, 1];
const calm = () => matchMedia('(prefers-reduced-motion: reduce)').matches;

// Satu gerak per elemen. Gerak baru menghentikan yang lama, jadi buka-tutup cepat tidak menumpuk animasi.
const running = new WeakMap();
// Nilai awal selalu dibaca dari elemennya. Tanpa itu Motion memakai nilai terakhir yang diingatnya, yang sudah usang
// setelah gaya sebarisnya dibersihkan.
// Opasitas harus angka: Motion tidak menganimasikan teks ke angka.
const NEUTRAL = { transform: 'none' };
const startOf = (node, name) => (name === 'opacity' ? Number(node.style.opacity || 1) : node.style[name] || NEUTRAL[name] || getComputedStyle(node)[name]);
function play(node, keyframes, options, done) {
  halt(node);
  const frames = Object.fromEntries(Object.entries(keyframes).map(([name, to]) => [name, Array.isArray(to) ? to : [startOf(node, name), to]]));
  const controls = animate(node, frames, { ease: EASE, ...options });
  running.set(node, controls);
  // Motion masih menulis gaya terakhirnya sesudah selesai. Pembersihan menunggu tulisan itu, dalam bingkai yang sama.
  controls.then(() => frame.postRender(() => {
    if (running.get(node) !== controls) return;
    running.delete(node);
    done?.();
  }));
}
function halt(node) {
  const controls = running.get(node);
  running.delete(node);
  controls?.stop();
}
function clear(node, ...names) {
  for (const name of names) node.style.removeProperty(name);
}

// ---------- kedatangan ----------
// Bagian yang muncul berurutan, sekali per kedatangan. Jeda totalnya dibatasi, jadi daftar panjang tidak menunggu.
export function stagger(nodes, { delay = 0, by = 0.045, y = 14, x = 0 } = {}) {
  if (calm()) return;
  nodes.forEach((node, at) => play(node, { opacity: [0, 1], transform: [`translate(${x}px, ${y}px)`, 'translate(0px, 0px)'] },
    { ...SPRING, delay: delay + Math.min(at * by, 0.4), opacity: { duration: 0.28, delay: delay + Math.min(at * by, 0.4), ease: 'linear' } }, () => clear(node, 'transform', 'opacity')));
}
// Baris hasil agen yang baru datang membuka tempatnya sendiri.
export function appear(node) {
  if (calm()) return;
  const to = node.offsetHeight;
  node.style.overflow = 'clip';
  play(node, { height: ['0px', `${to}px`], opacity: [0, 1] }, { duration: 0.36 }, () => clear(node, 'height', 'overflow', 'opacity'));
}
// Sorotan sementara untuk hasil yang baru diterima. Warnanya juga tampil tanpa gerak.
const GLOW_MS = 3200;
export function glow(node) {
  node.classList.remove('fresh');
  void node.offsetWidth;
  node.classList.add('fresh');
  setTimeout(() => node.classList.remove('fresh'), GLOW_MS);
}
export function fade(node) {
  if (!calm()) play(node, { opacity: [0, 1] }, { duration: 0.3 }, () => clear(node, 'opacity'));
}

// ---------- panel di samping kantor ----------
export function slide(panel, show) {
  if (show === (panel.dataset.shown === 'true')) return;
  panel.dataset.shown = String(show);
  panel.hidden = false;
  const settle = () => { clear(panel, 'transform', 'opacity'); panel.hidden = !show; };
  if (calm()) { halt(panel); settle(); return; }
  const away = matchMedia('(max-width: 760px)').matches ? 'translate(0px, 24px)' : 'translate(32px, 0px)';
  if (show && !running.has(panel)) Object.assign(panel.style, { transform: away, opacity: '0' });
  play(panel, { transform: show ? 'translate(0px, 0px)' : away, opacity: show ? 1 : 0 }, show ? { ...SPRING, opacity: { duration: 0.2 } } : { duration: 0.2 }, settle);
}
// Kolom dan panel bergeser ke tempat barunya tanpa menyusun ulang teksnya.
export function glide(nodes, change) {
  for (const node of nodes) { halt(node); clear(node, 'transform'); }
  const before = nodes.map((node) => node.getBoundingClientRect().left);
  change();
  nodes.forEach((node, at) => {
    const by = Math.round(before[at] - node.getBoundingClientRect().left);
    if (!by || !node.offsetWidth || calm()) return;
    play(node, { transform: [`translateX(${by}px)`, 'translateX(0px)'] }, SPRING, () => clear(node, 'transform'));
  });
}

// ---------- kantor ke halaman Koordinator ----------
// Kamera seolah masuk ke meja Koordinator: kantor membesar dari titik itu sambil memudar, lalu halamannya tampil.
export function travel(stage, page, { to, at, done }) {
  halt(stage); halt(page);
  if (at) stage.style.transformOrigin = `${at.x}px ${at.y}px`;
  const settle = () => { clear(stage, 'transform', 'opacity', 'transform-origin'); clear(page, 'opacity'); done(); };
  if (calm()) { settle(); return; }
  if (to === 'page') {
    if (!stage.style.transform) stage.style.transform = 'scale(1)';
    play(stage, { transform: 'scale(1.28)', opacity: 0 }, { duration: 0.42, ease: [0.5, 0, 0.2, 1] }, settle);
    play(page, { opacity: [0, 1] }, { duration: 0.24, delay: 0.14, ease: 'linear' }, () => clear(page, 'opacity'));
  } else {
    if (!stage.style.transform) Object.assign(stage.style, { transform: 'scale(1.28)', opacity: '0' });
    play(page, { opacity: 0 }, { duration: 0.16, ease: 'linear' });
    play(stage, { transform: 'scale(1)', opacity: 1 }, { duration: 0.46 }, settle);
  }
}
// Penanda halaman aktif di bar atas berpindah dari tombol lama ke tombol baru.
export function movePill(pill, from, to) {
  if (calm() || !from?.offsetWidth || !to?.offsetWidth || from === to) return;
  const box = (node) => ({ left: `${node.offsetLeft}px`, width: `${node.offsetWidth}px` });
  if (!running.has(pill)) Object.assign(pill.style, box(from));
  Object.assign(pill.style, { top: `${to.offsetTop}px`, height: `${to.offsetHeight}px` });
  pill.hidden = false;
  play(pill, box(to), SPRING, () => { pill.hidden = true; clear(pill, 'left', 'width'); });
}

// ---------- kaca yang mengembang ----------
// Panel berisi .glass (permukaannya) dan .glass-body (isinya). Permukaan dan potongan isinya tumbuh dari kotak asal.
// `share` memasangkan elemen yang sama di asal dan di panel, misalnya judul dan angka: elemen itu berpindah tempat,
// tidak menghilang lalu muncul. Bagian panel lainnya menyusul berurutan.
const boxOf = (node) => { const { left, top, width, height } = node.getBoundingClientRect(); return { left, top, width, height }; };
const sizeOf = (node) => parseFloat(getComputedStyle(node).fontSize);
const REST = 'translate(0px, 0px) scale(1)';
export function createMorph(panel, { share = false } = {}) {
  const glass = panel.querySelector('.glass');
  const body = panel.querySelector('.glass-body');
  let shown = false;
  let shared = [];
  let after = null;
  const radius = () => parseFloat(getComputedStyle(panel).getPropertyValue('--r3')) || 16;
  const settle = () => {
    halt(body);
    clear(glass, 'left', 'top', 'width', 'height', 'border-radius', 'opacity');
    clear(body, 'clip-path', 'opacity');
    // Isi yang dihentikan di tengah jalan masih ditulis Motion satu bingkai lagi.
    frame.postRender(() => { if (!running.has(body)) clear(body, 'clip-path', 'opacity'); });
    for (const node of shared) { halt(node); clear(node, 'transform', 'transform-origin'); }
    shared = [];
    if (!shown) for (const node of body.querySelectorAll('[data-part]')) { halt(node); clear(node, 'opacity', 'transform'); }
    const done = after;
    after = null;
    done?.();
    panel.hidden = !shown;
  };
  const cut = (box, frame) => `inset(${[box.top, frame.width - box.left - box.width, frame.height - box.top - box.height, box.left].map((n) => `${Math.round(n)}px`).join(' ')} round ${box.radius}px)`;
  const pixels = (box) => ({ left: `${box.left}px`, top: `${box.top}px`, width: `${box.width}px`, height: `${box.height}px`, borderRadius: `${box.radius}px` });
  function seed(at, frame) {
    // Tanpa asal yang terlihat, kacanya tumbuh dari sudut kanan atas panel.
    if (!at?.width || at.top + at.height < 0 || at.top > innerHeight) return { left: frame.width - 40, top: 0, width: 40, height: 40, radius: 8 };
    return { left: at.left - frame.left, top: at.top - frame.top, width: at.width, height: at.height, radius: Math.min(at.height / 4, radius()) };
  }
  const marks = (root) => new Map(root ? [...root.querySelectorAll('[data-share]')].map((node) => [node.dataset.share, { ...boxOf(node), font: sizeOf(node) }]) : []);
  // Pasangan yang terlihat di kedua sisi, dengan perpindahan dari tempat asalnya.
  function pairs(from, frame) {
    return [...body.querySelectorAll('[data-share]')].flatMap((node) => {
      const [was, now] = [from.get(node.dataset.share), boxOf(node)];
      if (!was?.width || !now.width || now.top < frame.top - 1 || now.top + now.height > frame.top + frame.height) return [];
      const scale = was.font / sizeOf(node);
      return [[node, `translate(${(was.left - now.left).toFixed(1)}px, ${(was.top + was.height / 2 - now.top - (now.height * scale) / 2).toFixed(1)}px) scale(${scale.toFixed(3)})`]];
    });
  }
  return {
    get shown() { return shown; },
    // `change` mengubah tata letak halaman di antara dua pengukuran.
    open(origin, change, done) {
      if (shown) return;
      shown = true;
      const moving = running.has(glass);
      const start = origin && boxOf(origin);
      const from = share && !moving ? marks(origin) : new Map();
      panel.hidden = false;
      panel.inert = false;
      change?.();
      after = done;
      if (calm()) { halt(glass); halt(body); settle(); return; }
      const frame = boxOf(panel);
      const full = { left: 0, top: 0, width: frame.width, height: frame.height, radius: radius() };
      if (!moving) {
        const small = seed(start, frame);
        const twins = pairs(from, frame);
        shared = twins.map(([node]) => node);
        Object.assign(glass.style, pixels(small), { opacity: '1' });
        Object.assign(body.style, { clipPath: cut(small, frame), opacity: twins.length ? '1' : '0' });
        for (const [node, offset] of twins) Object.assign(node.style, { transformOrigin: '0 0', transform: offset });
        const parts = [...body.querySelectorAll('[data-part]')].filter((node) => !shared.some((twin) => node.contains(twin)));
        stagger(parts, { delay: twins.length ? 0.14 : 0.08, by: share ? 0.05 : 0.018, y: share ? 18 : 8 });
      }
      for (const node of shared) play(node, { transform: REST }, SPRING);
      play(glass, { ...pixels(full), opacity: 1 }, SPRING, settle);
      play(body, { clipPath: cut(full, frame), opacity: 1 }, { ...SPRING, opacity: { duration: 0.16, ease: 'linear' } });
    },
    // `stay`: asalnya kartu yang dikosongkan, dan pemanggil menampilkannya lagi di `done`.
    close(origin, { instant = false, stay = false, done } = {}) {
      if (!shown) return;
      shown = false;
      panel.inert = true;
      after = done;
      if (instant || calm()) { halt(glass); halt(body); settle(); return; }
      const frame = boxOf(panel);
      const to = seed(origin && boxOf(origin), frame);
      const full = { left: 0, top: 0, width: frame.width, height: frame.height, radius: radius() };
      if (!glass.style.width) {
        Object.assign(glass.style, pixels(full), { opacity: '1' });
        Object.assign(body.style, { clipPath: cut(full, frame), opacity: '1' });
      }
      const twins = share && !shared.length ? pairs(marks(origin), frame) : [];
      shared.push(...twins.map(([node]) => node));
      for (const [node, offset] of twins) {
        Object.assign(node.style, { transformOrigin: '0 0', transform: REST });
        play(node, { transform: offset }, BACK);
      }
      if (stay) {
        // Permukaan panel menjadi permukaan kartunya; bagian yang tidak ada di kartu memudar lebih dulu.
        for (const node of body.querySelectorAll('[data-part]')) if (!shared.some((twin) => node.contains(twin))) play(node, { opacity: 0 }, { duration: 0.14, ease: 'linear' });
        play(glass, pixels(to), BACK, settle);
        play(body, { clipPath: cut(to, frame) }, BACK);
        return;
      }
      play(glass, { ...pixels(to), opacity: 0 }, { ...BACK, opacity: { duration: 0.1, delay: 0.2, ease: 'linear' } }, settle);
      play(body, { clipPath: cut(to, frame), opacity: 0 }, { ...BACK, opacity: { duration: twins.length ? 0.26 : 0.12, ease: 'linear' } });
    },
  };
}
// Isi panel berganti di tempat: maju ke rincian datang dari kanan, kembali datang dari kiri.
export function turn(nodes, forward) {
  stagger(nodes, { by: 0.035, y: 0, x: forward ? 28 : -28 });
}

// ---------- angka ----------
// "Rp120.840.255", "31", "3,5", atau "−6%" menjadi nilai dan bentuknya. Teks lain tidak bergerak.
export function measure(text) {
  const found = /^([−-]?)(Rp)?(\d{1,3}(?:\.\d{3})*|\d+)(?:,(\d+))?(%)?$/.exec(text ?? '');
  if (!found) return null;
  const [, sign, prefix = '', whole, fraction = '', suffix = ''] = found;
  return { value: Number(`${whole.replaceAll('.', '')}.${fraction || 0}`) * (sign ? -1 : 1), unit: `${prefix}|${suffix}`, prefix, suffix, digits: fraction.length };
}
// Kolom digit dari nilai lama ke nilai baru, dipasangkan dari kanan. Setiap kolom berisi digit yang dilewatinya:
// 31 ke 34 menggulirkan 1, 2, 3, 4 pada satuannya dan membiarkan puluhannya diam.
export function reels(before, after) {
  const [from, to] = [measure(before), measure(after)];
  if (!from || !to || from.unit !== to.unit || from.digits !== to.digits || from.value === to.value) return null;
  const up = to.value > from.value;
  const old = [...before].filter((c) => /\d/.test(c)).reverse();
  let place = [...after].filter((c) => /\d/.test(c)).length;
  return [...after].map((char) => {
    if (!/\d/.test(char)) return { char };
    place -= 1;
    const was = old[place];
    if (was === undefined) return { char, steps: up ? ['', char] : [char, ''], up };
    const steps = [was];
    while (steps.at(-1) !== char) steps.push(String((Number(steps.at(-1)) + (up ? 1 : 9)) % 10));
    return steps.length > 1 ? { char, steps: up ? steps : steps.reverse(), up } : { char };
  });
}
// Nilai akhirnya langsung terbaca pembaca layar; yang bergulir hanya gambarnya.
export function tick(node, before, after) {
  halt(node);
  node.textContent = after;
  const columns = reels(before, after);
  if (!columns) return;
  node.classList.remove('changed');
  void node.offsetWidth;
  node.classList.add('changed');
  setTimeout(() => node.classList.remove('changed'), 2400);
  if (calm()) return;
  const make = (className, text = '') => Object.assign(document.createElement('span'), { className, textContent: text });
  const roll = make('roll');
  roll.ariaHidden = 'true';
  const moving = [];
  for (const { char, steps, up } of columns) {
    const cell = make(steps ? 'digit' : '', steps ? '' : char);
    if (steps) {
      const reel = make('reel');
      reel.append(...steps.map((step) => make('', step)));
      cell.append(reel);
      const rest = -((steps.length - 1) / steps.length) * 100;
      moving.push([reel, up ? [0, rest] : [rest, 0], steps.length]);
    }
    roll.append(cell);
  }
  node.replaceChildren(make('sr', after), roll);
  // Satuan lebih dulu, lalu digit di kirinya, seperti penghitung mekanis.
  const all = moving.reverse().map(([reel, [start, end], length], at) => animate(reel, { transform: [`translateY(${start}%)`, `translateY(${end}%)`] },
    { type: 'spring', visualDuration: 0.62 + length * 0.03, bounce: 0.12, delay: at * 0.05 }));
  const controls = { stop: () => { for (const one of all) one.stop(); } };
  running.set(node, controls);
  Promise.all(all).then(() => { if (running.get(node) === controls) { running.delete(node); node.textContent = after; } });
}

// ---------- grafik ----------
// Batang tumbuh dari nolnya, garis terbuka dari kiri, dan sel muncul berurutan saat grafiknya pertama terlihat.
export function growCharts(root, scope) {
  const plots = [...root.querySelectorAll('.plot')].filter((plot) => !plot.closest('.mini'));
  if (calm() || !plots.length) return;
  const show = (node, delay) => play(node, { opacity: [0, 1] }, { duration: 0.24, delay, ease: 'linear' }, () => clear(node, 'opacity'));
  const grow = (plot) => {
    plot.classList.remove('waiting');
    if (plot.classList.contains('line')) {
      const ink = plot.querySelector('svg');
      play(ink, { clipPath: ['inset(-10% 100% -10% 0%)', 'inset(-10% 0% -10% 0%)'] }, { duration: 0.7, delay: 0.16 }, () => clear(ink, 'clip-path'));
      plot.querySelectorAll('.ink > :not(svg)').forEach((node) => show(node, 0.2 + (parseFloat(node.style.left) / 100) * 0.5));
      return;
    }
    plot.querySelectorAll('.mark').forEach((item, at) => {
      const delay = 0.16 + Math.min(at * 0.04, 0.44);
      if (item.matches('.cell')) { show(item, delay); return; }
      for (const bar of item.querySelectorAll('i')) play(bar, { transform: ['scaleX(0)', 'scaleX(1)'] }, { type: 'spring', visualDuration: 0.5, bounce: 0.1, delay }, () => clear(bar, 'transform'));
      for (const value of item.querySelectorAll('em')) show(value, delay + 0.2);
    });
  };
  const watch = new IntersectionObserver((found) => {
    for (const { isIntersecting, target } of found) if (isIntersecting) { watch.unobserve(target); grow(target); }
  }, { root: scope });
  for (const plot of plots) { plot.classList.add('waiting'); watch.observe(plot); }
}
// Baris yang berganti urutan bergeser ke tempat barunya, misalnya saat ukuran grafik diganti.
export function reorder(parent, nodes) {
  const before = new Map([...parent.children].map((node) => [node, node.getBoundingClientRect().top]));
  parent.replaceChildren(...nodes);
  if (calm()) return;
  for (const node of nodes) {
    const by = before.has(node) ? Math.round(before.get(node) - node.getBoundingClientRect().top) : 0;
    if (by) play(node, { transform: [`translateY(${by}px)`, 'translateY(0px)'] }, SPRING, () => clear(node, 'transform'));
  }
}

// ---------- gulir ----------
// Lenis hanya menghaluskan roda tetikus, dan hanya hidup selama isinya melampaui wadahnya. Sentuhan, keyboard,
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
