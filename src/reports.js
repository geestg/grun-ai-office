import { getCode } from './chat.js';
import { icon } from './icons.js';
import { tick } from './motion.js';

// Laporan terbit dan hasil terjadwal agen. Angka datang sudah diformat dan diperiksa backend; susunannya ada di
// report-layout.js dan grafiknya digambar chart.js.
const cache = new Map();
// Jenis dokumen backend dan namanya bagi manajer; juga pilihan di formulir laporan khusus.
export const KINDS = { 'sales-production': 'Sales Production', 'pick-up': 'Pick Up', channels: 'Channels', prices: 'Harga tampil', pricing: 'Pricing & Yielding', b2b: 'Prioritas B2B', 'social-media': 'Social Media', linkedin: 'Social Media, LinkedIn', 'repeat-guest': 'Repeat Guest', 'room-production': 'Room Production', 'morning-board': 'Morning Board', 'guest-happiness': 'Guest Happiness', hours: 'Hour by Hour', 'on-the-books': 'On the Books', ads: 'Paid Media', audience: 'GRÜN Mail' };

export function el(tag, props = {}, ...children) {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children.filter((child) => child !== null && child !== undefined && child !== false));
  return node;
}

export async function office(path, as = 'json', signal) {
  const response = await fetch(`/api/office/${path}`, { headers: { 'x-access-code': getCode() }, signal });
  if (response.ok) return as === 'response' ? response : response[as]();
  const body = await response.json().catch(() => ({}));
  throw Object.assign(new Error(body.error || 'Laporan tidak dapat dimuat.'), { code: response.status });
}
// Dokumen tersimpan tidak pernah berubah, jadi cukup dibaca sekali.
export function report(id) {
  if (!cache.has(id)) cache.set(id, office(`reports/${encodeURIComponent(id)}`).catch((error) => { cache.delete(id); throw error; }));
  return cache.get(id);
}
export const forgetReports = () => cache.clear();

// Laporan tersimpan diunduh menurut ID-nya; analisis fungsi bisnis menurut filter yang sedang dipakai.
const fileOf = ({ id, files = `reports/${encodeURIComponent(id)}`, query = '' }, format) => `${files}/laporan.${format}${query && `?${query}`}`;
async function download(card, format) {
  const response = await office(fileOf(card, format), 'response');
  const name = /filename="([^"]+)"/.exec(response.headers.get('content-disposition') || '')?.[1] || `laporan.${format}`;
  const url = URL.createObjectURL(await response.blob());
  el('a', { href: url, download: name }).click();
  setTimeout(() => URL.revokeObjectURL(url), 10_000);
}

export function downloads(card, onNeedCode) {
  return card.formats.map((format) => {
    const label = `Unduh ${format.toUpperCase()}`;
    const button = el('button', { type: 'button', className: 'retry', innerHTML: icon('download') }, el('span', { className: 'verb', textContent: 'Unduh ' }), format.toUpperCase());
    button.ariaLabel = label;
    button.dataset.format = format;
    button.dataset.focus = format;
    button.addEventListener('click', async () => {
      button.disabled = true;
      button.ariaBusy = 'true';
      let mark = 'check';
      try { await download(card, format); } catch (error) {
        if (error.code === 401) onNeedCode();
        button.lastChild.textContent = ' gagal, coba lagi';
        mark = 'download';
      } finally { button.disabled = false; button.ariaBusy = null; }
      button.querySelector('svg').outerHTML = icon(mark);
      setTimeout(() => { button.lastChild.textContent = format.toUpperCase(); button.querySelector('svg').outerHTML = icon('download'); }, 2000);
    });
    return button;
  });
}

// "23 Desember 2026 sampai 29 Desember 2026 · tanggal UTC" menjadi "23–29 Desember 2026".
export function dataDate(period) {
  const [span = ''] = (period || '').split(' · ');
  const [start, end] = span.split(' sampai ');
  if (!end) return start;
  const [from, to] = [start.split(' '), end.split(' ')];
  const same = from[2] === to[2] ? (from[1] === to[1] ? 1 : 2) : 3;
  return `${from.slice(0, same).join(' ')}–${end}`;
}
// Satu bentuk status di semua tempat: titik, Lengkap atau Parsial, lalu tanggal datanya atau banyaknya data yang kurang.
const dot = (status, parts) => el('span', { className: `data-status ${status === 'lengkap' ? 'complete' : 'partial'}`,
  textContent: [status === 'lengkap' ? 'Lengkap' : 'Parsial', ...parts].filter(Boolean).join(' · ') });
export const statusLabel = ({ status, period, synthetic }) => dot(status, [dataDate(period) ? `data ${dataDate(period)}` : 'tanggal data belum tersedia', synthetic && 'data contoh']);
export const coverageLabel = ({ status, missing, synthetic }) => dot(status, [missing > 0 && `${missing} bagian belum tersedia`, synthetic && 'data contoh']);
// "22–28 Desember 2026" menjadi "22–28 Des" di daftar sempit; tahun lain tetap disebut.
const year = () => new Date().toLocaleDateString('id-ID', { timeZone: 'Asia/Makassar', year: 'numeric' });
export const shortDate = (period) => dataDate(period).replace(/\p{L}{4,}/gu, (month) => month.slice(0, 3)).replace(` ${year()}`, '');
export const briefLabel = (entry) => {
  const label = dot(entry.status, [shortDate(entry.period)]);
  label.title = statusLabel(entry).textContent;
  return label;
};

const WITA = { timeZone: 'Asia/Makassar' };
export const clock = (iso) => new Date(iso).toLocaleTimeString('id-ID', { ...WITA, hour: '2-digit', minute: '2-digit' });
const dayOf = (iso) => new Date(iso).toLocaleDateString('id-ID', { ...WITA, day: 'numeric', month: 'long', year: 'numeric' });
export const moment = (iso, now = new Date()) => `${dayOf(iso) === dayOf(now) ? 'hari ini' : new Date(iso).toLocaleDateString('id-ID', { ...WITA, day: 'numeric', month: 'short' })} ${clock(iso)} WITA`;
export const shared = (node, name) => { node.dataset.share = name; return node; };
// Baris kedua setiap kepala laporan: properti, periode, dan waktu pemeriksaannya. Dasar tanggal dan sumbernya ada di Rincian.
export const facts = (entry) => el('dl', { className: 'facts' }, ...[
  ['Properti', entry.property, true],
  ['Periode', dataDate(entry.period) || 'belum tersedia', true],
  ['Diperiksa', moment(entry.scheduled ? entry.checked_at : entry.created_at)],
].filter(([, detail]) => detail).map(([term, detail, quiet]) => el('div', {}, el('dt', { textContent: term, className: quiet ? 'sr' : '' }), el('dd', { textContent: detail, title: term === 'Periode' ? entry.period : detail }))));
export const figures = (entry, from = new Map()) => entry.kpis.length > 0 && shared(el('dl', { style: `--n: ${entry.kpis.length}`, className: `kpis${[[14, ' long'], [11, ' mid']].find(([size]) => entry.kpis.some(({ value }) => value?.length > size))?.[1] || ''}` }, ...entry.kpis.map(({ label, value }) => {
  const detail = el('dd', { textContent: value ?? 'belum tersedia' });
  if (from.has(label)) queueMicrotask(() => tick(detail, from.get(label), value));
  return el('div', {}, el('dt', { textContent: label, title: label }), detail);
})), 'angka');

const MONTHS = 'Januari|Februari|Maret|April|Mei|Juni|Juli|Agustus|September|Oktober|November|Desember';
const numbers = (text) => (text.replace(new RegExp(`\\b\\d{1,2} (?:${MONTHS})(?: \\d{4})?`, 'g'), '').match(/\d[\d.]*(?:,\d+)?/g) || []).map((found) => found.replace(/\.$/, ''));
const sentences = (text) => text.split(/(?<=\.) (?=\p{Lu})/u);
// Satu kalimat temuan per laporan. Kalimat yang sebagian besar angkanya sudah tertulis di baris sebelumnya dilewati,
// jadi dua laporan tentang produksi yang sama tidak mengulang angka yang sama.
export function briefs(entries) {
  const said = new Set();
  return new Map(entries.map(({ id, finding, findings = [] }) => {
    const all = [finding, ...findings].filter(Boolean).flatMap(sentences);
    const fresh = (sentence) => { const found = numbers(sentence); return found.length > 0 && found.filter((number) => said.has(number)).length * 2 < found.length; };
    const text = all.find(fresh) || all.find((sentence) => !numbers(sentence).length && !said.has(sentence)) || '';
    for (const part of [text, ...numbers(text)]) said.add(part);
    return [id, text];
  }));
}
// Temuan yang menambah makna: kalimat yang semua angkanya sudah ada di deretan KPI dilewati.
export function meaningful(findings, kpis) {
  const known = new Set(kpis.flatMap(({ value }) => numbers(value ?? '')));
  return findings.map((finding) => sentences(finding).filter((sentence) => {
    const found = numbers(sentence);
    return !found.length || !found.every((number) => known.has(number));
  }).join(' ')).filter(Boolean);
}

const ISO = /^\d{4}-\d{2}(-\d{2})?$/;
const dated = (cell) => (ISO.test(cell) ? new Date(`${cell.padEnd(10, '-01')}T00:00:00Z`).toLocaleDateString('id-ID', { timeZone: 'UTC', day: cell.length > 7 ? 'numeric' : undefined, month: cell.length > 7 ? 'short' : 'long', year: 'numeric' }) : cell);
export function table({ head, numeric, rows, total }) {
  const row = (cells, tag = 'td') => el('tr', {}, ...cells.map((cell, at) => {
    const node = el(at ? tag : 'th', { textContent: cell === null || cell === undefined ? 'belum tersedia' : dated(cell), className: [numeric[at] && 'number', cell === null && 'none'].filter(Boolean).join(' ') });
    if (!at || tag === 'th') node.scope = tag === 'th' ? 'col' : 'row';
    return node;
  }));
  return el('div', { className: 'md-table-scroll', tabIndex: 0 }, el('table', {}, el('thead', {}, row(head, 'th')), el('tbody', {}, ...rows.map((cells) => row(cells))),
    total && el('tfoot', {}, row(total))));
}

// Kartu di bawah jawaban Koordinator: laporannya sendiri dibaca di halaman.
export function reportCard(card, { onOpen, onNeedCode }) {
  const open = el('button', { type: 'button', className: 'retry primary', textContent: 'Buka laporan' });
  open.addEventListener('click', () => onOpen(card.id));
  const node = el('div', { className: 'report-card' }, statusLabel(card), el('div', { className: 'report-actions' }, open, ...downloads(card, onNeedCode)));
  node.dataset.report = card.id;
  return node;
}
