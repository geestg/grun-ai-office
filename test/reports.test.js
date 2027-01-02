import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtemp, readdir, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import test from 'node:test';
import { PRICES, writePrices } from './support/hotels.js';
import { produced, startOffice, wita } from './support/office.js';

const UUID = /^[0-9a-f-]{36}$/;
const rupiah = (value) => `Rp${Number(value).toLocaleString('id-ID')}`;
async function office(t, options) {
  const app = await startOffice(options);
  t.after(app.stop);
  return app;
}

test('Manager meminta laporan: delegasi, validasi Rust, Reporting Desk, riwayat, PDF, dan HTML', async (t) => {
  const app = await office(t);
  const answer = await app.ask('Buat laporan Pick Up Uluwatu kemarin dalam PDF');
  assert.deepEqual(answer.last, { done: true });

  const agents = answer.tasks.filter((task) => task.state === 'TASK_STATE_COMPLETED').map((task) => task.agentId);
  assert.deepEqual(agents, ['revenue-yield', 'reporting-desk', 'coordinator']);
  const stages = answer.events.filter((event) => event.stage).map((event) => event.stage.state);
  assert.deepEqual(stages, ['berjalan', 'selesai']);
  const at = (find) => answer.events.findIndex(find);
  assert.ok(at((event) => event.task?.agentId === 'revenue-yield' && event.task.state === 'TASK_STATE_COMPLETED') < at((event) => event.stage)
    && at((event) => event.stage?.state === 'selesai') < at((event) => event.task?.agentId === 'reporting-desk'), 'Reporting Desk bekerja setelah validasi');

  const row = produced('GRÜN Uluwatu', wita(-1));
  assert.match(answer.report.id, UUID);
  assert.deepEqual([answer.report.formats, answer.report.synthetic, answer.report.property], [['pdf'], true, 'GRÜN Uluwatu']);
  assert.match(answer.text, new RegExp(`- Room nights: ${row.room_nights}\\n`));
  assert.ok(answer.text.includes(rupiah(row.revenue_booked_idr)));
  for (const part of ['Temuan utama', 'Rekomendasi', 'Status data: ', 'Data contoh']) assert.ok(answer.text.includes(part), part);
  assert.equal(app.state.luna, 0, 'laporan tidak dikirim ke Luna');

  const listed = (await (await app.get('/api/office/reports')).json()).reports;
  assert.deepEqual(listed.map((report) => report.id), [answer.report.id]);
  const document = await (await app.get(`/api/office/reports/${answer.report.id}`)).json();
  assert.ok(document.sections.some((section) => section.chart?.measures[0].series[0].values.some(Number.isFinite)));
  assert.ok(document.origins.length && document.steps.length === 4 && document.findings.length && document.recommendations.length);
  const day = document.sections.find((section) => section.title === 'Day by Day');
  assert.equal(day.rows.length, 14);
  assert.deepEqual(day.rows.at(-1), [wita(-1), String(row.room_nights)]);

  const pdf = await app.get(`/api/office/reports/${answer.report.id}/laporan.pdf`);
  assert.deepEqual([pdf.status, pdf.headers.get('content-type')], [200, 'application/pdf']);
  assert.match(pdf.headers.get('content-disposition'), /attachment; filename="pick-up-grun-uluwatu-\d{4}-\d{2}-\d{2}\.pdf"/);
  const bytes = Buffer.from(await pdf.arrayBuffer());
  assert.equal(bytes.subarray(0, 5).toString(), '%PDF-');
  const file = resolve(app.directory, 'laporan.pdf');
  await writeFile(file, bytes);
  let text;
  try { text = execFileSync('pdftotext', ['-layout', file, '-'], { encoding: 'utf8' }); } catch (error) { if (error.code !== 'ENOENT') throw error; }
  if (text) {
    for (const part of ['Laporan Pick Up · GRÜN Uluwatu', 'Temuan utama', 'Rekomendasi', 'Kelengkapan data', 'Sumber', 'Data contoh', rupiah(row.revenue_booked_idr), 'Halaman 1 dari']) {
      assert.ok(text.includes(part), `PDF memuat ${part}`);
    }
  }
  const html = await app.get(`/api/office/reports/${answer.report.id}/laporan.html`);
  assert.match(html.headers.get('content-security-policy'), /default-src 'none'.*sandbox/);
  const page = await html.text();
  assert.ok(page.includes('<svg') && page.includes('<table') && page.includes(rupiah(row.revenue_booked_idr)) && !/<script|https?:\/\//.test(page));
});

test('Permintaan yang kurang ditanyakan, lalu dilengkapi pada tugas yang sama', async (t) => {
  const app = await office(t);
  const first = await app.ask('Buat laporan Channels');
  assert.match(first.text, /properti mana.*periode apa/i);
  assert.equal(first.tasks.at(-1).state, 'TASK_STATE_INPUT_REQUIRED');
  assert.equal(app.state.reads, 0, 'sumber tidak dibaca sebelum cakupannya jelas');
  const taskId = first.tasks.at(-1).id;
  const second = await app.ask('Canggu, bulan lalu', { taskId, history: [{ role: 'user', content: 'Buat laporan Channels' }, { role: 'assistant', content: first.text }] });
  assert.deepEqual([second.last, second.report?.property, second.report?.kind], [{ done: true }, 'GRÜN Canggu', 'channels']);
  const document = await (await app.get(`/api/office/reports/${second.report.id}`)).json();
  const titles = document.sections.map((section) => section.title);
  assert.ok(titles.includes('Property × Channel') && titles.includes('Sales by Channels, MoM dan YoY'), titles.join());
  assert.deepEqual([document.status, document.gaps], ['lengkap', []]);
});

test('Revisi memakai cakupan laporan yang sedang dibuka, juga untuk hasil terjadwal', async (t) => {
  const app = await office(t);
  const { report } = await app.ask('Buat laporan Pick Up Canggu 7 hari');
  const pdf = await app.ask('Tentang laporan Pick Up GRÜN Canggu: ganti ke PDF saja', { report: report.id });
  assert.deepEqual([pdf.report.property, pdf.report.period, pdf.report.formats], ['GRÜN Canggu', report.period, ['pdf']]);
  const moved = await app.ask('Tentang laporan Pick Up GRÜN Canggu: buat untuk kemarin', { report: report.id });
  assert.equal(moved.report.property, 'GRÜN Canggu');
  assert.ok(moved.text.includes(`Room nights: ${produced('GRÜN Canggu', wita(-1)).room_nights}`), moved.text);

  await app.get('/api/office/briefing');
  const scheduled = await app.ask('Tentang laporan Pick Up GRÜN Uluwatu: jadikan Channels', { report: `${wita()}.1.revenue-yield` });
  assert.deepEqual([scheduled.report?.kind, scheduled.report?.property], ['channels', 'GRÜN Uluwatu'], scheduled.text);
  // Laporan yang tidak dikenal tidak menebak cakupan, dan pertanyaan tidak berubah menjadi laporan baru.
  assert.equal((await app.ask('Tentang laporan Pick Up: buat untuk kemarin', { report: '../x' })).report, undefined);
  assert.equal((await app.ask('Tentang laporan Pick Up GRÜN Canggu: kenapa turun?', { report: report.id })).report, undefined);
});

test('Data kosong atau parsial tidak pernah menjadi laporan lengkap', async (t) => {
  const app = await office(t);
  app.state.missing.add(wita(-3));
  const partial = await app.ask('Buat laporan pick up uluwatu kemarin');
  assert.equal(partial.report.status, 'parsial');
  assert.match(partial.text, /1 dari 14 tanggal belum tersedia/);
  assert.equal(partial.tasks.at(-1).partial, true);
  const document = await (await app.get(`/api/office/reports/${partial.report.id}`)).json();
  const day = document.sections.find((section) => section.title === 'Day by Day');
  assert.deepEqual([day.rows[11], day.chart.measures[0].series[0].values[11], day.chart.labels[11]], [[wita(-3), null], null, wita(-3)], 'tanggal kosong tetap kosong di grafik');

  app.state.missing.add(wita(-1));
  for (const [prompt, reason] of [
    ['Buat laporan pick up uluwatu kemarin', /belum dapat dibuat.*belum lengkap/s],
    ['Buat laporan On the Books Uluwatu PDF', /belum dapat dibuat.*tanggal inap/s],
    ['Buat laporan Guest Happiness Uluwatu', /belum dapat dibuat/],
  ]) {
    const answer = await app.ask(prompt);
    assert.deepEqual([answer.last, answer.report], [{ done: true }, undefined], prompt);
    assert.match(answer.text, reason, prompt);
    assert.doesNotMatch(answer.text, /Rp\d|room nights dari/, prompt);
  }
  app.state.down = true;
  const failed = await app.ask('Buat laporan sales production uluwatu 7 hari');
  assert.match(failed.text, /gagal dibaca/);
  assert.equal((await (await app.get('/api/office/reports')).json()).reports.length, 1, 'tidak ada dokumen kosong di riwayat');
  assert.equal(app.state.luna, 0);
});

test('Hari pencilan tetap dihitung apa adanya dan manager diminta memastikan bookingnya', async (t) => {
  const app = await office(t);
  const calm = await app.ask('Buat laporan pick up uluwatu kemarin');
  assert.doesNotMatch(calm.text, /jauh di atas hari lain/);
  // Satu booking Event besar pada hari terakhir. Total dan kanalnya tetap cocok.
  app.state.adjust = (row) => {
    if (row.business_date !== wita(-1) || row.property !== 'GRÜN Uluwatu') return row;
    const [first, ...rest] = row.pick_up.channels;
    return { ...row, room_nights: row.room_nights + 400, pick_up: { ...row.pick_up, channels: [{ ...first, room_nights: first.room_nights + 400 }, ...rest] } };
  };
  const answer = await app.ask('Buat laporan pick up uluwatu kemarin');
  assert.match(answer.text, /jauh di atas hari lain\. Pastikan booking terbesarnya/);
  assert.match(answer.text, new RegExp(`Room nights: ${produced('GRÜN Uluwatu', wita(-1)).room_nights + 400}\\n`));
});

test('Keputusan atas rekomendasi tercatat lewat Koordinator, tampil di laporannya, dan tidak menjalankan apa pun', async (t) => {
  const app = await office(t);
  const module = (query) => app.get(`/api/office/modules/b2b-mail${query}`).then((response) => response.json());
  const { document } = await module('');
  const context = { module: 'b2b-mail', query: '' };
  assert.deepEqual(document.decisions, document.recommendations.map(() => null));

  const unopened = await app.ask('Setujui rekomendasi 1');
  assert.match(unopened.text, /Buka dulu laporannya/);
  assert.ok(!unopened.events.some((event) => event.decided));
  const denied = await fetch(`${app.base}/api/chat`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ agentId: 'coordinator', context, messages: [{ role: 'user', content: 'Setujui rekomendasi 1' }] }) });
  assert.equal(denied.status, 401);

  const approved = await app.ask('Setujui rekomendasi 2, target dua balasan pekan ini', { context });
  const [, code] = /\*\*(R-\d{4}-\d{2}-01)\*\* · Disetujui/.exec(approved.text);
  assert.ok(approved.text.includes(document.recommendations[1]) && approved.text.includes('target dua balasan pekan ini') && approved.text.includes('tidak diubah'), approved.text);
  assert.deepEqual([approved.last, approved.events.some((event) => event.decided)], [{ done: true }, true]);
  assert.ok(!approved.text.includes('Luna'), 'keputusan tidak memerlukan ringkasan');
  assert.match((await module('')).document.decisions[1], new RegExp(`^Disetujui .+ · ${code} · target dua balasan pekan ini$`));

  assert.equal((await module('')).document.accuracy, null, 'belum ada hasil yang dapat dibandingkan');
  assert.match((await app.ask(`Apakah ${code} berhasil?`)).text, /Riwayat/, 'bertanya tidak mencatat hasil');
  assert.match((await app.ask(`${code} berhasil, dua klien membalas`)).text, /Berhasil[^]*Prediksi dua balasan pekan ini: tercapai[^]*Keyakinan B2B: dugaan, 1 berhasil berturut-turut dari 1 hasil/);
  assert.match((await module('')).document.accuracy, /^Tingkat tepat prediksi .+: 1 dari 1 \(100%\)\.$/);
  const list = (await app.ask('Rekomendasi apa yang sudah disetujui?', { context })).text;
  assert.ok(list.includes(`| ${code} | B2B |`) && list.includes('dua klien membalas'), list);
  // Pertanyaan biasa tentang rekomendasi tetap dijawab dari laporannya.
  assert.ok((await app.ask('Apa rekomendasinya?', { context })).text.includes(document.recommendations[0]));

  const report = (await app.ask('Buat laporan Pick Up Uluwatu kemarin')).report.id;
  const stored = () => app.get(`/api/office/reports/${report}`).then((response) => response.json());
  const before = await stored();
  assert.match((await app.ask('Tolak rekomendasi 1 karena stok habis', { context: { report } })).text, /Ditolak[^]*Catatan: stok habis/);
  const { decisions, ...after } = await stored();
  assert.match(decisions[0], /^Ditolak /);
  assert.deepEqual(after, (({ decisions: _, ...rest }) => rest)(before), 'isi laporan tersimpan tidak berubah');
  assert.equal(app.state.luna, 0);
});

test('Dua topik dalam satu pesan dikerjakan dua agen pada saat yang sama, dan setiap perubahan statusnya tercatat', async (t) => {
  const app = await office(t);
  const answer = await app.ask(`Tampilkan Pick Up Uluwatu ${wita(-1)} dan prospek B2B mana yang perlu follow-up?`);
  const children = answer.tasks.filter((task) => task.parentTaskId);
  const states = children.map((task) => `${task.agentId} ${task.state.replace('TASK_STATE_', '')}`);
  const at = (text) => states.indexOf(text);
  assert.ok(Math.max(at('reporting-desk WORKING'), at('revenue-yield WORKING')) < Math.min(at('reporting-desk COMPLETED'), at('revenue-yield COMPLETED')), states.join(', '));
  assert.ok(at('revenue-yield WORKING') >= 0 && answer.text.includes('### Reporting Desk') && answer.text.includes('### Revenue & Yield'), answer.text);
  assert.ok(answer.text.includes(String(produced('GRÜN Uluwatu', wita(-1)).room_nights)) && answer.text.includes('Contoh Retret Pagi'));

  const files = (await readdir(app.directory)).filter((name) => /^[0-9a-f-]{36}\.json$/.test(name));
  const saved = await Promise.all(files.map(async (name) => JSON.parse(await readFile(resolve(app.directory, name), 'utf8'))));
  assert.equal(saved.length, 3);
  for (const { metadata: { trail }, status } of saved) {
    assert.deepEqual(trail.map(({ state }) => state.replace('TASK_STATE_', '')), ['SUBMITTED', 'WORKING', 'COMPLETED']);
    assert.ok(trail[0].at <= trail[1].at && trail[1].at <= trail[2].at && trail[2].at === status.timestamp);
  }
});

test('Laporan dan notifikasi memerlukan PIN, dan ID asing ditolak', async (t) => {
  const app = await office(t);
  const { report } = await app.ask('/laporan b2b html');
  for (const path of ['reports', `reports/${report.id}`, `reports/${report.id}/laporan.pdf`, 'notifications']) {
    assert.equal((await fetch(`${app.base}/api/office/${path}`)).status, 401, path);
  }
  const denied = await fetch(`${app.base}/api/chat`, { method: 'POST', headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ agentId: 'coordinator', messages: [{ role: 'user', content: 'Buat laporan b2b' }] }) });
  assert.equal(denied.status, 401);
  for (const path of ['reports/..%2F..%2Fetc', 'reports/2026-12-30.1', `reports/${report.id}/laporan.exe`, 'reports/00000000-0000-4000-8000-000000000000']) {
    assert.equal((await app.get(`/api/office/${path}`)).status, 404, path);
  }
});

test('Tebakan PIN dibatasi per alamat, dan halaman yang belum masuk tidak ikut terkunci', async () => {
  const office = await startOffice();
  try {
    const verify = (code) => fetch(`${office.base}/api/verify`, { headers: code ? { 'x-access-code': code } : {} });
    for (let at = 0; at < 20; at += 1) assert.equal((await verify(`salah-${at}`)).status, 401);
    const held = await verify(office.pin);
    assert.equal(held.status, 429, 'PIN yang benar pun ditahan, supaya tebakan tidak dapat diteruskan');
    assert.match((await held.json()).error, /Tunggu 15 menit/);
    assert.equal((await verify()).status, 401, 'permintaan tanpa kode tidak dihitung sebagai tebakan');
    assert.equal((await fetch(`${office.base}/api/config`)).status, 200);
  } finally { await office.stop(); }
});

test('Notifikasi: kunci tetap, tanpa duplikat, dan tanpa membaca sumber', async (t) => {
  const app = await office(t);
  const notices = async () => (await (await app.get('/api/office/notifications')).json()).notifications;
  assert.deepEqual(await notices(), []);
  assert.equal(app.state.reads, 0);
  const briefing = await (await app.get('/api/office/briefing')).json();
  const first = await notices();
  assert.ok(first.some((notice) => notice.id === `briefing:${briefing.id}` && notice.agent === 'coordinator' && notice.link.endsWith(briefing.id)));
  for (const notice of first) {
    assert.ok(['tinggi', 'sedang', 'rendah'].includes(notice.priority) && notice.title && notice.text && notice.link && !Number.isNaN(Date.parse(notice.at)));
  }
  const reads = app.state.reads;
  // Pemeriksaan ulang tanpa perubahan bukan kejadian baru.
  await app.get('/api/office/briefing', { method: 'POST' });
  assert.ok(app.state.reads > reads);
  assert.deepEqual((await notices()).map((notice) => notice.id), first.map((notice) => notice.id));

  app.state.down = true;
  await app.get('/api/office/briefing', { method: 'POST' });
  await app.get('/api/office/briefing', { method: 'POST' });
  const failed = (await notices()).filter((notice) => notice.id.startsWith('sumber-gagal:'));
  assert.deepEqual(failed.map((notice) => notice.priority), ['tinggi']);
  const { report } = await app.ask('Buat laporan Morning Board');
  assert.equal(report.kind, 'morning-board');
  const all = await notices();
  assert.equal(all.find((notice) => notice.id === `laporan:${report.id}`).link, `ruang-koordinator/laporan/${report.id}`);
  assert.equal(new Set(all.map((notice) => notice.id)).size, all.length);
  assert.ok((await readdir(resolve(app.directory, 'reports'))).includes(`${report.id}.json`));
});

test('Halaman Koordinator: hasil terjadwal terbit sendiri, tetap sama selama isinya sama, dan dapat diunduh', async (t) => {
  const app = await office(t);
  const feed = async () => (await app.get('/api/office/feed')).json();
  assert.deepEqual((await feed()).reports, [], 'tanpa briefing belum ada hasil');
  assert.equal(app.state.reads, 0);
  await app.get('/api/office/briefing');
  const reads = app.state.reads;
  const first = await feed();
  const today = wita();
  const ids = first.reports.map((report) => report.id);
  assert.ok(ids.includes(`${today}.1`) && ids.includes(`${today}.1.revenue-yield`), ids.join());
  const sales = first.reports.find((report) => report.agent === 'revenue-yield');
  assert.deepEqual([sales.scheduled, sales.kind, sales.formats, sales.synthetic], [true, 'pick-up', ['pdf', 'html'], true]);
  assert.ok(sales.source && sales.period && sales.finding && sales.checked_at);

  // Setiap agen punya hasil atau alasan, tidak pernah kosong tanpa keterangan.
  assert.equal(first.agents.length, 8);
  for (const agent of first.agents) assert.ok(Boolean(agent.report) !== Boolean(agent.reason), JSON.stringify(agent));
  assert.match(first.agents.find(({ agent }) => agent === 'social-media').reason, /belum terhubung/);

  for (const id of ids) {
    const document = await (await app.get(`/api/office/reports/${id}`)).json();
    if (id.endsWith('.revenue-yield')) {
      const [top] = document.sections.find(({ title }) => title === 'Channels').rows;
      assert.ok(document.findings.includes(`Kanal terbesar ${top[0]}: revenue ${top[4]}, ${top[6]} dari total.`), document.findings.join(' | '));
    }
    assert.ok(document.sections.some((section) => section.chart) && document.findings.length && document.recommendations.length && document.origins.length, id);
    const pdf = await app.get(`/api/office/reports/${id}/laporan.pdf`);
    assert.equal(Buffer.from(await pdf.arrayBuffer()).subarray(0, 5).toString(), '%PDF-');
    assert.match(await (await app.get(`/api/office/reports/${id}/laporan.html`)).text(), /<\/html>/);
  }

  // Pemeriksaan ulang tanpa perubahan memajukan waktunya saja.
  await app.get('/api/office/briefing', { method: 'POST' });
  const again = (await feed()).reports.find((report) => report.agent === 'revenue-yield');
  assert.deepEqual([again.id, again.created_at], [sales.id, sales.created_at]);
  assert.ok(again.checked_at > sales.checked_at);
  assert.ok(app.state.reads > reads);
  const quiet = app.state.reads;

  // Laporan yang diminta masuk ke urutan yang sama, dan tugasnya tercatat pada agennya.
  const asked = await app.ask('Buat laporan Pick Up Canggu kemarin');
  const last = await feed();
  assert.deepEqual([last.reports[0].id, last.reports[0].scheduled], [asked.report.id, false]);
  assert.equal(last.agents.find(({ agent }) => agent === 'reporting-desk').report, asked.report.id);
  assert.deepEqual(last.agents.find(({ agent }) => agent === 'revenue-yield').task.state, 'TASK_STATE_COMPLETED');
  assert.ok(app.state.reads > quiet, 'laporan yang diminta membaca sumber');
  const settled = app.state.reads;
  await feed();
  assert.equal(app.state.reads, settled, 'halaman tidak membaca sumber');

  assert.equal((await app.get('/api/office/feed', { headers: {} })).status, 401);
  for (const id of [`${today}.9`, `${today}.1.grun-mail`, `${today}.1.social-media`]) assert.equal((await app.get(`/api/office/reports/${id}`)).status, 404, id);
});

test('Ringkasan per fungsi dan arsip berasal dari laporan tersimpan yang sama', async (t) => {
  const hotels = await mkdtemp(join(tmpdir(), 'grun-hotels-'));
  await writePrices(hotels, { night: wita(), gaps: PRICES });
  const app = await startOffice({ env: { GRUN_GOOGLE_HOTELS_SNAPSHOTS: hotels } });
  t.after(async () => { await app.stop(); await rm(hotels, { recursive: true, force: true }); });
  for (const text of ['Buat laporan Pick Up Canggu 7 hari', 'Buat laporan LinkedIn', 'Buat laporan Harga tampil semua properti hari ini', 'Buat laporan Pick Up Uluwatu kemarin']) assert.ok((await app.ask(text)).report, text);
  const feed = await (await app.get('/api/office/feed')).json();
  const of = (id) => feed.functions.find((item) => item.id === id);
  const latest = feed.reports.find(({ agent }) => agent !== 'coordinator');
  const document = async (id) => { const body = await (await app.get(`/api/office/reports/${id}`)).json(); return body.document || body; };

  const sales = of('sales-pick-up').brief;
  assert.equal(sales.chart.form, 'line');
  assert.notEqual(sales.report, latest.id, 'grafik laporan utama tidak diulang');
  const report = await document(sales.report);
  assert.ok(report.sections.some(({ chart }) => chart && JSON.stringify(chart.measures[0].series[0].shown) === JSON.stringify(sales.chart.measures[0].series[0].shown)), 'angkanya berasal dari laporannya');
  assert.equal(report.kpis.find(({ label }) => label === sales.kpi.of).value, sales.kpi.value);

  const { chart, kpi } = of('pricing-yielding').brief;
  assert.deepEqual([chart.form, chart.labels, chart.measures[0].series[0].shown], ['diverging', ['Uluwatu', 'Canggu', 'Ubud'], ['−4%', '−12%', '+3%']]);
  assert.deepEqual(kpi, { label: 'Selisih terendah, Canggu', value: '−12%', of: null });
  assert.ok(of('social-media').brief.chart);
  assert.deepEqual([of('operations').brief.entry.id, of('operations').brief.entry.synthetic], ['operations', true]);
  for (const id of ['paid-media', 'repeat-guest', 'b2b-mail']) assert.equal(of(id).brief, undefined, `${id} tanpa grafik`);

  const [{ series }] = feed.archive.chart.measures;
  assert.equal(series[0].values.reduce((sum, value) => sum + value, 0), feed.reports.length, 'setiap versi dihitung sekali');
  assert.equal(feed.archive.ids[0], 'sales-pick-up');
  // Membaca ringkasannya tidak mengubah isinya, jadi halaman tidak menggambar ulang.
  const again = await (await app.get('/api/office/feed')).json();
  assert.deepEqual([again.functions, again.archive], [feed.functions, feed.archive]);
});
