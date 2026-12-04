export const OFFICE = { name: 'GRÜN AI Office', subtitle: 'Sales & Marketing · GRÜN Resorts & Stilt Studios' };
export const SKIN = ['#f3d2b3', '#e3b48a', '#c98f62', '#a97047', '#8a5a38'];

export const DIVISIONS = [
  { id: 'coordination', name: 'Koordinasi', color: '#376957', row: 1, col: 2 },
  { id: 'distribution', name: 'Distribusi OTA', color: '#4d766e', row: 2, col: 1 },
  { id: 'social', name: 'Social Media', color: '#877356', row: 2, col: 2 },
  { id: 'paid', name: 'Paid Media', color: '#586d7e', row: 2, col: 3 },
  { id: 'revenue', name: 'Revenue & Yield', color: '#727a50', row: 3, col: 1 },
  { id: 'mail', name: 'GRÜN Mail', color: '#80696a', row: 3, col: 2 },
];

const roster = [
  {
    id: 'coordinator', division: 'coordination', name: 'Koordinator', role: 'Koordinasi lintas divisi',
    focus: 'memahami tujuan manajer, menemukan spesialis, membagi pekerjaan, dan merangkum bukti',
    skills: [{ id: 'coordination', name: 'Koordinasi tugas', tags: ['koordinasi', 'laporan', 'delegasi'] }],
    quick: ['Rangkum prioritas Sales & Marketing hari ini', '/tim Susun pemeriksaan rank OTA dan paritas untuk Uluwatu'],
    leader: true, gender: 'F', look: { skin: 2, hair: '#392a24', style: 'bun' },
  },
  {
    id: 'ota-rank', division: 'distribution', name: 'Rank OTA', role: 'Visibilitas OTA',
    focus: 'posisi properti di hasil pencarian, kondisi pengamatan, cakupan peringkat, dan ketersediaan',
    skills: [{ id: 'ota-ranking', name: 'Analisis peringkat OTA', tags: ['ota', 'rank', 'booking.com', 'traveloka'] }],
    quick: ['Susun format observasi peringkat OTA untuk Uluwatu'],
    gender: 'M', look: { skin: 3, hair: '#272526', style: 'short' },
  },
  {
    id: 'rate-parity', division: 'distribution', name: 'Paritas Tarif', role: 'Kesetaraan tarif',
    focus: 'mencocokkan tarif OTA dengan booking engine menurut kamar, tamu, pajak, dan syarat tarif',
    skills: [{ id: 'rate-parity', name: 'Analisis paritas tarif', tags: ['ota', 'paritas', 'tarif', 'booking engine'] }],
    quick: ['Buat kriteria tarif OTA dan website yang sebanding'],
    gender: 'F', look: { skin: 1, hair: '#46352d', style: 'bun' },
  },
  {
    id: 'social-media', division: 'social', name: 'Social Media', role: 'Analitik konten organik',
    focus: 'metrik konten dan pengikut menurut merek, akun, format, dan periode',
    skills: [{ id: 'social-analytics', name: 'Analitik media sosial organik', tags: ['linkedin', 'instagram', 'facebook', 'pinterest', 'tiktok'] }],
    quick: ['Rancang laporan LinkedIn untuk Grün Resorts dan Stilt Studios'],
    gender: 'F', look: { skin: 2, hair: '#332825', style: 'bun' },
  },
  {
    id: 'meta-ads', division: 'paid', name: 'Meta Ads', role: 'Analitik iklan Meta',
    focus: 'belanja iklan, kreatif, chat WhatsApp, atribusi, dan booking per penawaran',
    skills: [{ id: 'meta-ads-analysis', name: 'Analisis Meta Ads', tags: ['meta', 'ads', 'iklan', 'atribusi', 'whatsapp'] }],
    quick: ['Jelaskan data yang diperlukan untuk mencocokkan iklan Meta dengan booking'],
    gender: 'M', look: { skin: 2, hair: '#292b30', style: 'short' },
  },
  {
    id: 'google-ads', division: 'paid', name: 'Google Ads', role: 'Analitik iklan Google',
    focus: 'kampanye Google, kata kunci, search term, belanja, CPA, dan purchase terverifikasi',
    skills: [{ id: 'google-ads-analysis', name: 'Analisis Google Ads', tags: ['google ads', 'kampanye', 'kata kunci', 'purchase'] }],
    quick: ['Susun pemeriksaan konversi Purchase pada Google Ads'],
    gender: 'F', look: { skin: 0, hair: '#3f392e', style: 'bun' },
  },
  {
    id: 'revenue-yield', division: 'revenue', name: 'Revenue & Yield', role: 'Analitik pendapatan',
    focus: 'data VHP, okupansi, ADR, RevPAR, OTB, pickup, pace, dan proyeksi pendapatan',
    skills: [{ id: 'revenue-analysis', name: 'Analisis Revenue & Yield', tags: ['vhp', 'revenue', 'yield', 'otb', 'pickup'] }],
    quick: ['Definisikan snapshot OTB untuk laporan pickup'],
    gender: 'M', look: { skin: 4, hair: '#242525', style: 'short' },
  },
  {
    id: 'grun-mail', division: 'mail', name: 'GRÜN Mail', role: 'Triage kotak masuk',
    focus: 'mengelompokkan email berdasarkan urgensi, merangkum tindak lanjut, dan menyiapkan draf untuk diperiksa staf',
    skills: [{ id: 'mail-triage', name: 'Triage dan ringkasan email', tags: ['email', 'mail', 'inbox', 'tindak lanjut'] }],
    quick: ['Buat format ringkasan email masuk untuk manajer'],
    gender: 'F', look: { skin: 3, hair: '#352624', style: 'bun' },
  },
];

export const AGENTS = roster.map((agent) => ({ active: true, ...agent }));
export const agentById = (id) => AGENTS.find((agent) => agent.id === id);
export const divisionById = (id) => DIVISIONS.find((division) => division.id === id);
export const agentsOf = (id) => AGENTS.filter((agent) => agent.division === id);

export function discoverAgents(skill = '') {
  const query = skill.trim().toLowerCase();
  return AGENTS.filter((agent) => agent.active && (!query || agent.skills.some((item) =>
    [item.id, item.name, ...item.tags].some((value) => value.toLowerCase().includes(query))
  )));
}
