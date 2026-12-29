import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { randomUUID } from 'node:crypto';
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import http from 'node:http';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import test from 'node:test';
import { setTimeout as delay } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';
import { renderMarkdown } from '../src/md.js';

const scenarios = [
  'lengkap', 'kosong', 'gagal-dibaca', 'terlambat', 'bertentangan', 'insiden-terbuka-tanpa-bukti',
];
const headings = [
  'Ringkasan harian', 'Guest Happiness dan insiden layanan', 'Check-out dan follow-up',
  'Kesiapan dan hari sibuk', 'Indikator Operations', 'Kekosongan data dan keputusan',
];
const missing = 'belum tersedia';
const stamp = (value) => value ? value.slice(0, 16).replace('T', ' ') + ' WITA' : missing;
const cell = (value) => String(value ?? missing);
const quoted = (value) => '"' + value + '"';

function rows(section) {
  return new Map(section.split('\n').filter((line) => line.startsWith('| ')).slice(2)
    .map((line) => line.slice(1, -1).split(/(?<!\\)\|/).map((value) => value.trim().replaceAll('\\|', '|')))
    .map(([first, ...rest]) => [first, rest]));
}

function assertCases(sections, fixture) {
  const cases = new Map(fixture.cases.map((item) => [item.id, item]));
  assert.deepEqual([...sections[1].matchAll(/^- (GH-UL-\d+) · /gm)].map((match) => match[1]),
    fixture.derived.priority.slice(0, 3));
  const details = sections[2].split(/^#### /m).slice(1);
  assert.deepEqual(details.map((detail) => detail.split(' · ', 1)[0]), fixture.derived.priority);
  if (!details.length) assert.ok(sections[2].includes(fixture.derived.cases_confirmed_note));
  for (const [index, id] of fixture.derived.priority.entries()) {
    const item = cases.get(id);
    const d = item.derived;
    const detail = details[index];
    assert.ok(detail.includes('Status: ' + d.status), id);
    const score = cell(item.system_score) + ' → ' + cell(d.effective_score) + ' (' + d.band + ')';
    assert.ok(detail.includes(score), id);
    assert.equal(detail.includes('cap 6'), d.cap_applied, id);
    assert.ok(detail.includes('Insiden terbuka: ' + d.open_incidents), id);
    assert.ok(detail.includes('Pemilik senior: ' + (item.senior_owner ?? 'peran belum tersedia')), id);
    assert.ok(detail.includes('Tenggat: ' + stamp(item.deadline)), id);
    for (const incident of item.incidents) assert.ok(detail.includes(incident.id), id);
    for (const action of item.actions_recorded ?? []) assert.ok(detail.includes('[Tercatat] ' + action), id);
    if (item.closure_evidence) {
      assert.ok(detail.includes('[Tercatat] Bukti penutupan:'), id);
      assert.ok(detail.includes(item.closure_evidence.ref), id);
    }
    for (const proposal of d.escalation) assert.ok(detail.includes('[USULAN] ' + proposal), id);
    if (d.referee_note) assert.ok(detail.includes(d.referee_note), id);
    if (d.claim_without_evidence) {
      assert.ok(sections[6].includes(id + ' · Klaim selesai tercatat, bukti penutupan belum tersedia.'));
    }
  }

  const checkouts = rows(sections[3]);
  assert.equal(checkouts.size, fixture.checkouts?.length ?? 0);
  for (const checkout of fixture.checkouts ?? []) {
    const item = cases.get(checkout.case_id);
    const roles = [item?.solved_by, item?.checkout_by, item?.followup_by]
      .map((role) => role ?? 'peran belum tersedia').join(' / ');
    const evidence = item?.closure_evidence;
    assert.deepEqual(checkouts.get(checkout.id), [
      cell(checkout.case_id), cell(checkout.departure), cell(checkout.checkout_score), roles,
      checkout.derived.followup_status,
      evidence ? quoted(fixture.sources[evidence.source].title) + ' · ' + evidence.ref : missing,
    ], checkout.id);
  }
}

function assertReadiness(section, fixture) {
  const derived = fixture.derived.readiness;
  for (const [key, label] of [['in_house', 'Tamu menginap'], ['arrivals', 'Kedatangan'], ['departures', 'Keberangkatan']]) {
    assert.ok(section.includes('- ' + label + ': ' + (derived.confirmed_note?.[key] ?? cell(derived[key]))));
  }
  const ratios = rows(section);
  assert.equal(ratios.size, fixture.readiness.days.length);
  for (const day of fixture.readiness.days) {
    const expected = [
      ['breakfast_guests', 'servers', 'breakfast_per_server'],
      ['rooms_out', 'desk_agents', 'desk_per_agent'],
      ['rooms_to_clean', 'stylists', 'housekeeping_per_stylist'],
    ].map(([numerator, denominator, key]) =>
      day.derived[key] == null ? missing : day[numerator] + ' ÷ ' + day[denominator] + ' = ' + day.derived[key]);
    assert.deepEqual(ratios.get(day.date), [...expected, day.derived.level], day.date);
    if (day.derived.staff_note) assert.ok(section.includes(day.derived.staff_note));
  }
}

function assertIndicators(section, fixture) {
  const result = rows(section);
  for (const [key, label, numerator, denominator, unit] of [
    ['review_rate', 'Tingkat ulasan', 'reviews', 'checkouts', '%'],
    ['spend_per_guest_day', 'Belanja per tamu per hari', 'spend_idr', 'guest_nights', 'IDR'],
    ['meals_per_guest_night', 'Makan per malam tamu', 'meals', 'guest_nights', 'makan'],
    ['low_reviews', 'Ulasan rendah', 'count'],
    ['incidents_logged', 'Insiden tercatat', 'count'],
  ]) {
    const d = fixture.derived.indicators[key];
    const raw = fixture.indicators[key];
    const [, top, bottom, value, , period, evidence] = result.get(label);
    assert.equal(period, raw.period, key);
    for (const source of [].concat(raw.source)) assert.ok(evidence.includes(quoted(fixture.sources[source].title)), key);
    assert.ok(evidence.includes(d.status), key);
    if (d.reason) assert.ok(evidence.includes(d.reason), key);
    if (d.value === null) {
      assert.deepEqual([top, bottom, value], [missing, missing, missing], key);
    } else if (unit) {
      const shown = unit === '%' ? d.value + '%' : unit === 'IDR' ? 'IDR ' + d.value : d.value + ' makan';
      assert.deepEqual([top, bottom, value], [(unit === 'IDR' ? 'IDR ' : '') + raw[numerator], cell(raw[denominator]), shown], key);
    } else {
      const count = d.confirmed_note?.count ?? cell(d.value.count);
      const field = key === 'low_reviews' ? 'unanswered' : 'without_solved_by';
      const label = key === 'low_reviews' ? 'belum dijawab' : 'tanpa solved-by';
      const other = d.confirmed_note?.[field] ?? cell(d.value[field]);
      assert.deepEqual([top, bottom, value], [count, '—', count + ' · ' + label + ': ' + other], key);
    }
  }
  if (fixture.indicators.spend_per_guest_day_month) {
    const monthly = fixture.indicators.spend_per_guest_day_month;
    const conflict = fixture.conflicts.find(({ subject }) => subject === 'indicators.spend_per_guest_day');
    const value = conflict.values.find(({ source }) => source === monthly.source).value;
    const [, numerator, denominator, resultValue, , period, evidence] = result.get('Belanja per tamu per hari · Morning Report');
    assert.deepEqual([numerator, denominator, resultValue, period], [
      'IDR ' + monthly.spend_idr, cell(monthly.guest_nights), 'IDR ' + value, monthly.period,
    ]);
    assert.match(evidence, /perlu verifikasi definisi/);
  }
}

test('Koordinator menampilkan enam bagian dan nilai Operations untuk setiap fixture', async (t) => {
  const directory = await mkdtemp(join(tmpdir(), 'grun-ops-briefing-test-'));
  t.after(() => rm(directory, { recursive: true, force: true }));
  let port = Number(process.env.GRUN_TEST_OPERATIONS_PORT);
  if (!port) {
    const probe = http.createServer().listen(0, '127.0.0.1');
    await once(probe, 'listening');
    port = probe.address().port;
    await new Promise((done) => probe.close(done));
  }
  assert.notEqual(port, 3101);
  const root = fileURLToPath(new URL('..', import.meta.url));
  const executable = process.platform === 'win32' ? 'grun-ai-office.exe' : 'grun-ai-office';
  const binary = resolve(root, process.env.CARGO_TARGET_DIR || 'backend/target', 'debug', executable);
  const pin = randomUUID();
  const file = join(directory, 'operations-fixture.json');
  const child = spawn(binary, [], {
    cwd: directory,
    env: {
      PATH: process.env.PATH, PORT: String(port), ACCESS_CODE: pin, TASK_DATA_DIR: directory,
      GRUN_HERMES_FIXTURE: '1', GRUN_HERMES_OPERATIONS_FIXTURE_FILE: file,
    },
    stdio: 'ignore',
  });
  t.after(async () => {
    if (child.exitCode !== null || child.signalCode !== null) return;
    const exited = once(child, 'exit');
    child.kill();
    await exited;
  });
  const base = 'http://127.0.0.1:' + port;
  let config;
  for (let attempt = 0; attempt < 80 && !config && child.exitCode === null; attempt += 1) {
    config = await fetch(base + '/api/config').then((response) => response.json(), () => null);
    if (!config) await delay(25);
  }
  assert.equal(config?.needsCode, true);
  assert.equal(config?.configured, false);
  const ask = (authorized = true) => fetch(base + '/api/chat', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', ...(authorized ? { 'X-Access-Code': pin } : {}) },
    body: JSON.stringify({ agentId: 'coordinator', messages: [{
      role: 'user', content: 'Tampilkan briefing enam bagian Operations & Performance GRÜN Uluwatu.',
    }] }),
  });
  assert.equal((await ask(false)).status, 401);
  t.diagnostic('Koordinator fixture lokal di :' + port);
  for (const scenario of scenarios) {
    await t.test(scenario, async () => {
      const fixture = new URL('../rooms/operations-performance/fixtures/derived/' + scenario + '.json', import.meta.url);
      const raw = await readFile(fixture, 'utf8');
      const data = JSON.parse(raw);
      assert.equal(data.synthetic, true);
      await writeFile(file, raw);
      const response = await ask();
      assert.equal(response.status, 200);
      assert.match(response.headers.get('content-type'), /^text\/event-stream/);
      const events = (await response.text()).split('\n')
        .filter((line) => line.startsWith('data: ')).map((line) => JSON.parse(line.slice(6)));
      assert.deepEqual(events.at(-1), { done: true });
      assert.ok(events.every((event) => !('error' in event)));
      const tasks = events.flatMap((event) => event.task ?? []);
      assert.ok(tasks.some((task) => task.agentId === 'reporting-desk' && task.parentTaskId === tasks[0].id));
      assert.match(events.map((event) => event.t ?? '').join(''), /Ringkasan Luna tidak dibuat karena pengiriman data Operations ke Luna belum disetujui\.$/);
      const report = events.map((event) => event.t ?? '').join('');
      const sections = report.split(/^## [1-6]\. /m);
      assert.deepEqual(sections.slice(1).map((section) => section.split('\n', 1)[0]), headings);
      assert.ok(report.includes(data.business_date));
      assert.ok(report.includes(stamp(data.read_at)));
      assert.ok(report.includes('Sumber data: ' + quoted(data.source)));
      assertCases(sections, data);
      assertReadiness(sections[4], data);
      assertIndicators(sections[5], data);
      const sources = rows(sections[6]);
      for (const source of Object.values(data.sources)) {
        assert.deepEqual(sources.get(quoted(source.title)), [
          source.derived.freshness, stamp(source.last_success ?? source.last_updated), source.error ?? '—',
        ]);
      }
      for (const gap of data.derived.gaps) assert.ok(sections[6].includes(gap));
      for (const conflict of data.conflicts) {
        assert.ok(sections[6].includes('Perlu verifikasi · ' + conflict.note));
        for (const entry of conflict.values) {
          assert.ok(sections[6].includes(quoted(data.sources[entry.source].title) + ': ' + entry.value));
        }
      }
      assert.match(sections[6], /\[Keputusan diperlukan\]/);
      assert.match(sections[6], /\[USULAN\].+belum dikonfirmasi pemilik proses/);
      const html = renderMarkdown(report);
      for (const [i, heading] of headings.entries()) assert.ok(html.includes('<h3>' + (i + 1) + '. ' + heading + '</h3>'));
      assert.match(html, /<table>/);
    });
  }
});
