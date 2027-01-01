import { chart } from './chart.js';
import { briefLabel, el, shared } from './reports.js';
import { functionById } from './functions.js';
import { kindName, pageOf, terbit, within } from './archive.js';
import { bloom, glow, growCharts, resize, slide, stagger } from './motion.js';

// Arsip di halaman Koordinator. Batangnya menunjukkan banyaknya dokumen tersimpan per kategori, bukan hasil bisnis; urutan
// dan jumlahnya dihitung backend. Memilih kategori menggantikan grafiknya dengan daftar versi di kartu yang sama, lima
// sekaligus. Memilih versi menampilkan laporannya di area laporan utama.
const HINT = 'Buka daftar versinya.';
const $ = (id) => document.getElementById(id);
// Kategori berupa satu fungsi bisnis, atau satu jenis laporan di luar fungsi mana pun.
export const filterFor = (category) => (functionById(category) ? `fungsi:${category}` : category);
export const nameFor = (category) => functionById(category)?.name || kindName(category);

export function createShelf({ onPick, onSearch }) {
  const card = $('desk-past');
  const title = $('past-title').firstElementChild;
  const count = $('past-title').querySelector('.count');
  const [back, range, before, next, search] = ['past-back', 'past-range', 'past-before', 'past-next', 'past-open'].map($);
  const list = card.querySelector('.rows');
  const plot = card.querySelector('.shelf');
  const marker = el('li', { className: 'marker', ariaHidden: 'true', hidden: true });
  let feed = null;
  let figure = null;
  let category = ''; // kosong berarti grafik kategori
  let page = 0;
  let current = ''; // versi yang sedang tampil di area laporan utama
  let seen = new Set();

  const versions = () => feed.reports.filter((entry) => within(entry, filterFor(category)));
  function head() {
    const total = category ? versions().length : feed.reports.length;
    title.textContent = category ? nameFor(category) : 'Arsip laporan';
    if (count.textContent !== String(total)) count.textContent = total;
    back.hidden = !category;
    search.hidden = !feed.reports.length;
    search.classList.toggle('bare', Boolean(category));
    for (const node of [range, before, next]) node.hidden = !category;
  }
  function drawChart() {
    const { chart: spec, ids } = feed.archive || {};
    if (!spec) { plot.replaceChildren(); figure = null; return; }
    plot.dataset.ids = ids.join(' ');
    if (figure?.renew(spec)) return;
    figure = chart(spec, { hint: HINT, onPick: (row, node) => open(plot.dataset.ids.split(' ')[row], node) });
    plot.replaceChildren(figure);
  }
  function rowOf(entry) {
    const property = entry.property.replace(/^GRÜN (?=\S+$)/, '');
    const button = el('button', { type: 'button', className: 'row version', title: `${entry.title}, versi ${entry.id}` },
      el('span', { className: 'row-text' }, shared(el('span', { className: 'row-title', textContent: `${kindName(entry.kind)}, ${property}` }), 'judul'), shared(briefLabel(entry), 'status')),
      el('span', { className: 'versions', textContent: terbit(entry.created_at) }));
    button.dataset.focus = entry.id;
    button.setAttribute('aria-controls', 'desk-latest');
    button.addEventListener('click', () => onPick(entry, button));
    const item = el('li', { className: 'item' }, button);
    item.dataset.report = entry.id;
    return item;
  }
  function mark() {
    let found = null;
    for (const item of list.querySelectorAll('.item')) {
      const on = item.dataset.report === current;
      if (on) found = item;
      if (on) item.firstChild.setAttribute('aria-current', 'true'); else item.firstChild.removeAttribute('aria-current');
    }
    slide(marker, found);
  }
  function drawList(step = 0) {
    const all = versions();
    const shown = pageOf(all, page);
    page = shown.page;
    const focused = list.contains(document.activeElement) && document.activeElement.dataset.focus;
    const items = shown.rows.map(rowOf);
    marker.hidden = true;
    list.replaceChildren(marker, ...items);
    if (focused) list.querySelector(`[data-focus="${CSS.escape(focused)}"]`)?.focus({ preventScroll: true });
    range.textContent = `${shown.start}–${shown.end} dari ${shown.total}`;
    before.disabled = page === 0;
    next.disabled = page >= shown.pages - 1;
    if (step) stagger(items, { by: 0.04, y: 0, x: step * 28 });
    mark();
    for (const item of items) if (seen.size && !seen.has(item.dataset.report)) glow(item);
    seen = new Set(all.map(({ id }) => id));
  }
  function open(id, from) {
    const at = from && from.getBoundingClientRect();
    category = id;
    page = 0;
    seen = new Set();
    resize(card, () => { head(); plot.hidden = true; list.hidden = false; drawList(); });
    bloom(card, at && { left: at.left, top: at.top, width: at.width, height: at.height });
    stagger([...list.querySelectorAll('.item')], { delay: 0.06, by: 0.05, y: 16 });
    (list.querySelector('[aria-current]') || list.querySelector('.row'))?.focus({ preventScroll: true });
  }
  function close(focus = true) {
    if (!category) return;
    const row = plot.dataset.ids.split(' ').indexOf(category);
    category = '';
    resize(card, () => { head(); list.hidden = true; list.replaceChildren(); plot.hidden = false; drawChart(); });
    stagger([...plot.querySelectorAll('.mark')], { by: 0.05, y: 0, x: -24 });
    if (focus) (plot.querySelector(`.mark[data-row="${row}"]`) || search).focus({ preventScroll: true });
  }
  back.addEventListener('click', () => close());
  before.addEventListener('click', () => { page -= 1; drawList(-1); });
  next.addEventListener('click', () => { page += 1; drawList(1); });
  search.addEventListener('click', () => onSearch(category && filterFor(category)));

  return {
    get category() { return category; },
    close,
    draw(found) {
      feed = found;
      if (category && !versions().length) { close(false); return; }
      head();
      drawChart();
      if (category) drawList();
    },
    // Versi yang sedang tampil di area laporan utama ditandai di daftarnya.
    show(id) { current = id; if (category) mark(); },
    greet() { if (!category) growCharts(plot, null); },
    reset() {
      category = current = '';
      feed = figure = null;
      page = 0;
      for (const holder of [list, plot]) holder.replaceChildren();
      list.hidden = true;
      plot.hidden = false;
      title.textContent = 'Arsip laporan';
      count.textContent = '';
      for (const node of [back, range, before, next, search]) node.hidden = true;
    },
  };
}
