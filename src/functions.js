import { AGENTS } from '../shared/roster.js';

// Hasil kerja dikelompokkan menurut fungsi bisnis, bukan menurut konektor atau agennya. LinkedIn adalah kanal Social
// Media, dan iklan berbayar punya fungsinya sendiri. Laporan lama tetap memakai ID, jenis, dan isinya; hanya
// pengelompokannya yang mengikuti daftar ini.
export const FUNCTIONS = [
  { id: 'sales-pick-up', name: 'Sales & Pick Up', about: 'Produksi menurut tanggal booking', agents: ['revenue-yield'], kinds: ['pick-up', 'sales-production', 'channels', 'room-production', 'hours'] },
  { id: 'pricing-yielding', name: 'Pricing & Yielding', about: 'Kamar terisi, pace, dan harga tampil', agents: ['rate-parity', 'ota-rank'], kinds: ['prices', 'pricing', 'on-the-books', 'compset', 'ota-rank'] },
  { id: 'social-media', name: 'Social Media', about: 'Performa organik setiap kanal', agents: ['social-media'], kinds: ['social-media', 'linkedin'] },
  { id: 'paid-media', name: 'Paid Media', about: 'Iklan, website, dan WhatsApp', agents: ['google-ads', 'meta-ads'], kinds: ['ads', 'audience'] },
  { id: 'repeat-guest', name: 'Guest Analytics', about: 'Tamu yang kembali dan kepuasannya, tanpa data pribadi', agents: [], kinds: ['repeat-guest'] },
  { id: 'operations', name: 'Operations', about: 'Guest Happiness dan kesiapan kamar', agents: ['operations-desk'], kinds: ['guest-happiness'] },
  { id: 'b2b-mail', name: 'B2B', about: 'Tindak lanjut kontak dan email', agents: ['grun-mail'], kinds: ['b2b', 'mailbox'] },
];
export const functionById = (id) => FUNCTIONS.find((item) => item.id === id);
export const functionOfKind = (kind) => FUNCTIONS.find(({ kinds }) => kinds.includes(kind));
export const functionOfAgent = (agent) => FUNCTIONS.find(({ agents }) => agents.includes(agent));
// Topik briefing di fungsi bisnisnya. LinkedIn, Forecast VHP, atau harga tampil adalah asal datanya, bukan kategori.
const TOPICS = {
  penjualan: ['sales-pick-up', 'Pick Up'], langsung: ['sales-pick-up', 'VHP langsung'], yielding: ['pricing-yielding', 'Harga tampil'], inap: ['pricing-yielding', 'Forecast VHP'],
  sosial: ['social-media', 'LinkedIn'], tamu: ['operations', 'Guest Happiness'], b2b: ['b2b-mail', 'Sales CRM'],
};
// Fungsi satu temuan, asal datanya ("LinkedIn · Stilt Studios"), dan satuan angkanya tanpa nama brand.
export function placeOf({ topic, property, lead }) {
  const [id, name] = TOPICS[topic] || [];
  const brand = topic === 'sosial' && /^tayangan (.+)$/.exec(lead?.unit || '')?.[1];
  return { fn: functionById(id), scope: [name, brand || property].filter(Boolean).join(' · '), unit: brand ? 'tayangan' : lead?.unit || '', brand: brand || '' };
}
// Agen dengan bagiannya sendiri di dalam satu fungsi langsung membuka bagian itu.
const PRESET = { 'google-ads': 'platform=google-ads', 'meta-ads': 'platform=meta-ads' };
export const presetOf = (agent) => PRESET[agent] || '';

// ---------- alamat ----------
// Semua alamat selain '' berada di halaman Koordinator. Alamat kantor versi lama, termasuk yang tersimpan di briefing
// dan notifikasi lama, diterjemahkan ke sini; tidak ada alamat yang membuka panel di Kantor.
export const PAGE = 'ruang-koordinator';
export const REPORT_VIEW = 'laporan';
export const AGENT_VIEW = 'agen';
export const FUNCTION_VIEW = 'fungsi';
export const ARCHIVE_VIEW = 'arsip';
export const CARD_VIEW = 'pilihan'; // fungsi atau versi yang sedang tampil di area laporan utama
const VERSION = /^\d{4}-\d{2}-\d{2}\.\d+$/;
const REPORT_ID = /^(?:[0-9a-f-]{36}|\d{4}-\d{2}-\d{2}\.\d+(?:\.[a-z-]+)?)$/;
const FILTER = /^[a-z]+$/;

export const pageHash = (view, id, query) => `#${[PAGE, view, id].filter(Boolean).join('/')}${query ? `?${query}` : ''}`;
const clean = (query) => new URLSearchParams([...new URLSearchParams(query)].filter(([name, value]) => FILTER.test(name) && value && value.length <= 40)).toString();

// null berarti Kantor; selain itu { view, id, query } di halaman Koordinator.
export function readHash(hash) {
  const [path, query = ''] = hash.replace(/^#/, '').split('?');
  let parts = [];
  try { parts = decodeURIComponent(path).split('/'); } catch { return null; }
  const [first, view = '', id = '', version = ''] = parts;
  const at = (name, value = '', filter = '') => ({ view: name, id: value, query: clean(filter) });
  if (first === 'social-media' && view === 'linkedin') {
    return VERSION.test(version) ? at(REPORT_VIEW, `${version}.social-media`)
      : at(FUNCTION_VIEW, 'social-media', `platform=linkedin${['grun-resorts', 'stilt-studios'].includes(id) ? `&brand=${id}` : ''}`);
  }
  if (first === 'reporting-desk' && view === 'sales-production') return at(FUNCTION_VIEW, 'sales-pick-up', VERSION.test(id) ? `versi=${id}` : '');
  if (first === 'coordinator') return at('');
  if (AGENTS.some((agent) => agent.id === first) || functionOfAgent(first)) return at(AGENT_VIEW, first);
  if (first !== PAGE) return null;
  if (view === 'morning-board') return VERSION.test(id) ? at(REPORT_VIEW, id) : at(''); // alamat lama Morning Board
  if (view === REPORT_VIEW && REPORT_ID.test(id)) return at(view, id);
  if (view === FUNCTION_VIEW && functionById(id)) return at(view, id, query);
  if (view === CARD_VIEW && (functionById(id) || REPORT_ID.test(id))) return at(view, id);
  if (view === AGENT_VIEW) return at(view, id !== 'coordinator' && (functionOfAgent(id) || AGENTS.some((agent) => agent.id === id)) ? id : '');
  return at(view === ARCHIVE_VIEW ? view : '');
}
