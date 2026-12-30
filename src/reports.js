import { getCode } from './chat.js';
import { icon } from './icons.js';

// Laporan terbit dan hasil terjadwal agen. Angka datang sudah diformat dan diperiksa backend;
// di sini hanya panjang batang grafik yang dihitung.
const cache = new Map();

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
    const button = el('button', { type: 'button', className: 'retry', innerHTML: icon('download') }, label);
    button.dataset.format = format;
    button.dataset.focus = format;
    button.addEventListener('click', async () => {
      button.disabled = true;
      try { await download(card.id, format); } catch (error) {
        if (error.code === 401) onNeedCode();
        button.lastChild.textContent = 'Gagal, coba lagi';
        setTimeout(() => { button.lastChild.textContent = label; }, 2500);
      } finally { button.disabled = false; }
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
// Satu bentuk status di semua tempat: titik, Lengkap atau Parsial, lalu tanggal datanya.
export const statusLabel = ({ status, period, synthetic }) => el('span', { className: `data-status ${status === 'lengkap' ? 'complete' : 'partial'}`,
  textContent: [status === 'lengkap' ? 'Lengkap' : 'Parsial', dataDate(period) ? `data ${dataDate(period)}` : 'tanggal data belum tersedia', synthetic && 'data contoh'].filter(Boolean).join(' · ') });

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

function chart(section) {
  const { chart: spec, rows, values } = section;
  const top = Math.max(...values.map((value) => value ?? 0), 0);
  const size = (value) => (top ? Math.max(value / top, value > 0 ? 0.01 : 0) : 0);
  const items = rows.map((cells, at) => ({ name: cells[0] ?? '', shown: cells[spec.column] ?? 'belum tersedia', value: values[at] })).slice(0, spec.time ? undefined : 15);
  const plot = el('div', { className: spec.time ? 'plot time' : 'plot' }, ...items.map(({ name, shown, value }, at) => {
    const bar = el('i');
    const item = el('div', { className: value === null ? 'empty' : '' });
    item.dataset.tip = `${name}: ${shown}`;
    if (value !== null) { bar.style.setProperty('--pct', size(value)); bar.style.setProperty('--size', `${size(value) * 100}%`); }
    if (!spec.time) { item.append(el('span', { textContent: name }), el('b', {}, bar), el('em', { textContent: shown })); return item; }
    // Label tanggal jarang, supaya tidak bertumpuk pada periode panjang.
    const every = Math.ceil(items.length / 7);
    item.append(bar, el('small', { textContent: (items.length - 1 - at) % every ? '' : `${Number(name.slice(8, 10))}/${Number(name.slice(5, 7))}` }));
    return item;
  }));
  return el('figure', {}, el('figcaption', { textContent: spec.title }), plot);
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

const sectionOf = (section) => el('section', {}, el('h4', { textContent: section.title }), section.chart && chart(section),
  section.chart ? more('Tabel', table(section)) : table(section), section.note && el('p', { className: 'note', textContent: section.note }));
const list = (title, items) => el('div', {}, el('h4', { textContent: title }), el('ul', {}, ...items.map((textContent) => el('li', { textContent }))));

// Isi satu laporan di bawah deretan KPI-nya: analisis, rekomendasi, grafik, tabel, celah data, dan sumbernya.
export function body(document) {
  const analysis = meaningful(document.findings, document.kpis);
  const lead = document.sections.find((section) => section.chart) || document.sections[0];
  const rest = document.sections.filter((section) => section !== lead);
  const gaps = document.gaps.length > 0 && el('section', {}, el('h4', { textContent: 'Data yang belum tersedia' }),
    el('dl', { className: 'gaps' }, ...document.gaps.flatMap(({ title, reason }) => [el('dt', { textContent: title }), el('dd', { textContent: reason })])));
  const sources = el('section', {}, el('h4', { textContent: 'Sumber dan proses' }),
    el('ul', {}, ...document.origins.map((origin) => el('li', { textContent: `${origin.name}: ${origin.scope}. ${origin.time ? `Waktu sumber ${origin.time}` : 'Waktu sumber belum tersedia'}, ${origin.status}.` }))),
    document.steps.length > 0 && el('ol', {}, ...document.steps.map((step) => el('li', { textContent: `${step.agent}: ${step.done}.` }))));
  return [
    el('div', { className: 'reading' }, list('Analisis', analysis.length ? analysis : document.findings), list('Rekomendasi', document.recommendations)),
    lead && sectionOf(lead),
    ...rest.map(sectionOf), gaps, sources,
  ].filter(Boolean);
}

// Kartu di bawah jawaban Koordinator: laporannya sendiri dibaca di halaman.
export function reportCard(card, { onOpen, onNeedCode }) {
  const open = el('button', { type: 'button', className: 'retry primary', textContent: 'Buka laporan' });
  open.addEventListener('click', () => onOpen(card.id));
  const node = el('div', { className: 'report-card' }, statusLabel(card), el('div', { className: 'report-actions' }, open, ...downloads(card, onNeedCode)));
  node.dataset.report = card.id;
  return node;
}
