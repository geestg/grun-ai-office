// Ketentuan arsitektur: Kantor hanya menampilkan aktivitas agen, dan hanya karakter Koordinator yang membuka
// Coordinator Workspace saat diklik. Percakapan, laporan, analisis, unduhan, dan arsip
// hanya ada di Coordinator Workspace, lewat satu tombol Tanya Koordinator. Bila tes ini gagal, perbaiki kodenya,
// bukan tesnya. Alasannya ada di README, bagian "Ketentuan interaksi".
import assert from 'node:assert/strict';
import { access, readdir, readFile } from 'node:fs/promises';
import test from 'node:test';
import { AGENTS } from '../shared/roster.js';
import { CHARACTERS, pickCharacter, workOf, WORKSPACE_AGENT } from '../src/activity.js';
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

// Kesalahan yang pernah terjadi: setiap karakter membuka halaman hasil kerjanya. Tes ini menjalankan aturan kliknya
// untuk semua karakter di Kantor, termasuk Operations yang bukan bagian dari roster backend.
test('Klik karakter: hanya Koordinator membuka Workspace, semua agen lain hanya memunculkan bubble', async () => {
  assert.equal(WORKSPACE_AGENT, 'coordinator');
  assert.deepEqual(CHARACTERS.map(({ id }) => id).sort(), [...AGENTS.map(({ id }) => id), 'operations-desk'].sort(), 'tidak ada karakter yang luput');
  for (const { id } of CHARACTERS) {
    const happened = [];
    pickCharacter(id, { openWorkspace: () => happened.push('workspace'), showBubble: (agent) => happened.push(`bubble:${agent}`) });
    assert.deepEqual(happened, [id === 'coordinator' ? 'workspace' : `bubble:${id}`], id);
  }
  const main = await read('src/main.js');
  // Kanvas dan tombol nama memakai satu jalan yang sama, dan jalan itu hanya mengenal pickCharacter.
  assert.match(main, /stage\?\.onClick\(\(id\) => \{ if \(id\) visit\(id, \$\('home'\)\); \}\)/);
  assert.match(main, /createTags\(stage, \$\('tags'\), \{ onSelect: \(id, from\) => visit\(id, from\) \}\)/);
  const visit = main.slice(main.indexOf('function visit(id, from)'), main.indexOf('stage?.onClick('));
  assert.equal(visit.match(/pickCharacter\(id/g).length, 1);
  assert.deepEqual([...visit.matchAll(/\bgo\(([^;]*)\);/g)].map(([, to]) => to), ['pageHash(), from'], 'satu-satunya perpindahan adalah halaman Koordinator');
  assert.ok(visit.indexOf('go(') > visit.indexOf('openWorkspace') && visit.indexOf('go(') < visit.indexOf('showBubble'));
  assert.doesNotMatch(visit, /ask\.|desk\.(?:show|reader)|location/);
  assert.doesNotMatch(main, /AGENT_VIEW/, 'Kantor tidak menuju tampilan per agen');
  // Menu Tim hanya memantau: tidak ada tombol, tautan, atau penangan klik di barisnya.
  const team = main.slice(main.indexOf("const team = $('more-agents')"), main.indexOf('function mark()'));
  assert.ok(team.length > 200);
  assert.doesNotMatch(team, /'button'|'a'|onclick|'click'|\bgo\(|ask\./);
});

test('Agen hanya menyebut pekerjaan yang sedang berjalan: tanpa status menganggur atau pekerjaan terakhir', async () => {
  const now = new Date('2026-12-31T08:00:00Z');
  const task = (state, at = '2026-12-31T07:30:00Z') => ({ state: `TASK_STATE_${state}`, at });
  const feed = { reports: [{ id: 'r1', agent: 'revenue-yield', kind: 'pick-up', created_at: '2026-12-31T02:00:00Z' }], agents: [
    { agent: 'revenue-yield', report: 'r1', task: task('COMPLETED') }, { agent: 'social-media', report: null, task: task('FAILED') },
    { agent: 'rate-parity', report: 'r1', task: task('CANCELED') }, { agent: 'reporting-desk', task: task('INPUT_REQUIRED') },
    { agent: 'meta-ads', report: null, reason: 'Akun Meta Ads belum dihubungkan.', task: null },
    { agent: 'grun-mail', report: null, task: task('WORKING') }, { agent: 'ota-rank', report: null, task: task('SUBMITTED') },
  ] };
  const working = Object.fromEntries(CHARACTERS.map(({ id }) => [id, workOf(id, { feed }, now)]).filter(([, work]) => work));
  const since = 'Mengerjakan tugas sejak hari ini 15.30 WITA';
  assert.deepEqual(working, { 'grun-mail': since, 'ota-rank': since });
  assert.equal(workOf('revenue-yield', { feed, live: new Map([['revenue-yield', 'Memvalidasi data']]) }, now), 'Memvalidasi data');
  assert.equal(workOf('ota-rank', {}, now), '');
  // Bubble dan menu Tim memakai fungsi yang sama, dan tidak ada kata status menganggur di antarmuka.
  const names = (await readdir(new URL('../src/', import.meta.url))).filter((name) => name.endsWith('.js'));
  const sources = (await Promise.all(names.map((name) => read(`src/${name}`)))).join('\n');
  assert.doesNotMatch(sources + await read('index.html'), /['"`>]Siaga|Tugas terakhir|Lihat hasil/);
  // Deretan rincian sudah dihapus dan tidak punya pengganti.
  assert.doesNotMatch(sources, /detailBar|detail-bar|detail-pane|'Metodologi'|'Riwayat versi'|versionsOf/);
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
    ['repeat-guest?laporan=guest-happiness', ['line', 'ranking', 'grouped']],
    ['social-media?platform=linkedin&metrik=interaksi&periode=30', ['line']],
    ['social-media?platform=semua&metrik=engagement-rate&periode=30', ['line', 'diverging']],
    ['paid-media?platform=google-ads&laporan=hasil&periode=30', ['line', 'ranking']],
    ['paid-media?platform=meta-ads&laporan=hasil&periode=30', ['line', 'ranking', 'grouped']],
    ['social-media?platform=semua&metrik=pola-konten', ['diverging', 'heatmap']],
    ['paid-media?platform=google-ads&laporan=kata-kunci', ['ranking']],
    ['paid-media?platform=meta-ads&laporan=materi', ['ranking']],
    ['paid-media?platform=website&periode=7', ['line', 'ranking', 'diverging']],
    ['paid-media?platform=whatsapp&periode=7', ['line', 'ranking', 'diverging']],
    ['operations', ['grouped', 'bullet']],
    ['b2b-mail', []],
    ['sales-pick-up?laporan=per-jam&properti=canggu', ['line', 'diverging']],
    ['pricing-yielding?laporan=pembanding&properti=ubud', ['line', 'ranking']],
    ['pricing-yielding?laporan=peringkat-ota&properti=uluwatu', ['calendar', 'grouped', 'ranking']],
    ['b2b-mail?laporan=kotak-masuk', ['ranking', 'line']],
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
  // Belanja dan klik terpisah dari hasil, dan kedua platform memakai aturan yang sama. Semuanya data contoh yang berlabel.
  for (const platform of ['google-ads', 'meta-ads']) {
    const ads = await module(`paid-media?platform=${platform}&periode=30`);
    assert.deepEqual([ads.filters[0].value, ads.document.synthetic, ads.document.status, ads.document.kpis.map(({ label }) => label)], [platform, true, 'parsial', ['Belanja iklan', 'Klik', 'CTR', 'Biaya per klik']]);
    assert.deepEqual(ads.document.sections.map(({ chart }) => chart?.form), ['line', 'diverging', 'line']);
    assert.doesNotMatch(JSON.stringify(ads.document.sections), /onversi|booking/i, 'klik tidak diatribusikan ke booking');
    // Hasilnya selalu menyebut platform yang mencatatnya, dan tidak memuat angka VHP.
    const { document } = await module(`paid-media?platform=${platform}&laporan=hasil&periode=30`);
    const name = platform === 'meta-ads' ? 'Meta Ads' : 'Google Ads';
    assert.ok(document.kpis.every(({ label }) => label.endsWith(`menurut ${name}`)), JSON.stringify(document.kpis));
    assert.ok(document.gaps.some(({ reason }) => /tidak dijumlahkan dengan platform lain/.test(reason)));
    assert.doesNotMatch(JSON.stringify(document.sections), /VHP/);
  }
  // Setiap funnel memakai satu kelompok hitungan: tidak ada tahap yang lebih besar daripada tahap sebelumnya.
  for (const [platform, title] of [['website', 'Funnel website'], ['whatsapp', 'Tahap percakapan']]) {
    const { document } = await module(`paid-media?platform=${platform}&periode=30`);
    const { values } = document.sections.find((section) => section.title === title).chart.measures[0].series[0];
    assert.ok(values.length > 2 && values.every((value, at) => !at || value <= values[at - 1]), `${platform}: ${values}`);
  }
  // Tanpa data pribadi di jawaban Repeat Guest.
  for (const path of ['repeat-guest', 'repeat-guest?laporan=guest-happiness']) assert.doesNotMatch(JSON.stringify(await module(path)), /@|"(?:email|phone|guest_name|reservation_number)/i, path);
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

test('Satu tanggal yang belum dimuat meninggalkan celah di Day by Day, bukan laporan kosong atau total yang keliru', async (t) => {
  const app = await startOffice();
  t.after(app.stop);
  const gap = wita(-3);
  app.state.missing.add(gap);
  const read = async (kind) => (await (await app.get(`/api/office/modules/sales-pick-up?laporan=${kind}&properti=uluwatu&periode=7-hari`)).json());
  const { document } = await read('pick-up');
  assert.equal(document.status, 'parsial');
  const days = document.sections.find(({ title }) => title === 'Day by Day');
  const values = days.chart.measures[0].series[0].values;
  assert.deepEqual([values.length, values.filter((value) => value === null).length], [7, 1]);
  assert.deepEqual(document.kpis, [], 'total sebagian tidak tampil sebagai angka utama');
  assert.ok(!document.sections.some(({ title }) => ['Channels', 'Pembanding', 'Pick Up Report'].includes(title)), 'yang membutuhkan periode utuh ditahan');
  assert.match(document.findings[0], /^6 dari 7 tanggal sudah terbaca/);
  // Pertanyaan tentang yang ditahan dijawab dari laporan ini, bukan dari laporan lain atau Luna.
  const context = { module: 'sales-pick-up', query: 'laporan=pick-up&properti=uluwatu&periode=7-hari' };
  for (const [text, told] of [['Kenapa revenue kosong?', /Belum tersedia: Total booking, room nights, revenue.*6 dari 7/s], ['Kanal mana yang terbesar?', /Belum tersedia: Kanal dan pembanding/]]) {
    const answer = await app.ask(text, { context });
    assert.match(answer.text, told, text);
    assert.doesNotMatch(answer.text, /Rp\d/, text);
  }
  assert.equal(app.state.luna, 0);
  const channels = await read('channels');
  assert.ok(!channels.document && /belum lengkap/.test(channels.reason), 'kanal tidak dapat dijawab dari periode yang berlubang');
});

test('Tanya Koordinator menjawab dari tampilan yang sedang dibuka, sesuai filternya', async (t) => {
  const app = await startOffice();
  t.after(app.stop);
  const asked = async (module, query, text) => {
    const { document } = await (await app.get(`/api/office/modules/${module}?${query}`)).json();
    return { document, answer: await app.ask(text, { context: { module, query } }) };
  };
  // Social Media: platform, brand, metrik, dan periode yang dipilih.
  const social = await asked('social-media', 'platform=linkedin&brand=stilt-studios&metrik=tayangan&periode=30', 'Berapa tayangannya?');
  const views = social.document.kpis.find(({ label }) => label.startsWith('Tayangan')).value;
  assert.ok(social.answer.text.includes(views) && social.answer.text.includes('Stilt Studios'), social.answer.text);
  assert.ok(social.answer.text.includes(social.document.period.split(' ·')[0]), social.document.period);
  // Pricing: properti dan rentang tanggal inap.
  const pricing = await asked('pricing-yielding', 'properti=uluwatu&rentang=30', 'Ringkas laporan ini');
  assert.ok(pricing.answer.text.includes('GRÜN Uluwatu') && pricing.answer.text.includes(pricing.document.findings[0]), pricing.answer.text);
  // Sales: laporan dan properti yang sedang tampil.
  const sales = await asked('sales-pick-up', 'laporan=pick-up&properti=canggu&periode=terakhir', 'Berapa room nights?');
  assert.ok(sales.answer.text.includes('GRÜN Canggu') && sales.answer.text.includes(sales.document.kpis.find(({ label }) => label === 'Room nights').value), sales.answer.text);
  const biggest = await asked('sales-pick-up', 'laporan=pick-up&properti=canggu&periode=terakhir', 'Kanal mana yang terbesar?');
  const top = biggest.document.sections.find(({ title }) => title === 'Channels').chart;
  assert.ok(biggest.answer.text.includes(`| ${top.labels[0]} |`) && !biggest.answer.text.includes(`| ${top.labels[1]} |`), biggest.answer.text);
  // Yang ditanya adalah apa yang dirinci tabelnya: satu baris, dari bagian yang benar.
  for (const [module, query, text, told] of [
    ['repeat-guest', '', 'Asal tamu mana yang tertinggi?', /\*\*Segmentasi\*\*/],
    ['pricing-yielding', 'properti=semua&rentang=30', 'Properti mana yang paling tertinggal?', /\*\*Gap per properti\*\*/],
    ['pricing-yielding', 'properti=uluwatu&rentang=90', 'Pekan mana yang paling tertinggal?', /\*\*Gap per pekan\*\*/],
    ['social-media', 'platform=linkedin&metrik=tayangan&periode=7', 'Brand mana yang tertinggi?', /\*\*Ringkasan per kanal\*\*/],
  ]) {
    const { answer } = await asked(module, query, text);
    assert.match(answer.text, told, text);
    assert.equal(answer.text.split('\n').filter((line) => line.startsWith('| ')).length, 3, `${text} dijawab satu baris: ${answer.text}`);
  }
  // Laporan historis menyebut ID versinya.
  await app.get('/api/office/briefing');
  const id = `${wita()}.1`;
  const past = await app.ask('Ringkas laporan ini', { context: { report: `${id}.revenue-yield` } });
  assert.ok(past.text.includes(`versi briefing ${id}`), past.text);
  assert.equal(app.state.luna, 0, 'isi laporan tidak dikirim ke Luna');
  // Konteks yang tidak dikenal diabaikan; tanpa PIN laporannya tidak dibuka.
  for (const context of [{ report: '../x' }, { module: 'tidak-ada', query: '' }, 'teks', { module: 7 }]) assert.equal((await app.ask('Berapa room nights?', { context })).status, 200);
  const outside = await fetch(`${app.base}/api/chat`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ agentId: 'coordinator', context: { report: `${id}.revenue-yield` }, messages: [{ role: 'user', content: 'Ringkas laporan ini' }] }) });
  assert.doesNotMatch(await outside.text(), /versi briefing/);
});

test('Mode nyata tanpa sumber menyebut alasannya dan tidak pernah memakai data contoh', async (t) => {
  const app = await startOffice({ env: { GRUN_HERMES_FIXTURE: '0', GRUN_SUPABASE_RO_MOCK_URL: undefined, GRUN_RUST_OPENAI_MOCK_URL: undefined, GRUN_SUPABASE_RO_VIEW: undefined } });
  t.after(app.stop);
  await Promise.all(FUNCTIONS.map(async ({ id }) => {
    const text = await (await app.get(`/api/office/modules/${id}`)).text();
    const found = JSON.parse(text);
    assert.equal(found.document, null, id);
    assert.ok(found.reason.length > 20, `${id}: ${found.reason}`);
    assert.doesNotMatch(text, /sintetis|data contoh/i, id);
  }));
  // Setiap sumber Paid Media menyebut alasannya sendiri, terpisah dari performa organik.
  for (const [platform, told] of [['google-ads', /terpisah dari performa organik/], ['meta-ads', /terpisah dari performa organik/], ['website', /Google Analytics/], ['whatsapp', /pemilik data WhatsApp/]]) {
    const paid = await (await app.get(`/api/office/modules/paid-media?platform=${platform}`)).json();
    assert.deepEqual([paid.document, paid.filters[0].value], [null, platform]);
    assert.match(paid.reason, told);
    // Fungsi tanpa data menjawab alasannya, bukan dugaan.
    const why = await app.ask('Kenapa datanya kosong?', { context: { module: 'paid-media', query: `platform=${platform}` } });
    assert.match(why.text, /belum tersedia/);
    assert.doesNotMatch(why.text, /Rp\d/);
  }
  // Analisis yang sumbernya menunggu keputusan perusahaan hanya menyebut apa yang ditunggu, di panel dan di percakapan.
  for (const [path, asked, told] of [
    ['sales-pick-up?laporan=per-jam', 'Hour by Hour', /tanpa jam/], ['pricing-yielding?laporan=pembanding', 'hotel pembanding', /belum disahkan Revenue/],
    ['pricing-yielding?laporan=peringkat-ota', 'peringkat OTA', /sumber pengamatan peringkat OTA/], ['b2b-mail?laporan=kotak-masuk', 'kotak masuk', /izin baca Gmail/],
  ]) {
    const waiting = await (await app.get(`/api/office/modules/${path}`)).json();
    assert.deepEqual([waiting.document, waiting.filters[0].value], [null, path.split('=')[1]]);
    assert.match(waiting.reason, told);
    assert.match((await app.ask(`Buat laporan ${asked}`)).text, told);
  }
  // Pola isi konten menunggu tanda dari Marketing, walaupun LinkedIn-nya tersambung.
  const patterns = await (await app.get('/api/office/modules/social-media?metrik=pola-konten')).json();
  assert.deepEqual([patterns.document, patterns.filters[2].value], [null, 'pola-konten']);
  assert.match(patterns.reason, /belum diberi tanda.*Marketing/);
  const answer = await app.ask('Buat laporan LinkedIn');
  assert.match(answer.text, /belum dapat dibuat.*belum terhubung/s);
  assert.equal(answer.report, undefined);
});

test('Traceability matrix: setiap file acuan punya target, dan setiap bukti yang disebut ada di repo', async () => {
  const text = await readFile(new URL('../contracts/traceability-matrix.md', import.meta.url), 'utf8');
  for (const name of ['Sales Production (4)', 'Pick Up GRÜN Uluwatu', 'Pricing Cockpit', 'Yielding & Sales', 'Brief AI Office', 'Morning Board', 'Guest Happiness Board', 'Tamu repeater', 'Sales priorities', 'LinkedIn kedua brand', 'Social media candidates', 'VHP Direct API']) {
    assert.ok(text.includes(name), name);
  }
  const rows = text.split('\n').filter((line) => line.split(' | ').length === 10 && !line.startsWith('| Fungsi bisnis') && !line.startsWith('| ---')).map((line) => line.slice(2, -2).split(' | '));
  assert.ok(rows.length > 50);
  const level = rows.map((row) => Number(row[8][0]));
  assert.ok(level.every((at) => at >= 1 && at <= 5));
  const counted = text.match(/\| Baris \| (.+) \|/)[1].split(' | ').map(Number);
  assert.deepEqual(counted, [...[1, 2, 3, 4, 5].map((at) => level.filter((found) => found === at).length), level.length]);
  // Persyaratan asli dan keputusan pengembangan dibedakan. Tambahan teknis tidak pernah menjadi target.
  for (const origin of ['Acuan', 'Keputusan', 'Teknis']) {
    assert.equal(rows.filter((row) => row[1] === origin).length, Number(text.match(new RegExp(`\\| ${origin} \\| [^|]+ \\| (\\d+) \\|`))[1]), origin);
  }
  for (const [fungsi, , , , , backend, dashboard, tes, status, hambatan] of rows) {
    for (const [, path] of `${backend} ${dashboard} ${tes}`.matchAll(/`([^` ]+\/[^` ]+)`/g)) {
      if (!path.startsWith('/')) await access(new URL(`../${path}`, import.meta.url));
    }
    if (Number(status[0]) >= 3) assert.match(tes, /`/, `${fungsi}: tingkat ${status} memerlukan tes`);
    if (Number(status[0]) < 4) assert.notEqual(hambatan, 'Tidak ada', `${fungsi}: tingkat ${status} memerlukan alasannya`);
  }
});
