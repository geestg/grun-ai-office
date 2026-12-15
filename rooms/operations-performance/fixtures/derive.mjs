// Turunan briefing Operations dari fixture sintetis. Aturan: ../docs/aturan-untuk-konfirmasi.md (masih usulan).
// Hanya membaca; tidak ada I/O jaringan. Dipakai tes fixture dan, bila disetujui, jalur baca Tahap 2.5.

export const BELUM = 'belum tersedia';
const HOUR = 3600e3;
const LEVELS = ['aman', 'ketat', 'titik macet'];
// Ambang hari sibuk (aturan §9): [batas ketat, batas titik macet]
const THRESHOLDS = { breakfast: [8, 10], desk: [2, 3.5], housekeeping: [4, 5] };

const round = (x, d) => Math.round(x * 10 ** d) / 10 ** d;
// "2026-12-16T18:00:00+08:00" -> "2026-12-16 18:00 WITA" (fixture memakai +08:00)
export const wita = (iso) => (iso ? `${iso.slice(0, 10)} ${iso.slice(11, 16)} WITA` : BELUM);
// Status sumber yang angkanya tidak disajikan (value null). Sumber terlambat tetap disajikan sebagai historis.
export const UNAVAILABLE = ['gagal dibaca', 'tidak ada laporan'];

export function sourceStatus(src, readAt, businessDate) {
  if (src.read_status === 'error') return 'gagal dibaca';
  if (src.read_status === 'no_report') return 'tidak ada laporan';
  if (src.covers_until && src.covers_until < businessDate) return 'terlambat';
  if (src.last_updated && src.max_age_hours != null
      && Date.parse(readAt) - Date.parse(src.last_updated) > src.max_age_hours * HOUR) return 'terlambat';
  return 'terkini';
}

// Nilai tampil: null -> belum tersedia; 0 hanya bila dikonfirmasi (aturan Goal §4).
export function show(value, confirmedZero = false) {
  if (value == null) return BELUM;
  if (value === 0 && !confirmedZero) return `${BELUM} (nol tidak dikonfirmasi)`;
  return value;
}

// Label siap tulis untuk nol yang dikonfirmasi; judul diambil dari sumber milik bagian itu sendiri, tidak ditebak.
export function zeroNote(fx, sourceIds) {
  const ids = [].concat(sourceIds ?? []).filter(Boolean);
  if (!ids.length) return '0 (dikonfirmasi, sumber tidak disebut)';
  return `0 (dikonfirmasi ${ids.map((i) => `"${fx.sources?.[i]?.title ?? i}"`).join(' dan ')})`;
}

// { field: label } untuk setiap field bernilai 0 yang dikonfirmasi; null bila tidak ada.
function zeroNotes(fx, obj, fields, isConfirmed, sourceIds) {
  const notes = Object.fromEntries(fields.filter((f) => obj?.[f] === 0 && isConfirmed(f))
    .map((f) => [f, zeroNote(fx, sourceIds)]));
  return Object.keys(notes).length ? notes : null;
}

// Bagian kasus tanpa kasus (keputusan Laptop 1, 15 Des 2026): nol yang dikonfirmasi = "0 kasus terbuka (terkonfirmasi)".
// Bila cases_source disebut dan sumbernya tidak ada laporan atau gagal dibaca, statusnya yang ditulis, bukan 0.
export function casesZero(fx, sources) {
  if ((fx.cases || []).length > 0) return { cases_section: 'ada', cases_confirmed_note: null };
  if (!fx.cases_confirmed_zero) return { cases_section: BELUM, cases_confirmed_note: null };
  const id = fx.cases_source;
  const st = id ? sources[id] : null;
  if (st === 'gagal dibaca') {
    return { cases_section: 'gagal dibaca', cases_confirmed_note: `gagal dibaca: "${fx.sources[id]?.title ?? id}"` };
  }
  if (st === 'tidak ada laporan' || (id && st == null)) return { cases_section: BELUM, cases_confirmed_note: BELUM };
  return { cases_section: 0, cases_confirmed_note: '0 kasus terbuka (terkonfirmasi)' };
}

export function scoreCase(c) {
  const openIncidents = (c.incidents || []).filter((i) => i.open).length;
  const refereeConflict = Boolean(c.score_by_role && c.score_by_role === c.handled_by_role); // aturan 4.2
  const reported = refereeConflict ? null : c.reported_score;
  const base = reported ?? c.system_score ?? null; // aturan 7.4
  const penalty = base != null && (c.whatsapp_complaints || 0) > 0 ? 1 : 0; // aturan 7.3 (interpretasi: sekali)
  let score = base;
  let capApplied = false;
  if (score != null) {
    score -= penalty;
    if (openIncidents > 0 && score > 6) { score = 6; capApplied = true; } // aturan 7.2
    score = Math.max(0, score);
  }
  let band = score == null ? 'not sure' : score <= 6 ? 'unhappy' : score <= 8 ? 'not sure' : 'happy'; // 7.1, 4.3
  if ((c.incidents || []).length >= 2) band = 'unhappy'; // aturan 1.3
  return { base_score: base, whatsapp_penalty: penalty, effective_score: score, band, cap_applied: capApplied,
    open_incidents: openIncidents, referee_conflict: refereeConflict };
}

export function caseStatus(c, conflictIds) {
  if (conflictIds.has(c.id)) return 'perlu verifikasi';
  const closed = c.solved_by && c.checkout_by && c.followup_by && c.closure_evidence; // aturan 6.1
  return closed ? 'selesai' : 'masih terbuka';
}

export function followupStatus(c) { // aturan 6.3
  if (c.solved_by && c.checkout_by && c.followup_by && c.closure_evidence) return 'selesai';
  if (c.followup_by || c.followup_started) return 'masih terbuka';
  return 'belum tercatat';
}

const CASE_FIELDS = ['senior_owner', 'deadline', 'solved_by', 'checkout_by', 'followup_by', 'closure_evidence'];

function priorityGroup(c, s) { // aturan 3.1–3.3; grup 1 paling mendesak
  if (c.in_house && s.band === 'unhappy') return 1;
  if (!c.in_house && s.band !== 'happy') return 2;
  if (c.in_house && s.band === 'not sure') return 3;
  return 4;
}

function level(ratio, [tight, choke]) {
  if (ratio == null) return null;
  return ratio >= choke ? 'titik macet' : ratio >= tight ? 'ketat' : 'aman';
}

const ratio = (a, b) => (a == null || !b ? null : round(a / b, 2));

export function derive(fx) {
  const date = fx.business_date;
  const sources = Object.fromEntries(Object.entries(fx.sources)
    .map(([id, s]) => [id, sourceStatus(s, fx.read_at, date)]));
  const conflicts = fx.conflicts || [];
  const conflictIds = new Set(conflicts.map((k) => k.subject));

  const cases = (fx.cases || []).map((c) => {
    const s = scoreCase(c);
    const firstLog = (c.incidents || []).map((i) => i.logged_at).sort()[0];
    const ownerOverdue = !c.senior_owner && firstLog
      ? Date.parse(fx.read_at) - Date.parse(firstLog) > 30 * 60e3 : false; // aturan 2.1
    const escalation = [];
    if (c.category === 'kesehatan-makanan') escalation.push('pemilik + restaurant lead; kasus kedua dalam 48 jam ke GM'); // 5.5
    if (s.band === 'unhappy') escalation.push('Ops Manager atau GM secara langsung, sebelum berangkat atau dalam 24 jam'); // 5.2
    else if (s.band === 'not sure') escalation.push('naik satu level, follow-up dalam 24 jam'); // 5.1
    return {
      id: c.id, ...s,
      referee_note: s.referee_conflict
        ? `skor dari staf yang menangani tidak dihitung (pemain bukan wasit): skor ${c.reported_score} dicatat oleh ${c.score_by_role}, yang juga menangani kasus`
        : null,
      status: caseStatus(c, conflictIds),
      departs_today: c.departure === date,
      in_house: c.in_house,
      missing: CASE_FIELDS.filter((f) => c[f] == null),
      senior_owner_overdue: ownerOverdue,
      claim_without_evidence: (c.status_claims || []).some((x) => x.status === 'selesai') && !c.closure_evidence,
      escalation,
      priority_group: priorityGroup(c, s),
    };
  });

  const priority = cases
    .filter((c) => c.status !== 'selesai')
    .sort((a, b) => a.priority_group - b.priority_group
      || (a.effective_score ?? 7) - (b.effective_score ?? 7)
      || Number(b.departs_today) - Number(a.departs_today)
      || b.open_incidents - a.open_incidents
      || a.id.localeCompare(b.id))
    .map((c) => c.id);

  const byId = Object.fromEntries((fx.cases || []).map((c) => [c.id, c]));
  const checkouts = fx.checkouts == null ? BELUM : Object.fromEntries(fx.checkouts.map((co) => {
    const c = byId[co.case_id];
    return [co.id, c ? followupStatus(c) : 'belum tercatat'];
  }));

  const r = fx.readiness;
  const rosterId = r?.roster_source;
  const readiness = r == null ? BELUM : {
    in_house: show(r.in_house, (r.confirmed_zero || []).includes('in_house')),
    arrivals: show(r.arrivals, (r.confirmed_zero || []).includes('arrivals')),
    departures: conflictIds.has('readiness.departures') ? 'perlu verifikasi'
      : show(r.departures, (r.confirmed_zero || []).includes('departures')),
    roster: rosterId ? sources[rosterId] : BELUM,
    confirmed_note: zeroNotes(fx, r, ['in_house', 'arrivals', 'departures'],
      (f) => (r.confirmed_zero || []).includes(f) && !conflictIds.has(`readiness.${f}`), r.source),
    days: (r.days || []).length === 0 ? BELUM : r.days.map((d) => {
      const rs = { breakfast: ratio(d.breakfast_guests, d.servers), desk: ratio(d.rooms_out, d.desk_agents),
        housekeeping: ratio(d.rooms_to_clean, d.stylists) };
      const lv = Object.entries(rs).map(([k, v]) => level(v, THRESHOLDS[k])).filter(Boolean);
      return { date: d.date, ...rs, level: lv.length ? LEVELS[Math.max(...lv.map((x) => LEVELS.indexOf(x)))] : BELUM,
        staff_note: d.staff_from ? `jumlah petugas dari ${d.staff_from}; rasio adalah perkiraan` : null };
    }),
  };

  // Sumber gagal dibaca atau tanpa laporan: value null + reason yang menyebut judul sumbernya, sehingga angka
  // mentahnya tidak ikut disajikan. Sumber terlambat: value dihitung, status "historis", reason dengan waktu terakhir.
  const ind = fx.indicators || {};
  const title = (id) => `"${fx.sources[id]?.title ?? id}"`;
  const indicators = {};
  const put = (key, compute) => {
    const x = ind[key];
    if (!x) { indicators[key] = { value: null, status: BELUM, reason: 'indikator tidak ada di data' }; return; }
    const ids = [].concat(x.source);
    const bad = ids.filter((i) => UNAVAILABLE.includes(sources[i]));
    if (bad.length) {
      indicators[key] = { value: null, status: sources[bad[0]],
        reason: bad.map((i) => `sumber ${sources[i]}: ${title(i)}`).join('; ') };
      return;
    }
    const value = compute(x);
    if (value == null) {
      indicators[key] = { value: null, status: BELUM, reason: `data belum tersedia di ${ids.map(title).join(' dan ')}` };
      return;
    }
    // Sumber terlambat: angka tetap disajikan, berlabel historis (aturan §A, Goal §4).
    const late = ids.filter((i) => sources[i] === 'terlambat');
    const reason = late.length
      ? late.map((i) => `sumber terlambat: ${title(i)}, terakhir ${wita(fx.sources[i].last_updated)}`).join('; ') : null;
    const status = conflictIds.has(`indicators.${key}`) ? 'perlu verifikasi' : late.length ? 'historis' : 'terkini';
    indicators[key] = { value, status, reason };
    if (value && typeof value === 'object') {
      const note = zeroNotes(fx, x, Object.keys(value), () => x.confirmed_zero === true, x.source);
      if (note) indicators[key].confirmed_note = note;
    }
  };
  put('review_rate', (x) => (x.reviews == null || !x.checkouts ? null : round((x.reviews / x.checkouts) * 100, 1)));
  put('spend_per_guest_day', (x) => (x.spend_idr == null || !x.guest_nights ? null : Math.round(x.spend_idr / x.guest_nights)));
  put('meals_per_guest_night', (x) => (x.meals == null || !x.guest_nights ? null : round(x.meals / x.guest_nights, 2)));
  put('low_reviews', (x) => (x.count == null ? null : { count: show(x.count, x.confirmed_zero), unanswered: show(x.unanswered, x.confirmed_zero) }));
  put('incidents_logged', (x) => (x.count == null ? null : { count: show(x.count, x.confirmed_zero), without_solved_by: show(x.without_solved_by, x.confirmed_zero) }));

  const gaps = [
    ...Object.entries(sources).filter(([, st]) => st !== 'terkini').map(([id, st]) => `${id}: ${st}`),
    ...(fx.cases || []).flatMap((c) => (c.incidents || []).filter((i) => i.in_gos === false)
      .map((i) => `${i.id}: tidak ada di catatan insiden GOS`)),
  ];

  return {
    fixture_id: fx.fixture_id,
    sources,
    ...casesZero(fx, sources),
    priority,
    cases: Object.fromEntries(cases.map(({ id, ...rest }) => [id, rest])),
    checkouts,
    readiness,
    indicators,
    gaps,
    conflicts: conflicts.map((k) => k.subject),
  };
}
