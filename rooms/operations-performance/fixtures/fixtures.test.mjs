// Tes fixture Operations: hasil turunan harus sama dengan expected/ yang dihitung manual.
// Jalankan: node --test rooms/operations-performance/fixtures/
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { derive } from './derive.mjs';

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
