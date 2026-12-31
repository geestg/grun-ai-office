import { briefLabel, dataDate, el, KINDS } from './reports.js';
import { FUNCTIONS, functionOfKind } from './functions.js';
import { icon } from './icons.js';
import { stagger } from './motion.js';

// Arsip laporan di dalam panel baca. Versi dikelompokkan menurut jenis, properti, dan periode datanya; semua versi
// tersimpan tetap dapat dibuka. Paling banyak lima entri terlihat sekaligus.
export const ROWS = 5;
const WITA = { timeZone: 'Asia/Makassar' };
export const witaDay = (iso) => new Date(iso).toLocaleDateString('sv-SE', WITA); // 2026-12-31
const published = (iso) => `${new Date(iso).toLocaleDateString('id-ID', { ...WITA, day: 'numeric', month: 'short', year: 'numeric' })} ${new Date(iso).toLocaleTimeString('id-ID', { ...WITA, hour: '2-digit', minute: '2-digit' })} WITA`;
export const kindName = (kind) => KINDS[kind] || kind;

// Entri datang dari yang terbaru. Kelompok dan versinya mempertahankan urutan itu.
export function groupsOf(entries) {
  const groups = new Map();
  for (const entry of entries) {
    const key = [entry.kind, entry.property, entry.period].join('|');
    if (!groups.has(key)) groups.set(key, { key, kind: entry.kind, property: entry.property, period: entry.period, versions: [] });
    groups.get(key).versions.push(entry);
  }
  return [...groups.values()];
}
// Setiap jenis laporan, properti yang tercakup, dan jumlah versinya.
export function kindsOf(entries) {
  const kinds = new Map();
  for (const { kind, property } of entries) {
    if (!kinds.has(kind)) kinds.set(kind, { kind, properties: new Set(), total: 0 });
    kinds.get(kind).properties.add(property);
    kinds.get(kind).total += 1;
  }
  return [...kinds.values()].map(({ properties, ...rest }) => ({ ...rest, properties: [...properties] })).sort((a, b) => b.total - a.total);
}
// Banyaknya versi menurut fungsi bisnis. Jenis di luar fungsi mana pun, misalnya Morning Board, berdiri sendiri.
export function functionsOf(entries) {
  const found = new Map();
  for (const { kind, property } of entries) {
    const { id, name } = functionOfKind(kind) || { id: kind, name: kindName(kind) };
    if (!found.has(id)) found.set(id, { id, name, properties: new Set(), total: 0 });
    found.get(id).properties.add(property);
    found.get(id).total += 1;
  }
  return [...found.values()].map(({ properties, ...rest }) => ({ ...rest, properties: [...properties] })).sort((a, b) => b.total - a.total);
}
const plain = (text) => text.toLocaleLowerCase('id-ID').normalize('NFD').replace(/\p{M}/gu, '');
// `kind` berupa satu jenis, atau 'fungsi:<id>' untuk semua jenis di satu fungsi bisnis.
const within = (entry, kind) => !kind || entry.kind === kind || (kind.startsWith('fungsi:') && functionOfKind(entry.kind)?.id === kind.slice(7));
// Setiap kata harus ada di nama, properti, periode, sumber, atau temuannya. Tanggal adalah tanggal terbit WITA.
export function filterOf(entries, { query = '', kind = '', from = '', to = '' } = {}) {
  const words = plain(query).split(/\s+/).filter(Boolean);
  return entries.filter((entry) => {
    const day = witaDay(entry.created_at);
    if (!within(entry, kind) || (from && day < from) || (to && day > to)) return false;
    const text = words.length ? plain([functionOfKind(entry.kind)?.name, kindName(entry.kind), entry.title, entry.property, entry.period, entry.source, entry.finding].filter(Boolean).join(' ')) : '';
    return words.every((word) => text.includes(word));
  });
}
export function pageOf(list, page, size = ROWS) {
  const pages = Math.max(Math.ceil(list.length / size), 1);
  const at = Math.min(Math.max(page, 0), pages - 1);
  return { rows: list.slice(at * size, (at + 1) * size), page: at, pages, start: list.length ? at * size + 1 : 0, end: Math.min((at + 1) * size, list.length), total: list.length };
}

const versions = (total) => `${total} versi`;
export function rowOf({ focus, title, detail, side, count, onClick }) {
  const button = el('button', { type: 'button', className: 'row' }, el('span', { className: 'row-text' }, el('span', { className: 'row-title', textContent: title }), el('span', { className: 'finding', textContent: detail })),
    el('span', { className: 'row-side' }, count && el('span', { className: 'versions', textContent: count }), side));
  button.insertAdjacentHTML('beforeend', icon('arrow-right'));
  button.dataset.focus = focus;
  button.addEventListener('click', () => onClick());
  return el('li', { className: 'item' }, button);
}
// Lima baris dan pengaturnya. Tinggi daftarnya tetap, jadi tombol halaman tidak berpindah saat ditekan.
function createPager({ unit, row }) {
  const list = el('ul', { className: 'rows paged' });
  const say = el('p', { className: 'note', role: 'status' });
  const before = el('button', { type: 'button', className: 'retry', textContent: 'Sebelumnya' });
  const next = el('button', { type: 'button', className: 'retry', textContent: 'Berikutnya' });
  before.dataset.focus = 'sebelumnya';
  next.dataset.focus = 'berikutnya';
  let items = [];
  let page = 0;
  function draw(step = 0) {
    const shown = pageOf(items, page);
    page = shown.page;
    const focused = list.contains(document.activeElement) && document.activeElement.dataset.focus;
    list.replaceChildren(...shown.rows.map(row));
    if (focused) list.querySelector(`[data-focus="${CSS.escape(focused)}"]`)?.focus({ preventScroll: true });
    if (step) stagger([...list.children], { by: 0.03, y: 0, x: step * 24 });
    say.textContent = shown.total ? `${shown.start}–${shown.end} dari ${shown.total} ${unit}` : 'Tidak ada laporan yang cocok. Ubah kata pencarian atau tanggalnya.';
    before.disabled = page === 0;
    next.disabled = page >= shown.pages - 1;
    for (const button of [before, next]) button.hidden = shown.pages < 2;
  }
  before.addEventListener('click', () => { page -= 1; draw(-1); });
  next.addEventListener('click', () => { page += 1; draw(1); });
  return { nodes: [list, el('div', { className: 'pager' }, say, before, next)], set(found, { first = false } = {}) { items = found; if (first) page = 0; draw(); } };
}

// `entries` selalu membaca daftar terbaru, jadi hasil yang terbit saat arsip terbuka langsung ikut.
export function archiveView({ entries, kind = '', onGroup, onReport }) {
  const state = { query: '', kind, from: '', to: '' };
  const pager = createPager({ unit: 'kelompok', row: (group) => rowOf({
    focus: group.key, title: `${kindName(group.kind)} · ${group.property}`, detail: dataDate(group.period) ? `Data ${dataDate(group.period)}` : 'Tanggal data belum tersedia',
    count: versions(group.versions.length), onClick: () => (group.versions.length > 1 ? onGroup(group.key) : onReport(group.versions[0])) }) });
  const field = (label, input, className) => { input.dataset.focus = input.name; return el('label', { className }, el('span', { textContent: label }), input); };
  const query = el('input', { type: 'search', name: 'query', placeholder: 'Jenis, properti, sumber, atau temuan', autocomplete: 'off' });
  const choice = el('select', { name: 'kind' });
  const reset = el('button', { type: 'button', className: 'link', textContent: 'Hapus filter' });
  const form = el('form', { className: 'filters' }, field('Cari', query, 'wide'), field('Fungsi atau jenis', choice), field('Terbit dari', el('input', { type: 'date', name: 'from' })), field('Sampai', el('input', { type: 'date', name: 'to' })), reset);
  function apply(first) {
    Object.assign(state, Object.fromEntries(new FormData(form)));
    form.to.min = state.from;
    reset.hidden = !Object.values(state).some(Boolean);
    pager.set(groupsOf(filterOf(entries(), state)), { first });
  }
  function options() {
    const kinds = kindsOf(entries());
    const option = (found) => el('option', { value: found.kind, textContent: `${kindName(found.kind)} (${found.total})` });
    const groups = FUNCTIONS.map((fn) => [fn, kinds.filter(({ kind }) => fn.kinds.includes(kind))]).filter(([, found]) => found.length);
    choice.replaceChildren(el('option', { value: '', textContent: 'Semua fungsi' }), ...groups.map(([fn, found]) => el('optgroup', { label: fn.name },
      el('option', { value: `fungsi:${fn.id}`, textContent: `Semua ${fn.name} (${found.reduce((sum, { total }) => sum + total, 0)})` }), ...found.map(option))), ...kinds.filter(({ kind }) => !functionOfKind(kind)).map(option));
    choice.value = state.kind;
  }
  form.addEventListener('submit', (e) => e.preventDefault());
  form.addEventListener('input', () => apply(true));
  reset.addEventListener('click', () => { form.reset(); choice.value = ''; apply(true); query.focus({ preventScroll: true }); });
  const total = el('p', { className: 'note' });
  const refresh = () => { options(); total.textContent = `${versions(entries().length)} tersimpan`; apply(false); };
  return { key: 'arsip', name: 'Arsip', refresh, draw() { refresh(); return { title: 'Arsip laporan', meta: [total], content: [form, ...pager.nodes] }; } };
}

export function versionsView({ entries, group, onReport }) {
  const found = () => groupsOf(entries()).find(({ key }) => key === group);
  const pager = createPager({ unit: 'versi', row: ({ entry, at, total, older }) => rowOf({
    focus: entry.id, title: `Versi ${total - at}${at ? '' : ', terbaru'}`, detail: [`Terbit ${published(entry.created_at)}`, entry.finding !== older?.finding && entry.finding].filter(Boolean).join(' · '), side: briefLabel(entry), onClick: () => onReport(entry) }) });
  const count = el('p', { className: 'note' });
  const refresh = () => {
    const { versions: all, period } = found();
    count.textContent = `${versions(all.length)} · data ${dataDate(period) || 'tanpa tanggal'}`;
    pager.set(all.map((entry, at) => ({ entry, at, total: all.length, older: all[at + 1] }))); // temuan hanya ditulis bila berbeda dari versi sebelumnya
  };
  return { key: `versi:${group}`, name: 'Daftar versi', refresh, draw() { refresh(); const { kind, property } = found(); return { title: `${kindName(kind)} · ${property}`, meta: [count], content: pager.nodes }; } };
}
