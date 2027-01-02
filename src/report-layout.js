import { chart } from './chart.js';
import { dataDate, el, figures, meaningful } from './reports.js';

// Satu susunan untuk setiap laporan, analisis fungsi bisnis, dan temuan Morning Board: angka utama, grafik utama, temuan,
// rekomendasi, lalu grafik lainnya. Tabel, metodologi, sumber, dan kelengkapan ada di PDF dan HTML. Kepalanya digambar reader.js.
export const KPIS = 5;
export const TOP = 3;

// Setiap grafik satu pandangan. Grafik dengan skala bersama dibaca berdampingan, jadi dihitung satu.
export function viewsOf(sections) {
  const out = [];
  for (const section of sections.filter((item) => item.chart)) {
    const last = out.at(-1);
    if (section.chart.shared && last?.shared) last.sections.push(section);
    else out.push({ title: section.title, shared: Boolean(section.chart.shared), sections: [section] });
  }
  for (const view of out) if (view.sections.length > 1) view.title = view.sections[0].chart.title;
  return out;
}
// Paling banyak tiga temuan yang tidak mengulang angka utama, dan tiga rekomendasi.
export function summaryOf({ findings, recommendations, kpis, decisions = [], accuracy }) {
  const told = meaningful(findings, kpis.slice(0, KPIS));
  return { insights: told.slice(0, TOP), actions: recommendations.slice(0, TOP), decided: decisions.slice(0, TOP), accuracy };
}
// `decided` berisi keputusan manager per rekomendasi, misalnya "Disetujui 2 Januari 2027 · R-2026-53-01". `accuracy` baru
// terisi setelah ada hasil yang dibandingkan dengan prediksinya.
export function points({ insights, actions, decided = [], accuracy }) {
  const list = (title, tag, items, after) => items.length > 0 && el('section', {}, el('h4', { textContent: title }), el(tag, { className: 'points' }, ...items.map((text, at) => el('li', {}, text, tag === 'ol' && decided[at] && el('small', { textContent: decided[at] })))), after && el('small', { textContent: after }));
  return el('div', { className: 'summary' }, list('Temuan', 'ul', insights), list('Rekomendasi', 'ol', actions, accuracy));
}

// ---------- isi laporan ----------
// Semua grafik tampil langsung: yang utama selebar kolom bacanya, selebihnya berdampingan di bawahnya. `kept` berisi grafik
// yang sudah tampil menurut judul bagiannya. Grafik dengan bentuk yang sama dipakai lagi, jadi batang dan garisnya
// bergerak dari nilai lama saat filternya diganti.
// `onPick` diterima kalender: satu kotak memilih properti dan malamnya.
export function reportBody(document, { kept, onPick } = {}) {
  const [lead, ...others] = viewsOf(document.sections);
  const drawn = (section) => {
    const old = kept?.get(section.title);
    const figure = old?.renew(section.chart) ? old : chart(section.chart, { full: true, ...(section.chart.calendar && { onPick }) });
    figure.dataset.section = section.title;
    return figure;
  };
  // Dua grafik dengan pertanyaan yang sama, misalnya dua platform, dibedakan dengan nama bagiannya.
  const purposes = [lead, ...others].filter(Boolean).map(({ sections }) => sections[0].chart.purpose);
  const headingOf = ({ title, sections: [{ chart: { purpose } }] }) => (purposes.filter((other) => other === purpose).length > 1 ? title : purpose);
  const view = (item, className) => {
    const { sections } = item;
    const node = el('section', { className }, el('h4', { textContent: headingOf(item) }), sections.length === 1 ? drawn(sections[0])
      : el('div', { className: 'multiples', role: 'group', ariaLabel: sections[0].chart.purpose }, ...sections.map((section) => el('div', {}, el('h5', { textContent: section.title }), drawn(section)))));
    node.dataset.form = sections.length === 1 ? sections[0].chart.form : 'multiples';
    return node;
  };
  const summary = points(summaryOf(document));
  // Kalender harga dan harga setiap penjualnya memakai seluruh lebar, selebihnya berbagi baris.
  const wide = ({ sections: [{ chart: { calendar, details } }] }) => Boolean(calendar || details);
  const rows = [others.filter(wide), others.filter((item) => !wide(item))].filter((items) => items.length);
  return el('div', { className: `report-body${lead ? '' : ' plain'}` }, lead && view(lead, 'primary-view'), summary.childElementCount > 0 && summary,
    ...rows.map((items) => el('div', { className: `charts${wide(items[0]) ? ' wide' : ''}` }, ...items.map((item) => view(item, 'view')))));
}
export const reportKpis = (document, from) => figures({ kpis: document.kpis.slice(0, KPIS) }, from);

// ---------- konteks percakapan ----------
// Yang ikut bersama pertanyaan manajer: laporan tersimpan menurut ID dan versinya, atau analisis menurut filternya.
export const editionOf = (id) => /^\d{4}-\d{2}-\d{2}\.\d+/.exec(id)?.[0] || id.slice(0, 8);
export function reportSubject(entry) {
  const [name] = entry.title.replace(/^Laporan /, '').split(' · ');
  return { key: `laporan:${entry.id}`, report: entry.id, kind: entry.kind, property: entry.property,
    label: [name, entry.property, dataDate(entry.period), `versi ${editionOf(entry.id)}`].filter(Boolean).join(' · ') };
}
export function moduleSubject(fn, query, { filters = [], document = null } = {}) {
  const chosen = filters.filter(({ name }) => !['periode', 'rentang'].includes(name)).map(({ value, options }) => options.find(([id]) => id === value)?.[1]);
  const spans = filters.filter(({ name }) => name === 'rentang').map(({ value, options }) => options.find(([id]) => id === value)?.[1]);
  return { key: `fungsi:${fn.id}?${query}`, module: fn.id, query, kind: document?.kind, property: document?.property || '',
    label: [...new Set([fn.name, ...chosen, document && dataDate(document.period), ...spans])].filter(Boolean).join(' · ') };
}
