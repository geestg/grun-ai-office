// Membangkitkan fixtures/derived/<skenario>.json: fixture asli ditambah blok "derived" hasil derive.mjs,
// supaya skor, pita, prioritas, status, rasio, dan level dihitung kode, bukan oleh model.
// Jalankan: node rooms/operations-performance/fixtures/build-derived.mjs           (tulis ulang)
//           node rooms/operations-performance/fixtures/build-derived.mjs --check   (gagal bila ada selisih)
import { readdirSync, readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { BELUM, derive } from './derive.mjs';

const dir = new URL('./', import.meta.url);
export const OUT_DIR = new URL('derived/', dir);
export const MAX_BYTES = 32 * 1024; // batas laporan di backend/src/hermes.rs

const CASE_KEYS = ['base_score', 'whatsapp_penalty', 'effective_score', 'band', 'cap_applied', 'open_incidents',
  'referee_conflict', 'referee_note', 'priority_group', 'priority_rank', 'status', 'departs_today', 'missing',
  'senior_owner_overdue', 'claim_without_evidence', 'escalation'];

const RAW_KEEP = new Set(['target']);

export const scenarios = () => readdirSync(dir).filter((f) => f.endsWith('.json')).map((f) => f.slice(0, -5)).sort();

export function buildDerived(fx) {
  const d = derive(fx);
  const out = structuredClone(fx);
  if (Array.isArray(out.cases)) {
    out.cases = out.cases.map((c) => {
      const got = { ...d.cases[c.id], priority_rank: d.priority.includes(c.id) ? d.priority.indexOf(c.id) + 1 : null };
      return { ...c, derived: Object.fromEntries(CASE_KEYS.map((k) => [k, got[k]])) };
    });
  }
  if (Array.isArray(out.checkouts)) {
    out.checkouts = out.checkouts.map((co) => ({ ...co, derived: { followup_status: d.checkouts[co.id] } }));
  }
  for (const [id, src] of Object.entries(out.sources)) src.derived = { freshness: d.sources[id] };
  if (Array.isArray(out.readiness?.days) && Array.isArray(d.readiness.days)) {
    out.readiness.days = out.readiness.days.map((day, i) => {
      const r = d.readiness.days[i];
      return { ...day, derived: { breakfast_per_server: r.breakfast, desk_per_agent: r.desk,
        housekeeping_per_stylist: r.housekeeping, level: r.level, staff_note: r.staff_note } };
    });
  }
  // Angka mentah indikator yang tidak tersedia (sumber gagal dibaca, terlambat, atau tanpa laporan) dikosongkan,
  // sehingga yang bisa disajikan hanya derived.indicators.<x>.reason. Field definisi (target, unit, periode) tetap.
  for (const [key, x] of Object.entries(out.indicators || {})) {
    if (d.indicators[key]?.value !== null) continue;
    for (const [k, v] of Object.entries(x)) if (typeof v === 'number' && !RAW_KEEP.has(k)) x[k] = null;
  }
  const r = d.readiness;
  out.derived = {
    rules_status: 'USULAN: belum dikonfirmasi pemilik proses',
    generated_by: 'rooms/operations-performance/fixtures/derive.mjs',
    fixture_id: d.fixture_id,
    cases_section: d.cases_section,
    cases_confirmed_note: d.cases_confirmed_note,
    priority: d.priority,
    readiness: r === BELUM ? BELUM
      : { in_house: r.in_house, arrivals: r.arrivals, departures: r.departures, roster: r.roster,
        confirmed_note: r.confirmed_note },
    indicators: d.indicators,
    gaps: d.gaps,
    conflicts: d.conflicts,
  };
  return out;
}

export const serialize = (x) => `${JSON.stringify(x, null, 2)}\n`;

export function render(name) {
  return serialize(buildDerived(JSON.parse(readFileSync(new URL(`${name}.json`, dir), 'utf8'))));
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const check = process.argv.includes('--check');
  mkdirSync(OUT_DIR, { recursive: true });
  let stale = 0;
  for (const name of scenarios()) {
    const text = render(name);
    const target = new URL(`${name}.json`, OUT_DIR);
    const size = Buffer.byteLength(text);
    if (size > MAX_BYTES) throw new Error(`${name}: ${size} B melebihi ${MAX_BYTES} B`);
    if (check) {
      let current = null;
      try { current = readFileSync(target, 'utf8'); } catch { /* belum ada */ }
      if (current !== text) { stale += 1; console.error(`selisih: derived/${name}.json`); }
    } else {
      writeFileSync(target, text);
      console.log(`derived/${name}.json ${size} B`);
    }
  }
  if (stale) process.exit(1);
}
