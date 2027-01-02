import { el } from './reports.js';
import { createMorph, createScroller, fade, growCharts, stagger, turn } from './motion.js';

// Panel baca di atas halaman Koordinator: laporan, analisis fungsi bisnis, arsip, dan temuan Morning Board. Panel ini tumbuh
// dari kartu atau baris yang dipilih dan kembali ke sana. Isinya menggulir sendiri, jadi halaman di belakangnya tidak
// memanjang dan tidak berpindah. Fokus masuk ke area gulirnya, jadi PageDown dan panah langsung bekerja.
//
// Satu tampilan: { key, subject, draw() } dengan draw() mengembalikan { title, meta, filters, actions, content, later }.
// `later` adalah Promise berisi bagian yang masih dimuat; `subject` konteks untuk Tanya Koordinator. Kepalanya sama untuk
// semua tampilan: nama dan tindakan, lalu cakupan dan status, lalu filter atau versinya.
const SLOW_MS = 200; // di bawah ini isi laporan langsung tampil tanpa keterangan memuat
const $ = (id) => document.getElementById(id);

export function createReader({ onChange, onSubject }) {
  const root = $('reader');
  const back = $('reader-back');
  const title = $('reader-title');
  const meta = $('reader-meta');
  const actions = $('reader-actions');
  const filters = $('reader-filters');
  const scroll = root.querySelector('.reader-scroll');
  const flow = root.querySelector('.reader-flow');
  const morph = createMorph(root, { share: true });
  const scroller = createScroller(scroll, flow);
  let stack = [];
  let origin = () => null; // kartu atau baris asal; dicari lagi saat ditutup karena bisa sudah digambar ulang
  let opener = null; // tombol yang ditekan di kartu asal itu
  let veiled = null;
  let round = 0;

  // Kartu asal kosong selama panelnya terbuka: panel itu adalah kartunya. Temuan di papan tetap terlihat di samping
  // panel, jadi temuan itu ditandai sebagai yang sedang dibuka.
  function veil(node) {
    if (veiled && veiled !== node) { veiled.style.removeProperty('opacity'); veiled.classList.remove('picked'); }
    veiled = node;
    if (node?.closest('.board')) node.classList.add('picked'); else if (node) node.style.opacity = '0';
  }
  const parts = () => [...flow.children];
  function put(nodes) {
    for (const node of nodes) node.dataset.part = '';
    flow.append(...nodes);
    growCharts(flow, scroll);
  }
  function head(drawn) {
    if (drawn.title) title.textContent = drawn.title;
    meta.replaceChildren(...(drawn.meta || []).filter(Boolean));
    for (const node of meta.querySelectorAll(':scope > :not(.facts, [data-share]), .facts > div')) node.dataset.part = '';
    actions.replaceChildren(...(drawn.actions || []).filter(Boolean));
    actions.hidden = !actions.childElementCount;
    const row = (drawn.filters || []).filter(Boolean);
    if (row.length !== filters.childElementCount || row.some((node, at) => filters.children[at] !== node)) filters.replaceChildren(...row); // filter yang sama tidak kehilangan fokus
    filters.hidden = !row.some((node) => !node.hidden);
  }
  function paint() {
    const own = round += 1;
    const { view } = stack.at(-1);
    const drawn = view.draw();
    head(drawn);
    back.hidden = stack.length < 2;
    back.lastChild.textContent = stack.at(-2)?.view.name || 'Kembali';
    flow.replaceChildren();
    root.dataset.key = view.key;
    put((drawn.content || []).filter(Boolean));
    if (!drawn.later) return;
    const wait = el('div', { className: 'skeleton' }, el('p', { className: 'sr', textContent: 'Memuat isi laporan…' }), el('i'), el('i'), el('i'));
    const slow = setTimeout(() => { if (own === round) flow.append(wait); }, SLOW_MS);
    drawn.later.then((nodes) => {
      clearTimeout(slow);
      if (own !== round) return;
      wait.remove();
      put(nodes);
      stagger(nodes.flatMap((node) => (node.matches('.report-body') ? [...node.children] : [node])), { delay: 0.12, y: 18 });
    });
  }
  function moved(view, silent) {
    onChange({ view, silent });
    onSubject(view?.subject || null);
  }

  // Blur kaca seluas panel ini dihitung GPU pada pemakaian pertamanya, sekitar 0,2 detik. Itu dikerjakan saat halaman
  // sudah diam, jadi laporan pertama tumbuh tanpa tersendat.
  let warmed = false;
  function warm() {
    if (warmed || matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    warmed = true;
    const pane = el('div', { className: 'reader warm', ariaHidden: 'true' }, el('div', { className: 'glass' }));
    root.before(pane);
    setTimeout(() => pane.remove(), 300);
  }

  const api = {
    warm,
    get shown() { return morph.shown; },
    get key() { return stack.at(-1)?.view.key || ''; },
    get root() { return root; },
    // `from` mengembalikan kartu asal. `silent` tidak mengubah alamat, misalnya saat dibuka dari alamat itu sendiri.
    open(view, { from = () => null, silent = false } = {}) {
      if (morph.shown && api.key === view.key) return;
      const again = morph.shown;
      const node = from();
      stack = [{ view }];
      origin = from;
      if (again) { paint(); veil(node); scroller.jump(0); turn([title, meta, filters, ...parts()], true); moved(view, silent); scroll.focus({ preventScroll: true }); return; }
      opener = document.activeElement;
      morph.open(node, () => { paint(); scroller.jump(0); });
      veil(node);
      moved(view, silent);
      scroll.focus({ preventScroll: true });
    },
    // Rincian di dalam panel yang sama, dengan jalan kembali ke daftar dan posisi sebelumnya.
    push(view) {
      Object.assign(stack.at(-1), { top: scroll.scrollTop, focus: document.activeElement?.dataset.focus });
      stack.push({ view });
      paint();
      scroller.jump(0);
      turn([title, meta, filters, ...parts()], true);
      moved(view, false);
      scroll.focus({ preventScroll: true });
    },
    back() {
      if (stack.length < 2) { api.close(); return; }
      stack.pop();
      const { view, top = 0, focus } = stack.at(-1);
      paint();
      scroller.jump(top);
      turn([title, meta, filters, ...parts()], false);
      moved(view, false);
      (focus && root.querySelector(`[data-focus="${CSS.escape(focus)}"]`) || scroll).focus({ preventScroll: true });
    },
    // Data baru untuk tampilan yang sedang terbuka. Tampilan yang tahu cara memperbarui dirinya menjaga posisi baca.
    refresh() { stack.at(-1)?.view.refresh?.(); },
    // Kepala panel untuk tampilan yang memuat isinya sendiri, misalnya analisis fungsi setelah filternya diganti.
    head(key, drawn) {
      if (api.key !== key) return;
      head(drawn);
      onSubject(stack.at(-1).view.subject || null);
    },
    // Satu bagian isi digulir ke tepi atas panelnya.
    glide(node) { scroller.glide(Math.max(scroll.scrollTop + node.getBoundingClientRect().top - scroll.getBoundingClientRect().top - 12, 0)); },
    renew(key) {
      if (api.key !== key) return;
      const top = scroll.scrollTop;
      paint();
      scroller.jump(top);
      onSubject(stack.at(-1).view.subject || null);
    },
    close({ silent = false, instant = false } = {}) {
      if (!morph.shown) return;
      const held = root.contains(document.activeElement);
      const node = origin();
      stack = [];
      round += 1;
      veil(node);
      morph.close(node, { instant, stay: Boolean(node && !node.closest('.board')), done: () => {
        veil(null);
        flow.replaceChildren();
        if (!instant && node?.matches('.sheet')) node.querySelectorAll('[data-rest]').forEach(fade);
      } });
      moved(null, silent); // kolomnya dapat difokus lagi sebelum fokus kembali ke asalnya
      if (!held || instant) return;
      const pressed = node?.contains(opener) && opener.offsetWidth > 0 && opener;
      (node?.matches('button') ? node : pressed || node?.querySelector('[data-focus=baca]') || node?.querySelector('button:not([hidden])'))?.focus({ preventScroll: true });
    },
  };
  back.addEventListener('click', () => api.back());
  $('reader-close').addEventListener('click', () => api.close());
  return api;
}
