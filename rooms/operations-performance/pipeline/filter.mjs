// Penyaring kolom Tahap 4: data mentah per sumber -> data yang boleh dibaca Luna.
// Dasar: permintaan-keputusan.md §4 (kolom yang boleh dikirim) dan §5 (disamarkan / tidak dikirim).
// Semua aturan di sini [USULAN] sampai pemilik proses mengisi kolom Keputusan.
//
// Prinsip:
// 1. Tolak bawaan: hanya kolom di allowlist yang lolos; kolom lain dibuang (namanya dicatat di audit, nilainya tidak).
// 2. Setiap kolom yang lolos divalidasi menurut tipenya; nilai yang tidak sesuai tipe diganti null.
// 3. Nama petugas tidak pernah lolos: kolom peran hanya menerima nilai dari ROLES, atau nama yang dipetakan
//    ke peran lewat staffRoles. Selain itu menjadi "peran belum tersedia".
// 4. Teks pendek yang boleh lolos (misalnya kategori) dipindai: email, nomor telepon, dan nilai kolom
//    terlarang di baris yang sama (nama tamu, nomor booking, dsb.) membuat teks diganti "[disamarkan]".
//    Kolom action dibuang sampai pemilik proses menyetujui kategori tindakan.
// 5. Ulasan dan jadwal petugas hanya keluar sebagai jumlah; isi ulasan, nama pengulas, dan nama petugas tidak keluar.
// 6. Sumber yang tidak dikenal ditolak.

export const ROLE_UNKNOWN = 'peran belum tersedia';
export const MASKED = '[disamarkan]';

// Peran yang boleh muncul di data untuk Luna (sama dengan peran di fixture Tahap 3).
export const ROLES = Object.freeze([
  'Ops Manager', 'GM', 'FO Manager', 'Front Desk', 'Guest Relations', 'F&B Service', 'Restaurant Lead',
  'Engineering', 'Housekeeping', 'Server', 'Desk Agent', 'Stylist', 'Tamu (WhatsApp)',
]);

// Ulasan rendah [USULAN, sama dengan fixture]: ≤3★ atau ≤6/10, semua platform.
export const LOW_REVIEW = Object.freeze({ stars: 3, ten: 6 });

// Peran jadwal yang dihitung untuk blok kesiapan (§4: jumlah server, desk agent, stylist).
export const ROSTER_ROLES = Object.freeze(['Server', 'Desk Agent', 'Stylist']);

// Allowlist per sumber. kind 'rows': baris per baris, hanya kolom di `fields`.
// kind 'aggregate': baris mentah diringkas menjadi jumlah; hanya kolom di `reads` yang dibaca.
export const SOURCES = Object.freeze({
  'SRC-GOS-INSIDEN': {
    kind: 'rows',
    fields: {
      case_id: 'id', incident_id: 'id', room_code: 'room', category: 'short_text', logged_at: 'datetime',
      open: 'bool', solved_by: 'role', checkout_by: 'role', followup_by: 'role',
      closure_evidence_ref: 'id',
    },
  },
  'SRC-CHECKOUT-SKOR': {
    kind: 'rows',
    fields: { checkout_id: 'id', case_id: 'id', departure: 'date', checkout_score: 'score', recorded_by: 'role' },
  },
  'SRC-PMS': {
    kind: 'rows',
    fields: { date: 'date', in_house: 'count', arrivals: 'count', departures: 'count', room_nights: 'count', synced_at: 'datetime' },
  },
  'SRC-REPORT-WB': {
    kind: 'rows',
    fields: { period: 'period', spend_fnb_activities_idr: 'count', guest_nights: 'count', meals: 'count', definition: 'short_text' },
  },
  'SRC-WA-SCAN': {
    kind: 'rows',
    fields: { complaint_category: 'short_text', room_code: 'room', received_at: 'datetime' },
  },
  'SRC-REVIEW-DB': { kind: 'aggregate', reads: ['platform', 'review_date', 'rating', 'scale', 'answered', 'synced_at'], summarize: summarizeReviews },
  'SRC-ROSTER': { kind: 'aggregate', reads: ['date', 'role'], summarize: summarizeRoster },
});

const EMAIL = /[^\s@]+@[^\s@]+\.[^\s@]+/;
const PHONE = /(?:\+?\d[\d\s().-]{6,}\d)/; // ≥8 digit dengan pemisah umum
const ISO_DATE = /^\d{4}-\d{2}-\d{2}$/;
const ISO_DT = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}(:\d{2})?(Z|[+-]\d{2}:\d{2})$/;

function digits(s) { return String(s).replace(/\D/g, ''); }

// Nilai kolom yang TIDAK di allowlist pada baris yang sama: dipakai untuk mendeteksi kebocoran di teks yang lolos.
function forbiddenValues(row, allowed) {
  return Object.entries(row)
    .filter(([k, v]) => !allowed.has(k) && v != null && typeof v !== 'boolean' && String(v).trim().length >= 3)
    .map(([, v]) => String(v).trim());
}

function leaks(text, forbidden) {
  const t = text.toLowerCase();
  if (EMAIL.test(text) || PHONE.test(text)) return true;
  return forbidden.some(f => {
    if (t.includes(f.toLowerCase())) return true;
    const d = digits(f);
    return d.length >= 6 && digits(text).includes(d);
  });
}

export function toRole(value, staffRoles = {}) {
  if (typeof value !== 'string') return ROLE_UNKNOWN;
  const v = value.trim();
  if (ROLES.includes(v)) return v;
  const mapped = Object.hasOwn(staffRoles, v) ? staffRoles[v] : undefined;
  return ROLES.includes(mapped) ? mapped : ROLE_UNKNOWN;
}

function cell(type, value, forbidden, staffRoles, audit) {
  if (value == null) return null;
  switch (type) {
    case 'id': return typeof value === 'string' && /^[A-Z]{2,5}(-[A-Z0-9]{1,10}){1,3}$/.test(value) && !leaks(value, forbidden) ? value : null;
    case 'room': return typeof value === 'string' && /^[A-Z0-9-]{1,10}$/.test(value) ? value : null;
    case 'date': return typeof value === 'string' && ISO_DATE.test(value) ? value : null;
    case 'datetime': return typeof value === 'string' && ISO_DT.test(value) ? value : null;
    case 'period': return typeof value === 'string' && /^\d{4}-\d{2}-\d{2}\/\d{4}-\d{2}-\d{2}$/.test(value) ? value : null;
    case 'bool': return typeof value === 'boolean' ? value : null;
    case 'count': return Number.isInteger(value) && value >= 0 ? value : null;
    case 'score': return Number.isInteger(value) && value >= 0 && value <= 10 ? value : null;
    case 'role': return toRole(value, staffRoles);
    case 'short_text': {
      if (typeof value !== 'string') return null;
      const v = value.trim().slice(0, 200);
      if (leaks(v, forbidden)) { audit.masked += 1; return MASKED; }
      return v;
    }
    default: throw new Error(`tipe kolom tidak dikenal: ${type}`);
  }
}

function summarizeReviews(rows) {
  const per = {};
  let synced = null;
  for (const r of rows) {
    const platform = typeof r.platform === 'string' && /^[A-Za-z0-9 .]{1,30}$/.test(r.platform) ? r.platform : 'lainnya';
    const p = (per[platform] ??= { reviews: 0, low: 0, unanswered: 0 });
    p.reviews += 1;
    const low = r.scale === 5 ? r.rating <= LOW_REVIEW.stars : r.scale === 10 ? r.rating <= LOW_REVIEW.ten : false;
    if (Number.isFinite(r.rating) && low) p.low += 1;
    if (r.answered === false) p.unanswered += 1;
    if (typeof r.synced_at === 'string' && ISO_DT.test(r.synced_at) && (!synced || r.synced_at > synced)) synced = r.synced_at;
  }
  const dates = rows.map(r => r.review_date).filter(d => typeof d === 'string' && ISO_DATE.test(d)).sort();
  return { period: dates.length ? `${dates[0]}/${dates.at(-1)}` : null, synced_at: synced, per_platform: per };
}

function summarizeRoster(rows) {
  const per = {};
  for (const r of rows) {
    if (typeof r.date !== 'string' || !ISO_DATE.test(r.date) || !ROSTER_ROLES.includes(r.role)) continue;
    const d = (per[r.date] ??= Object.fromEntries(ROSTER_ROLES.map(x => [x, 0])));
    d[r.role] += 1;
  }
  const dates = Object.keys(per).sort();
  return { covers: dates.length ? `${dates[0]}/${dates.at(-1)}` : null, per_date: Object.fromEntries(dates.map(d => [d, per[d]])) };
}

// Saring satu sumber. Mengembalikan { data, audit }: `data` untuk Luna; `audit` hanya untuk operator
// (nama kolom yang dibuang dan jumlah teks yang disamarkan, tanpa nilai).
export function filterSource(sourceId, rows, { staffRoles = {} } = {}) {
  const spec = Object.hasOwn(SOURCES, sourceId) ? SOURCES[sourceId] : null;
  if (!spec) throw new Error(`sumber tidak dikenal: ${sourceId}`);
  if (!Array.isArray(rows)) throw new Error(`data ${sourceId} harus berupa array baris`);
  const allowed = new Set(spec.kind === 'rows' ? Object.keys(spec.fields) : spec.reads);
  const dropped = new Set();
  const audit = { source: sourceId, rows_in: rows.length, dropped_columns: [], masked: 0 };
  for (const r of rows) for (const k of Object.keys(r ?? {})) if (!allowed.has(k)) dropped.add(k);
  audit.dropped_columns = [...dropped].sort();

  if (spec.kind === 'aggregate') {
    const picked = rows.map(r => Object.fromEntries(spec.reads.filter(k => Object.hasOwn(r ?? {}, k)).map(k => [k, r[k]])));
    return { data: { source: sourceId, ...spec.summarize(picked) }, audit };
  }
  const data = rows.map(r => {
    const row = r ?? {};
    const forbidden = forbiddenValues(row, allowed);
    const out = {};
    for (const [k, type] of Object.entries(spec.fields)) {
      if (Object.hasOwn(row, k)) out[k] = cell(type, row[k], forbidden, staffRoles, audit);
    }
    return out;
  });
  return { data: { source: sourceId, rows: data }, audit };
}

// Saring semua sumber dalam satu paket mentah { sources: { <id>: [baris...] }, staff_roles?: {nama: peran} }.
// staff_roles hanya dipakai untuk pemetaan dan tidak pernah ikut ke keluaran.
export function filterBundle(raw) {
  const staffRoles = raw?.staff_roles ?? {};
  const out = { data: {}, audit: [] };
  for (const [id, rows] of Object.entries(raw?.sources ?? {})) {
    const r = filterSource(id, rows, { staffRoles });
    out.data[id] = r.data;
    out.audit.push(r.audit);
  }
  return out;
}
