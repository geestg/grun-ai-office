// Tes fixture Operations: hasil turunan harus sama dengan expected/ yang dihitung manual.
// Jalankan: node --test rooms/operations-performance/fixtures/
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { derive } from './derive.mjs';
import { MAX_BYTES, OUT_DIR, render } from './build-derived.mjs';

const dir = new URL('./', import.meta.url);
const names = readdirSync(dir).filter((f) => f.endsWith('.json')).map((f) => f.slice(0, -5)).sort();
const load = (p) => JSON.parse(readFileSync(new URL(p, dir), 'utf8'));

test('enam skenario tersedia, masing-masing dengan expected', () => {
  assert.deepEqual(names, ['bertentangan', 'gagal-dibaca', 'insiden-terbuka-tanpa-bukti', 'kosong', 'lengkap', 'terlambat']);
  for (const n of names) assert.ok(readdirSync(new URL('expected/', dir)).includes(`${n}.json`), n);
});

const SAFE_ID = /^(GH|INC|CO)-UL-\d{3}$/;
const pick = (obj, keys) => Object.fromEntries(keys.map((k) => [k, obj[k]]));

for (const name of names) {
  test(`fixture ${name}`, () => {
    const fx = load(`${name}.json`);
    const exp = load(`expected/${name}.json`);
    assert.equal(fx.synthetic, true);
    assert.equal(fx.source, 'Fixture sintetis');
    for (const c of fx.cases || []) {
      assert.match(c.id, SAFE_ID);
      assert.match(c.room_code, /^K-\d{2}$/);
      for (const i of c.incidents) assert.match(i.id, SAFE_ID);
    }
    for (const co of fx.checkouts || []) assert.match(co.id, SAFE_ID);

    const got = derive(fx);
    assert.equal(got.fixture_id, exp.fixture_id);
    assert.deepEqual(got.sources, exp.sources, 'status sumber');
    assert.deepEqual(got.cases_section, exp.cases_section, 'bagian kasus');
    assert.equal(got.cases_confirmed_note, exp.cases_confirmed_note ?? null, 'label nol kasus');
    assert.deepEqual(got.priority, exp.priority, 'urutan prioritas');
    assert.deepEqual(Object.keys(got.cases).sort(), Object.keys(exp.cases).sort(), 'daftar kasus');
    for (const [id, want] of Object.entries(exp.cases)) {
      assert.deepEqual(pick(got.cases[id], Object.keys(want)), want, `kasus ${id}`);
    }
    assert.deepEqual(got.checkouts, exp.checkouts, 'follow-up check-out');
    const r = got.readiness;
    const rr = { ...r, days: Array.isArray(r.days)
      ? r.days.map((d) => pick(d, ['date', 'breakfast', 'desk', 'housekeeping', 'level'])) : r.days };
    assert.deepEqual(rr, exp.readiness, 'kesiapan');
    assert.deepEqual(got.indicators, exp.indicators, 'indikator');
    assert.deepEqual(got.gaps, exp.gaps, 'kekosongan data');
    assert.deepEqual(got.conflicts, exp.conflicts, 'konflik');
  });
}

// Fixture turunan (derived/): dibangkitkan build-derived.mjs dan dibaca Rust lewat GRUN_HERMES_OPERATIONS_FIXTURE_FILE.
test('derived/ berisi tepat keenam skenario', () => {
  const files = readdirSync(OUT_DIR).filter((f) => f.endsWith('.json')).map((f) => f.slice(0, -5)).sort();
  assert.deepEqual(files, names);
});

for (const name of names) {
  test(`derived ${name}`, () => {
    const text = readFileSync(new URL(`${name}.json`, OUT_DIR), 'utf8');
    // (a) sama persis dengan hasil build-derived.mjs: jalankan ulang skrip bila aturan atau fixture berubah
    assert.equal(text, render(name), 'derived/ tidak sinkron; jalankan build-derived.mjs');
    // (b) lolos validasi Rust opsi B
    const fx = JSON.parse(text);
    assert.ok(Buffer.byteLength(text) <= MAX_BYTES, `${Buffer.byteLength(text)} B > ${MAX_BYTES} B`);
    assert.equal(fx.synthetic, true);
    assert.equal(fx.room, 'operations-performance');
    assert.equal(fx.derived.rules_status, 'USULAN: belum dikonfirmasi pemilik proses');
    // (c) priority_rank sesuai urutan expected
    const exp = load(`expected/${name}.json`);
    const cases = fx.cases || [];
    const ranked = cases.filter((c) => c.derived.priority_rank != null)
      .sort((a, b) => a.derived.priority_rank - b.derived.priority_rank);
    assert.deepEqual(ranked.map((c) => c.id), exp.priority, 'urutan priority_rank');
    assert.deepEqual(ranked.map((c) => c.derived.priority_rank), exp.priority.map((_, i) => i + 1), 'rank berurutan 1..n');
    assert.deepEqual(fx.derived.priority, exp.priority, 'derived.priority');
    for (const c of cases) {
      const want = exp.cases[c.id];
      assert.equal(c.derived.effective_score, want.effective_score, `${c.id} effective_score`);
      assert.equal(c.derived.band, want.band, `${c.id} band`);
    }
    // (d) indikator tanpa nilai: tidak ada angka mentah tersisa, hanya alasan
    for (const [key, di] of Object.entries(fx.derived.indicators)) {
      if (di.value !== null) continue;
      assert.ok(di.reason, `${name} ${key}: value null tanpa reason`);
      const raw = Object.entries(fx.indicators?.[key] || {}).filter(([k, v]) => k !== 'target' && typeof v === 'number');
      assert.deepEqual(raw, [], `${name} ${key}: angka mentah masih ada`);
    }
  });
}

test('gagal-dibaca: tidak ada nilai indikator dari sumber yang gagal dibaca', () => {
  const fx = JSON.parse(readFileSync(new URL('gagal-dibaca.json', OUT_DIR), 'utf8'));
  const failed = Object.keys(fx.sources).filter((id) => fx.sources[id].derived.freshness === 'gagal dibaca');
  assert.deepEqual(failed, ['SRC-REVIEW-DB']);
  const fromFailed = Object.entries(fx.indicators).filter(([, x]) => [].concat(x.source).some((s) => failed.includes(s)));
  assert.deepEqual(fromFailed.map(([k]) => k).sort(), ['low_reviews', 'review_rate']);
  for (const [key, x] of fromFailed) {
    assert.equal(fx.derived.indicators[key].value, null, `${key} value`);
    assert.equal(fx.derived.indicators[key].reason, 'sumber gagal dibaca: "Review Database (sintetis)"');
    for (const [k, v] of Object.entries(x)) if (k !== 'target') assert.notEqual(typeof v, 'number', `${key}.${k} = ${v}`);
  }
  assert.doesNotMatch(JSON.stringify(fx.indicators.review_rate), /\b(18|120)\b/);
});

test('terlambat: angka tetap disajikan sebagai historis dengan alasan', () => {
  const fx = JSON.parse(readFileSync(new URL('terlambat.json', OUT_DIR), 'utf8'));
  const late = Object.keys(fx.sources).filter((id) => fx.sources[id].derived.freshness === 'terlambat');
  const fromLate = Object.entries(fx.indicators).filter(([, x]) => [].concat(x.source).some((s) => late.includes(s)));
  assert.deepEqual(fromLate.map(([k]) => k).sort(), ['low_reviews', 'meals_per_guest_night', 'review_rate', 'spend_per_guest_day']);
  for (const [key, x] of fromLate) {
    const di = fx.derived.indicators[key];
    assert.notEqual(di.value, null, `${key} value`);
    assert.equal(di.status, 'historis', `${key} status`);
    assert.match(di.reason, /^sumber terlambat: ".+ \(sintetis\)", terakhir \d{4}-\d{2}-\d{2} \d{2}:\d{2} WITA$/, key);
    assert.ok(Object.values(x).some((v) => typeof v === 'number'), `${key}: angka mentah hilang`);
  }
  assert.equal(fx.derived.indicators.review_rate.value, 10);
  assert.equal(fx.derived.indicators.spend_per_guest_day.value, 280000);
});

test('kosong: setiap 0 yang dikonfirmasi membawa confirmed_note dengan judul sumbernya sendiri', () => {
  const fx = JSON.parse(readFileSync(new URL('kosong.json', OUT_DIR), 'utf8'));
  const d = fx.derived;
  // nol kasus yang dikonfirmasi: label tetap, tanpa menebak sumber (bukan judul fixture)
  assert.equal(d.cases_section, 0);
  assert.equal(d.cases_confirmed_note, '0 kasus terbuka (terkonfirmasi)');
  assert.doesNotMatch(d.cases_confirmed_note, new RegExp(fx.title));
  assert.deepEqual(d.readiness.confirmed_note, { arrivals: '0 (dikonfirmasi "Ringkasan PMS (sintetis)")' });
  assert.deepEqual(d.indicators.incidents_logged.confirmed_note, {
    count: '0 (dikonfirmasi "Catatan insiden GOS (sintetis)")',
    without_solved_by: '0 (dikonfirmasi "Catatan insiden GOS (sintetis)")',
  });
  // indikator tanpa nilai tidak mendapat label nol
  for (const key of ['review_rate', 'spend_per_guest_day', 'meals_per_guest_night', 'low_reviews']) {
    assert.equal(d.indicators[key].confirmed_note, undefined, key);
  }
});

test('nol tanpa konfirmasi tetap belum tersedia dan tanpa confirmed_note; sumber kosong tidak ditebak', () => {
  const fx = load('kosong.json');
  fx.indicators.incidents_logged.confirmed_zero = false;
  fx.readiness.confirmed_zero = [];
  fx.cases_confirmed_zero = false;
  const got = derive(fx);
  assert.equal(got.indicators.incidents_logged.confirmed_note, undefined);
  assert.match(String(got.indicators.incidents_logged.value.count), /^belum tersedia/);
  assert.equal(got.readiness.confirmed_note, null);
  assert.match(String(got.readiness.arrivals), /^belum tersedia/);
  assert.equal(got.cases_section, 'belum tersedia');
  assert.equal(got.cases_confirmed_note, null);

  const noSrc = load('kosong.json');
  delete noSrc.readiness.source;
  delete noSrc.indicators.incidents_logged.source;
  const g2 = derive(noSrc);
  assert.equal(g2.readiness.confirmed_note.arrivals, '0 (dikonfirmasi, sumber tidak disebut)');
});

test('label 0 kasus: terkonfirmasi, sumber kosong, dan sumber gagal dibaca', () => {
  // terkonfirmasi: sumber kasus terkini
  const ok = load('kosong.json');
  ok.cases_source = 'SRC-GOS-INSIDEN';
  assert.deepEqual(pick(derive(ok), ['cases_section', 'cases_confirmed_note']),
    { cases_section: 0, cases_confirmed_note: '0 kasus terbuka (terkonfirmasi)' });
  // sumber kosong: tidak ada laporan, atau sumber yang disebut tidak ada di data → belum tersedia, bukan 0
  for (const mutate of [
    (fx) => { fx.cases_source = 'SRC-GOS-INSIDEN'; fx.sources['SRC-GOS-INSIDEN'].read_status = 'no_report'; },
    (fx) => { fx.cases_source = 'SRC-TIDAK-ADA'; },
  ]) {
    const fx = load('kosong.json');
    mutate(fx);
    assert.deepEqual(pick(derive(fx), ['cases_section', 'cases_confirmed_note']),
      { cases_section: 'belum tersedia', cases_confirmed_note: 'belum tersedia' });
  }
  // sumber gagal dibaca: status + judul sumber, bukan 0
  const bad = load('kosong.json');
  bad.cases_source = 'SRC-GOS-INSIDEN';
  bad.sources['SRC-GOS-INSIDEN'].read_status = 'error';
  const got = derive(bad);
  assert.deepEqual(pick(got, ['cases_section', 'cases_confirmed_note']),
    { cases_section: 'gagal dibaca', cases_confirmed_note: 'gagal dibaca: "Catatan insiden GOS (sintetis)"' });
  assert.notEqual(got.cases_section, 0);
});

test('alasan yang bisa dibaca: referee_conflict dan petugas dari minggu sebelumnya', () => {
  const ins = JSON.parse(readFileSync(new URL('insiden-terbuka-tanpa-bukti.json', OUT_DIR), 'utf8'));
  for (const c of ins.cases) {
    if (c.derived.referee_conflict) assert.match(c.derived.referee_note, /^skor dari staf yang menangani tidak dihitung/);
    else assert.equal(c.derived.referee_note, null, c.id);
  }
  const late = JSON.parse(readFileSync(new URL('terlambat.json', OUT_DIR), 'utf8'));
  for (const d of late.readiness.days) {
    assert.equal(d.derived.staff_note, d.staff_from ? `jumlah petugas dari ${d.staff_from}; rasio adalah perkiraan` : null);
  }
  assert.ok(late.readiness.days.some((d) => d.derived.staff_note));
});
