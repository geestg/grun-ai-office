// Ketentuan arsitektur: Kantor hanya menampilkan aktivitas agen. Percakapan, laporan, analisis, unduhan, dan arsip
// hanya ada di Coordinator Workspace, lewat satu tombol Tanya Koordinator. Bila tes ini gagal, perbaiki kodenya,
// bukan tesnya. Alasannya ada di README, bagian "Ketentuan interaksi".
import assert from 'node:assert/strict';
import { readdir, readFile } from 'node:fs/promises';
import test from 'node:test';
import { AGENTS } from '../shared/roster.js';
import { FUNCTIONS, functionOfAgent, functionOfKind, pageHash, presetOf, readHash } from '../src/functions.js';
import { startOffice, wita } from './support/office.js';

const read = (path) => readFile(new URL(`../${path}`, import.meta.url), 'utf8');
const FEED = '/api/office/feed';

test('Kantor tidak memuat panel, percakapan, formulir, atau laporan', async () => {
  const html = await read('index.html');
  const stage = html.slice(html.indexOf('<main id="stage">'), html.indexOf('</main>'));
  assert.deepEqual([...stage.matchAll(/<([a-z]+)/g)].map(([, tag]) => tag), ['main', 'canvas', 'div'], 'kanvas 3D dan lapisan bubble saja');
  for (const id of ['panel', 'ops-panel', 'ops-tag', 'briefing-bubble']) assert.doesNotMatch(html, new RegExp(`id="${id}"`), id);
  // Satu pintu percakapan di seluruh aplikasi.
  assert.equal(html.match(/<textarea/g).length, 1);
  assert.equal(html.match(/id="ask-open"/g).length, 1);
  assert.ok(html.indexOf('<textarea') > html.indexOf('id="ask"'), 'kolom pesan berada di Tanya Koordinator');

  const files = await readdir(new URL('../src/', import.meta.url));
  for (const gone of ['panel.js', 'sales.js', 'linkedin.js']) assert.ok(!files.includes(gone), gone);
  // Bubble Kantor berisi teks dan satu tombol menuju Koordinator, tanpa isian dan tanpa mengambil laporan.
  for (const file of ['tags.js', 'stage.js', 'office.js']) {
    assert.doesNotMatch(await read(`src/${file}`), /createElement\(['"](?:textarea|input|form|dialog)|fetch\(|streamChat|reports\.js/, file);
  }
  const main = await read('src/main.js');
  assert.deepEqual([...new Set([...main.matchAll(/setOpen\('([^']*)'\)/g)].map(([, kind]) => kind))].sort(), ['', 'page'], 'hanya Kantor dan Koordinator');
  // Hanya percakapan Koordinator yang mengirim pesan.
  const senders = [];
  for (const file of files.filter((name) => name.endsWith('.js'))) if (/streamChat\(/.test(await read(`src/${file}`))) senders.push(file);
  assert.deepEqual(senders.sort(), ['ask.js', 'chat.js']);
});

test('Setiap alamat lama dan setiap agen membuka Koordinator', () => {
  const versi = '2026-12-30.6';
  for (const [old, now] of [
    ['#coordinator', '#ruang-koordinator'],
    ['#social-media/linkedin/grun-resorts', '#ruang-koordinator/fungsi/social-media?platform=linkedin&brand=grun-resorts'],
    ['#social-media/linkedin/stilt-studios', '#ruang-koordinator/fungsi/social-media?platform=linkedin&brand=stilt-studios'],
    [`#social-media/linkedin/grun-resorts/${versi}`, `#ruang-koordinator/laporan/${versi}.social-media`],
    ['#reporting-desk/sales-production', '#ruang-koordinator/fungsi/sales-pick-up'],
    [`#reporting-desk/sales-production/${versi}`, `#ruang-koordinator/fungsi/sales-pick-up?versi=${versi}`],
    [`#ruang-koordinator/morning-board/${versi}`, `#ruang-koordinator/laporan/${versi}`],
    ['#operations-desk', '#ruang-koordinator/agen/operations-desk'],
    ...AGENTS.filter(({ id }) => id !== 'coordinator').map(({ id }) => [`#${id}`, `#ruang-koordinator/agen/${id}`]),
  ]) {
    const found = readHash(old);
    assert.ok(found, `${old} tidak boleh jatuh ke Kantor`);
    assert.equal(pageHash(found.view, found.id, found.query), now, old);
    const again = readHash(now);
    assert.equal(pageHash(again.view, again.id, again.query), now, 'alamat baru stabil');
  }
  for (const home of ['', '#', '#tidak-dikenal', '#%E0%A4%A']) assert.equal(readHash(home), null, home);
  // Isi alamat tidak dipercaya: hanya filter pendek yang diteruskan ke backend.
  assert.equal(readHash(`#ruang-koordinator/fungsi/social-media?platform=linkedin&X-1=a&brand=${'b'.repeat(80)}`).query, 'platform=linkedin');
});

test('Fungsi bisnis: setiap agen dan jenis laporan punya satu tempat, LinkedIn di Social Media, iklan terpisah', () => {
  const agents = FUNCTIONS.flatMap((fn) => fn.agents);
  assert.equal(new Set(agents).size, agents.length);
  for (const { id } of AGENTS) if (!['coordinator', 'reporting-desk'].includes(id)) assert.ok(functionOfAgent(id), id);
  const kinds = FUNCTIONS.flatMap((fn) => fn.kinds);
  assert.equal(new Set(kinds).size, kinds.length);
  assert.equal(functionOfKind('linkedin').id, 'social-media');
  assert.deepEqual([functionOfAgent('google-ads').id, presetOf('google-ads'), presetOf('meta-ads')], ['paid-media', 'platform=google-ads', 'platform=meta-ads']);
  assert.ok(!FUNCTIONS.some(({ id, name }) => /linkedin/i.test(id + name)), 'LinkedIn bukan fungsi tersendiri');
});

test('Backend: setiap temuan, notifikasi, dan laporan terjadwal menuju konteks di Koordinator', async (t) => {
  const app = await startOffice();
  t.after(app.stop);
  let briefing = await app.get('/api/office/briefing');
  for (let attempt = 0; attempt < 40 && briefing.status !== 200; attempt += 1) {
    await new Promise((done) => setTimeout(done, 250));
    briefing = await app.get('/api/office/briefing');
  }
  assert.equal(briefing.status, 200);
  const links = [];
  const collect = (value) => {
    if (Array.isArray(value)) value.forEach(collect);
    else if (value && typeof value === 'object') { if (value.link && !value.link.startsWith('http')) links.push(value.link); Object.values(value).forEach(collect); }
  };
  collect(await briefing.json());
  collect(await (await app.get('/api/office/notifications')).json());
  assert.ok(links.length > 2, links.join());
  for (const link of links) assert.ok(readHash(`#${link}`), link);
  assert.ok(links.every((link) => link.startsWith('ruang-koordinator')), links.join('\n'));

  const feed = await (await app.get(FEED)).json();
  for (const { kind, id } of feed.reports) if (kind !== 'morning-board') assert.ok(functionOfKind(kind), `${id} ${kind}`);
});

test('Analisis fungsi: filter dari backend, dokumen, PDF, dan HTML dari angka yang sama', async (t) => {
  const app = await startOffice();
  t.after(app.stop);
  const module = async (path) => { const response = await app.get(`/api/office/modules/${path}`); assert.equal(response.status, 200, path); return response.json(); };
  const numbers = (document) => document.sections.flatMap(({ chart }) => chart ? chart.measures.flatMap(({ series }) => series.flatMap(({ shown }) => shown)) : []).filter(Boolean);
  for (const [path, forms] of [
    ['sales-pick-up?laporan=sales-production&properti=uluwatu&periode=7-hari', ['line']],
    ['sales-pick-up?laporan=pick-up&properti=canggu&periode=terakhir', ['ranking']],
    ['pricing-yielding?properti=semua&rentang=30', ['heatmap', 'diverging', 'line']],
    ['pricing-yielding?properti=uluwatu&rentang=90', ['line', 'diverging', 'grouped', 'bullet']],
    ['social-media?platform=linkedin&brand=semua&periode=30', ['line', 'diverging', 'ranking']],
    ['repeat-guest', ['line', 'ranking']],
    ['b2b-mail', []],
  ]) {
    const { document, reason, filters } = await module(path);
    assert.ok(document, `${path}: ${reason}`);
    assert.equal(document.synthetic, true, path);
    const used = document.sections.map(({ chart }) => chart?.form);
    for (const form of forms) assert.ok(used.includes(form), `${path}: ${form}`);
    for (const { value, options } of filters) assert.ok(options.some(([id]) => id === value));
    const [id, query = ''] = path.split('?');
    const html = await app.get(`/api/office/modules/${id}/laporan.html?${query}`);
    assert.match(html.headers.get('content-disposition'), /\.html"$/);
    const text = await html.text();
    assert.ok(text.includes(document.id), 'berkas berasal dari dokumen yang sedang tampil');
    for (const number of numbers(document)) assert.ok(text.includes(number), `${path}: ${number}`);
    const pdf = await app.get(`/api/office/modules/${id}/laporan.pdf?${query}`);
    assert.equal(Buffer.from(await pdf.arrayBuffer()).subarray(0, 5).toString(), '%PDF-');
  }
  // Paid Media terpisah dari organik dan menyebut alasannya.
  const paid = await module('paid-media?platform=meta-ads');
  assert.deepEqual([paid.document, paid.filters[0].value], [null, 'meta-ads']);
  assert.match(paid.reason, /terpisah dari performa organik/);
  // Tanpa data pribadi di jawaban Repeat Guest.
  assert.doesNotMatch(JSON.stringify(await module('repeat-guest')), /@|"(?:email|phone|guest_name|reservation_number)/i);
  assert.equal((await app.get('/api/office/modules/tidak-ada')).status, 404);
  assert.equal((await fetch(`${app.base}/api/office/modules/repeat-guest`)).status, 401);
  assert.equal(app.state.luna, 0, 'analisis tidak dikirim ke Luna');
  assert.ok(wita());
});

test('LinkedIn di dalam Social Media: merek terpisah, laporan lama dan ID-nya tetap', async (t) => {
  const app = await startOffice();
  t.after(app.stop);
  const { document } = await (await app.get('/api/office/modules/social-media?platform=linkedin')).json();
  const summary = document.sections.find(({ title }) => title === 'Ringkasan per kanal');
  assert.deepEqual(summary.rows.map(([name]) => name), ['LinkedIn · GRÜN Resorts', 'LinkedIn · Stilt Studios']);
  assert.ok(!summary.total, 'tidak ada penjumlahan antarkanal');
  // Permintaan lama lewat Koordinator menghasilkan laporan Social Media.
  const answer = await app.ask('Buat laporan LinkedIn');
  assert.equal(answer.report?.kind, 'social-media', answer.text);
  const reports = (await (await app.get(FEED)).json()).reports;
  for (const report of reports.filter(({ kind }) => kind === 'linkedin')) assert.match(report.id, /^\d{4}-\d{2}-\d{2}\.\d+\.social-media$/);
});

test('Mode nyata tanpa sumber menyebut alasannya dan tidak pernah memakai data contoh', async (t) => {
  const app = await startOffice({ env: { GRUN_HERMES_FIXTURE: '0', GRUN_SUPABASE_RO_MOCK_URL: undefined, GRUN_RUST_OPENAI_MOCK_URL: undefined, GRUN_SUPABASE_RO_VIEW: undefined } });
  t.after(app.stop);
  await Promise.all(FUNCTIONS.filter(({ id }) => id !== 'operations').map(async ({ id }) => {
    const text = await (await app.get(`/api/office/modules/${id}`)).text();
    const found = JSON.parse(text);
    assert.equal(found.document, null, id);
    assert.ok(found.reason.length > 20, `${id}: ${found.reason}`);
    assert.doesNotMatch(text, /sintetis|data contoh/i, id);
  }));
  const answer = await app.ask('Buat laporan LinkedIn');
  assert.match(answer.text, /belum dapat dibuat.*belum terhubung/s);
  assert.equal(answer.report, undefined);
});
