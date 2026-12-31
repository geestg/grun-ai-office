import { getCode } from './chat.js';
import { chart } from './chart.js';
import { icon } from './icons.js';

// Laporan terbit dan hasil terjadwal agen. Angka datang sudah diformat dan diperiksa backend;
// grafiknya digambar oleh chart.js.
const cache = new Map();
// Jenis dokumen backend dan namanya bagi manajer; juga pilihan di formulir laporan khusus.
export const KINDS = { 'sales-production': 'Sales Production', 'pick-up': 'Pick Up', channels: 'Channels', prices: 'Harga tampil', b2b: 'Prioritas B2B', linkedin: 'LinkedIn', 'room-production': 'Room Production', 'morning-board': 'Morning Board' };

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

async function download(id, format) {
  const response = await office(`reports/${encodeURIComponent(id)}/laporan.${format}`, 'response');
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
      try { await download(card.id, format); } catch (error) {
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

function table({ head, numeric, rows, total }) {
  const row = (cells, tag = 'td') => el('tr', {}, ...cells.map((cell, at) => {
    const node = el(at ? tag : 'th', { textContent: cell ?? 'belum tersedia', className: [numeric[at] && 'number', cell === null && 'none'].filter(Boolean).join(' ') });
    if (!at || tag === 'th') node.scope = tag === 'th' ? 'col' : 'row';
    return node;
  }));
  return el('div', { className: 'md-table-scroll', tabIndex: 0 }, el('table', {}, el('thead', {}, row(head, 'th')), el('tbody', {}, ...rows.map((cells) => row(cells))),
    total && el('tfoot', {}, row(total))));
}

const chevron = () => el('i', { innerHTML: icon('chevron-down') });

const more = (title, ...children) => el('details', {}, el('summary', {}, title, chevron()), ...children);

// Tabel pendek langsung terlihat di bawah grafiknya; yang panjang dibuka bila perlu.
const SHORT = 8;
const PICK_MS = 520; // sesudah panelnya selesai tumbuh
// Elemen grafik yang dipilih membuka tabelnya dan menandai barisnya: angka di grafik selalu dapat diperiksa.
function pickRow(node, row) {
  const details = node.querySelector('details');
  if (details) details.open = true;
  node.querySelector('tr.picked')?.classList.remove('picked');
  const found = node.querySelectorAll('tbody tr')[row];
  found?.classList.add('picked');
  found?.scrollIntoView({ block: 'nearest', behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' });
}
const sectionOf = (section) => {
  const grid = section.chart ? more('Tabel', table(section)) : table(section);
  if (section.chart) grid.open = section.rows.length <= SHORT;
  const node = el('section', {}, el('h4', { textContent: section.title }));
  node.append(...[section.chart && chart(section.chart, { onPick: (row) => pickRow(node, row) }), grid, section.note && el('p', { className: 'note', textContent: section.note })].filter(Boolean));
  return node;
};
const list = (title, items) => el('section', {}, el('h4', { textContent: title }), el('ul', {}, ...items.map((textContent) => el('li', { textContent }))));

// Isi satu laporan: grafik utama lebih dulu, dengan analisis dan rekomendasi di sampingnya; bagian lain menyusul di bawah.
// `pick` = [judul bagian, nomor baris] yang dipilih dari grafik di kartunya.
export function body(document, pick) {
  const analysis = meaningful(document.findings, document.kpis);
  const lead = document.sections.find((section) => section.chart) || document.sections[0];
  const rest = document.sections.filter((section) => section !== lead);
  const gaps = document.gaps.length > 0 && el('section', {}, el('h4', { textContent: 'Data yang belum tersedia' }),
    el('dl', { className: 'gaps' }, ...document.gaps.flatMap(({ title, reason }) => [el('dt', { textContent: title }), el('dd', { textContent: reason })])));
  const sources = el('section', {}, el('h4', { textContent: 'Sumber dan proses' }),
    el('ul', {}, ...document.origins.map((origin) => el('li', { textContent: `${origin.name}: ${origin.scope}. ${origin.time ? `Waktu sumber ${origin.time}` : 'Waktu sumber belum tersedia'}, ${origin.status}.` }))),
    document.steps.length > 0 && el('ol', {}, ...document.steps.map((step) => el('li', { textContent: `${step.agent}: ${step.done}.` }))));
  const part = (sections) => el('div', { className: 'evidence' }, ...sections.map((section) => {
    const node = sectionOf(section);
    if (pick?.[0] === section.title) setTimeout(() => pickRow(node, pick[1]), PICK_MS);
    return node;
  }));
  return el('div', { className: 'report-body' }, part([lead].filter(Boolean)),
    el('div', { className: 'reading' }, list('Analisis', analysis.length ? analysis : document.findings), list('Rekomendasi', document.recommendations), gaps, sources),
    rest.length > 0 && part(rest));
}

// Kartu di bawah jawaban Koordinator: laporannya sendiri dibaca di halaman.
export function reportCard(card, { onOpen, onNeedCode }) {
  const open = el('button', { type: 'button', className: 'retry primary', textContent: 'Buka laporan' });
  open.addEventListener('click', () => onOpen(card.id));
  const node = el('div', { className: 'report-card' }, statusLabel(card), el('div', { className: 'report-actions' }, open, ...downloads(card, onNeedCode)));
  node.dataset.report = card.id;
  return node;
}
