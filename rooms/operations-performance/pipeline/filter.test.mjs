import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  filterBundle, filterSource, toRole, SOURCES, ROLES, ROLE_UNKNOWN, MASKED,
} from './filter.mjs';

const raw = JSON.parse(readFileSync(new URL('./raw-sintetis.json', import.meta.url), 'utf8'));
const out = filterBundle(raw);
const rows = id => out.data[id].rows;
const digits = s => String(s).replace(/\D/g, '');

function strings(o, acc = []) {
  if (typeof o === 'string') acc.push(o);
  else if (Array.isArray(o)) o.forEach(x => strings(x, acc));
  else if (o && typeof o === 'object') for (const [k, v] of Object.entries(o)) { acc.push(k); strings(v, acc); }
  else if (o != null) acc.push(String(o));
  return acc;
}

test('fixture mentah sintetis dan memang memuat semua kanari', () => {
  assert.equal(raw.synthetic, true);
  const all = JSON.stringify(raw);
  for (const c of raw.canaries) assert.ok(all.includes(JSON.stringify(c).slice(1, -1)), `kanari tidak ada di fixture: ${c}`);
});

test('tidak ada kanari (nama, booking, kontak, chat, ulasan, nama petugas, pemberian) di data untuk Luna', () => {
  const vals = strings(out.data);
  const low = vals.map(v => v.toLowerCase());
  for (const c of raw.canaries) {
    assert.ok(!low.some(v => v.includes(c.toLowerCase())), `bocor: ${c}`);
    const d = digits(c);
    if (d.length >= 6) assert.ok(!vals.some(v => typeof v === 'string' && /\D/.test(v) && digits(v).includes(d)), `bocor (digit): ${c}`);
  }
});

test('audit hanya berisi nama kolom dan jumlah, tanpa nilai terlarang', () => {
  const s = JSON.stringify(out.audit).toLowerCase();
  for (const c of raw.canaries) assert.ok(!s.includes(c.toLowerCase()), `audit bocor: ${c}`);
  const gos = out.audit.find(a => a.source === 'SRC-GOS-INSIDEN');
  for (const k of ['action', 'guest_name', 'booking_no', 'guest_phone', 'guest_email', 'giveaway_idr', 'catatan_internal']) {
    assert.ok(gos.dropped_columns.includes(k), `kolom tidak tercatat dibuang: ${k}`);
  }
  assert.equal(gos.masked, 0);
});

test('baris keluaran hanya memuat kolom allowlist', () => {
  for (const [id, spec] of Object.entries(SOURCES)) {
    if (spec.kind !== 'rows') continue;
    for (const r of rows(id)) for (const k of Object.keys(r)) assert.ok(k in spec.fields, `${id}: kolom ${k} lolos`);
  }
  assert.deepEqual(Object.keys(out.data['SRC-REVIEW-DB']).sort(), ['per_platform', 'period', 'source', 'synced_at']);
  assert.deepEqual(Object.keys(out.data['SRC-ROSTER']).sort(), ['covers', 'per_date', 'source']);
});

test('allowlist tidak memuat nama kolom identitas', () => {
  const bad = /name|nama|phone|telp|email|booking|reserv|chat|text|isi|kontak|contact|giveaway|pemberian|wa_/i;
  for (const [id, spec] of Object.entries(SOURCES)) {
    for (const k of spec.kind === 'rows' ? Object.keys(spec.fields) : spec.reads) assert.ok(!bad.test(k), `${id}: ${k}`);
  }
});

test('nama petugas diganti peran; nama tanpa peta menjadi "peran belum tersedia"', () => {
  const [a, b] = rows('SRC-GOS-INSIDEN');
  assert.equal(a.solved_by, 'FO Manager');
  assert.equal(a.checkout_by, 'FO Manager');
  assert.equal(a.followup_by, ROLE_UNKNOWN);
  assert.equal(b.solved_by, 'Ops Manager');
  assert.equal(b.checkout_by, 'FO Manager');
  const [c1, c2] = rows('SRC-CHECKOUT-SKOR');
  assert.equal(c1.recorded_by, 'FO Manager');
  assert.equal(c2.recorded_by, ROLE_UNKNOWN);
  for (const id of ['SRC-GOS-INSIDEN', 'SRC-CHECKOUT-SKOR']) {
    for (const r of rows(id)) for (const k of ['solved_by', 'checkout_by', 'followup_by', 'recorded_by']) {
      if (k in r) assert.ok(ROLES.includes(r[k]) || r[k] === ROLE_UNKNOWN, `${id}.${k}=${r[k]}`);
    }
  }
  assert.equal(toRole('Sintetis X', { 'Sintetis X': 'Sintetis X' }), ROLE_UNKNOWN, 'peta ke bukan-peran ditolak');
  assert.equal(toRole('constructor', {}), ROLE_UNKNOWN);
});

test('teks yang memuat nama tamu, telepon, atau nomor booking disamarkan; ID berisi nomor booking dibuang', () => {
  const [a, b] = rows('SRC-GOS-INSIDEN');
  assert.equal(a.category, 'AC');
  assert.equal(b.closure_evidence_ref, null);
  assert.equal(a.case_id, 'GH-UL-901');
  const [w1, w2] = rows('SRC-WA-SCAN');
  assert.deepEqual(w1, { complaint_category: 'AC bising', room_code: 'V12', received_at: '2026-12-20T07:45:00+08:00' });
  assert.equal(w2.complaint_category, MASKED);
  const wb = rows('SRC-REPORT-WB')[0];
  assert.equal(wb.definition, 'Total F&B + aktivitas dibagi malam tamu');
});

test('action dibuang walaupun nama sintetis hanya terdapat dalam teks tindakan', () => {
  const name = 'Sintetis Alfa';
  const { data, audit } = filterSource('SRC-GOS-INSIDEN', [
    { category: 'AC', action: `Tindak lanjut untuk ${name}` },
  ]);
  assert.deepEqual(data.rows, [{ category: 'AC' }]);
  assert.deepEqual(audit.dropped_columns, ['action']);
  assert.ok(!JSON.stringify({ data, audit }).includes(name));
});

test('nilai di luar tipe menjadi null (skor 11)', () => {
  assert.equal(rows('SRC-CHECKOUT-SKOR')[0].checkout_score, 4);
  assert.equal(rows('SRC-CHECKOUT-SKOR')[1].checkout_score, null);
  assert.deepEqual(rows('SRC-PMS')[0], { date: '2026-12-21', in_house: 18, arrivals: 4, departures: 5, room_nights: 18, synced_at: '2026-12-21T06:00:00+08:00' });
});

test('ulasan hanya keluar sebagai jumlah per platform', () => {
  assert.deepEqual(out.data['SRC-REVIEW-DB'], {
    source: 'SRC-REVIEW-DB', period: '2026-12-15/2026-12-20', synced_at: '2026-12-21T05:00:00+08:00',
    per_platform: { Google: { reviews: 2, low: 1, unanswered: 1 }, Booking: { reviews: 2, low: 1, unanswered: 1 } },
  });
});

test('jadwal petugas hanya keluar sebagai jumlah per peran per tanggal', () => {
  assert.deepEqual(out.data['SRC-ROSTER'], {
    source: 'SRC-ROSTER', covers: '2026-12-21/2026-12-22',
    per_date: {
      '2026-12-21': { Server: 2, 'Desk Agent': 1, Stylist: 1 },
      '2026-12-22': { Server: 0, 'Desk Agent': 0, Stylist: 1 },
    },
  });
});

test('sumber tak dikenal dan bentuk data salah ditolak', () => {
  assert.throws(() => filterSource('SRC-VHP', []), /sumber tidak dikenal/);
  assert.throws(() => filterSource('__proto__', []), /sumber tidak dikenal/);
  assert.throws(() => filterSource('constructor', []), /sumber tidak dikenal/);
  assert.throws(() => filterSource('SRC-PMS', { date: '2026-12-21' }), /array/);
  assert.throws(() => filterBundle({ sources: { 'SRC-CRM': [{ x: 1 }] } }), /sumber tidak dikenal/);
});

test('kolom baru yang tidak dikenal tidak pernah lolos (tolak bawaan)', () => {
  const r = filterSource('SRC-PMS', [{ date: '2026-12-21', in_house: 1, kolom_baru: 'Sintetis Ayu Prameswari' }]);
  assert.deepEqual(r.data.rows, [{ date: '2026-12-21', in_house: 1 }]);
  assert.deepEqual(r.audit.dropped_columns, ['kolom_baru']);
});

test('staff_roles tidak ikut ke keluaran', () => {
  assert.ok(!('staff_roles' in out.data));
  assert.deepEqual(Object.keys(out.data).sort(), Object.keys(raw.sources).sort());
});
