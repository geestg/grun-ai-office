// Konektor VHP langsung terhadap server tiruan di loopback. Semua data di sini sintetis.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { chmod, mkdir, mkdtemp, readFile, readdir, rm, stat, writeFile } from 'node:fs/promises';
import http from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { binary, wita } from './support/office.js';

const PASSWORD = 'pa$$ "kata" #sandi';
const GUEST = 'Tamu Rahasia';
const LISTS = { rsvList: ['resDetail', 'res-detail'], inhouseGuestList: ['inhouseList', 'inhouse-list'], historyOOO: ['outputList', 'output-list'], foJournal: ['foJournal', 'fo-journal'] };

const reservation = (number, extra = {}) => ({ 'reservation-number': number, 'reservation-line-nr': 1, 'guest-name': GUEST, 'email-address': 'tamu@example.com',
  'creation-date': wita(-1), 'modified-date': '', 'arrival-date': wita(3), 'departure-date': wita(5), nights: 2, 'room-qty': 1, 'reservation-status': 1,
  complimentary: 0, 'total-revenue': 3000000, 'source-of-business': 'OTA', 'room-type': 'DLX', ...extra });
const iso = (text) => text.replace(/(\d+)\/(\d+)\/(\d+)/, '$3-$1-$2');

async function setup(t) {
  const root = await mkdtemp(join(tmpdir(), 'grun-vhp-'));
  const state = { logins: 0, reports: [], valid: new Set(), rows: { rsvList: [reservation(1), reservation(2)] }, fail: [], life: 24, reject: false, hang: false };
  const server = http.createServer(async (req, res) => {
    let text = '';
    for await (const part of req) text += part;
    const { request } = JSON.parse(text);
    const send = (response, code = 200, headers = {}) => { res.writeHead(code, headers); res.end(typeof response === 'string' ? response : JSON.stringify({ response })); };
    const path = req.url.replace('/rest/vhp/', '');
    const failure = state.fail.shift();
    if (path === 'authentication') state.logins += 1; else state.reports.push({ path, ...request });
    if (state.hang) return;
    if (failure) { send(failure.body ?? '', failure.code, failure.headers); return; }
    if (path === 'authentication') {
      if (state.reject || request.password !== PASSWORD) { send({ sessionToken: '', sessionExpiredAt: '', messageResult: `Salah untuk ${request.username} ${request.password}` }); return; }
      const token = `token-rahasia-${state.logins}`;
      state.valid.add(token);
      // Bentuk dari server VHP yang sebenarnya: tanggal di depan, dengan T dan Z.
      const [year, month, day, clock] = new Date(Date.now() + (state.life ?? 0) * 3600e3).toISOString().slice(0, 19).split(/[-T]/);
      send({ sessionToken: token, sessionExpiredAt: state.life === null ? 'Besok 2027' : `${day}-${month}-${year}T${clock}Z`, messageResult: '' });
      return;
    }
    const name = path.split('/').at(-1);
    if (!state.valid.has(request.sessionToken)) { send({ sessionOkFlag: 'false', authenticationResult: 'Session expired' }); return; }
    let rows = state.rows[name] ?? [];
    // Filter tiruan memakai tanggal pembuatan reservasi.
    if (name === 'rsvList') rows = rows.filter((row) => row['creation-date'] >= iso(request.fromDate) && row['creation-date'] <= iso(request.toDate));
    const [outer, inner] = LISTS[name];
    send({ sessionOkFlag: 'true', authenticationResult: 'Authentication Accepted', [outer]: { [inner]: rows } });
  });
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  const url = `http://127.0.0.1:${server.address().port}/rest/vhp`;
  const config = join(root, 'config');
  const data = join(root, 'data');
  await mkdir(config, { mode: 0o700 });
  const file = join(config, 'vhp.env');
  const account = (name) => `VHP_${name}_BASE_URL=${url}\nVHP_${name}_USERNAME="pengguna-${name}"\nVHP_${name}_PASSWORD=${JSON.stringify(PASSWORD)}\n`;
  await writeFile(file, account('ULUWATU'), { mode: 0o600 });
  t.after(async () => { server.closeAllConnections(); server.close(); await rm(root, { recursive: true }); });
  const start = (...args) => spawn(binary, args, { cwd: root, stdio: ['ignore', 'pipe', 'pipe'],
    env: { PATH: process.env.PATH, GRUN_HERMES_FIXTURE: '1', GRUN_VHP_ENV_FILE: file, GRUN_VHP_DATA_DIR: data, TASK_DATA_DIR: join(root, 'tasks') } });
  const run = async (...args) => {
    const child = start(...args);
    let out = '';
    for (const stream of [child.stdout, child.stderr]) stream.on('data', (part) => { out += part; });
    const [code] = await once(child, 'close');
    for (const secret of [PASSWORD, 'pengguna-', 'token-rahasia', GUEST, 'tamu@']) assert.ok(!out.includes(secret), `${args[0]} mencetak ${secret}\n${out}`);
    return { code, out };
  };
  const day = async (date, endpoint = 'rsvList', name = 'uluwatu') => {
    const stored = JSON.parse(await readFile(join(data, name, endpoint, `${date}.json`), 'utf8'));
    return { ...stored, figures: Object.values(stored.figures)[0] };
  };
  return { root, state, server, file, config, data, account, start, run, day };
}

test('sesi dipakai ulang antarproses, diperbarui saat ditolak, dan terpisah per akun', async (t) => {
  const { state, file, config, account, run } = await setup(t);
  assert.match((await run('--vhp-check', 'uluwatu')).out, /autentikasi berhasil. Sesi dari login .+ paling lambat/);
  await run('--vhp-check', 'uluwatu');
  assert.equal(state.logins, 1);
  assert.equal((await stat(join(config, 'vhp-session-uluwatu.json'))).mode & 0o777, 0o600);
  // Server melupakan sesinya sebelum waktunya: satu login baru, laporan tetap terbaca.
  state.valid.clear();
  assert.equal((await run('--vhp-probe', 'uluwatu', 'rsvList', wita(-1))).code, 0);
  assert.deepEqual([state.logins, state.reports.length], [2, 2]);
  await writeFile(file, account('ULUWATU') + account('COLLECTIVE'), { mode: 0o600 });
  await run('--vhp-check', 'collective');
  assert.equal(state.logins, 3, 'akun lain punya sesinya sendiri');
  await run('--vhp-check', 'uluwatu');
  assert.equal(state.logins, 3);
  // Sesi yang waktunya sudah lewat menurut VHP tidak dicoba lagi.
  state.life = -1;
  state.valid.clear();
  await run('--vhp-probe', 'uluwatu', 'rsvList', wita(-1));
  await run('--vhp-check', 'uluwatu');
  assert.equal(state.logins, 5);
  // Tanpa waktu yang terbaca, sesi tetap disimpan dan dipakai sampai server menolaknya. Bentuk responsnya tampil tanpa isinya.
  state.life = null;
  await writeFile(file, account('ULUWATU'), { mode: 0o600 });
  assert.match((await run('--vhp-check', 'uluwatu')).out, /pola "aaaaa 9999"[^]*sessionToken: teks \d+ karakter[^]*dipakai sampai server menolaknya/);
  await run('--vhp-check', 'uluwatu');
  await run('--vhp-probe', 'uluwatu', 'rsvList', wita(-1));
  assert.equal(state.logins, 6);
});

test('login yang ditolak tidak diulang dan alasannya tidak membawa kredensial', async (t) => {
  const { state, run, file } = await setup(t);
  state.reject = true;
  const { code, out } = await run('--vhp-check', 'uluwatu');
  assert.ok(code !== 0 && /ditolak: Salah untuk ••• •••/.test(out), out);
  assert.equal(state.logins, 1);
  assert.match((await run('--vhp-check', 'collective')).out, /belum diisi/);
  await chmod(file, 0o644);
  assert.match((await run('--vhp-check', 'uluwatu')).out, /0600/);
  assert.equal(state.logins, 1);
});

test('gangguan sementara dicoba lagi sampai batasnya, dan jeda dari server dihormati', async (t) => {
  const { state, server, run } = await setup(t);
  await run('--vhp-check', 'uluwatu');
  const probe = () => run('--vhp-probe', 'uluwatu', 'rsvList', wita(-1));
  state.fail = [{ code: 503 }, { code: 429 }];
  assert.equal((await probe()).code, 0);
  assert.equal(state.reports.length, 3);
  state.fail = [{ code: 500 }, { code: 500 }, { code: 500 }, { code: 500 }];
  assert.match((await probe()).out, /HTTP 500/);
  assert.equal(state.reports.length, 6, 'tiga percobaan');
  for (const [failure, message] of [
    [{ code: 429, headers: { 'retry-after': '3600' } }, /meminta jeda 3600 detik/],
    [{ code: 302, headers: { location: 'http://127.0.0.1:1/' } }, /HTTP 302/],
    [{ code: 200, body: `<html>${GUEST}` }, /bukan JSON/],
    [{ code: 200, body: '{}' }, /tanpa bagian response/],
    [{ code: 200, body: '{"response":{"sessionOkFlag":"true"}}' }, /daftar barisnya tidak ditemukan/],
  ]) {
    state.fail = [failure];
    const before = state.reports.length;
    const { code, out } = await probe();
    assert.ok(code !== 0 && message.test(out), out);
    assert.equal(state.reports.length, before + 1, 'tidak diulang');
  }
  server.closeAllConnections();
  server.close();
  assert.match((await probe()).out, /tidak terjangkau/);
  // Satu login dan 14 laporan; tiga percobaan terakhir tetap tercatat walau server mati.
  assert.match((await run('--vhp-status')).out, /15 request hari ini/);
});

test('hanya endpoint laporan yang diizinkan yang dapat dipanggil', async (t) => {
  const { state, run } = await setup(t);
  for (const name of ['rsvListVoucher', 'outletBillTransaction', 'generalLedger']) {
    assert.match((await run('--vhp-probe', 'uluwatu', name, wita(-1))).out, /tidak diaktifkan/);
  }
  assert.match((await run('--vhp-probe', 'uluwatu', 'rsvList', wita(-9), wita(-1))).out, /paling panjang 3 hari/);
  assert.match((await run('--vhp-pull', 'uluwatu', 'rsvList', wita(-1))).out, /belum diuji/);
  assert.deepEqual([state.logins, state.reports.length], [0, 0]);
});

test('pilot menyimpan agregat tanpa data tamu, dan versi naik hanya bila angkanya berubah', async (t) => {
  const { state, run, day, data } = await setup(t);
  state.rows.rsvList = [reservation(1), reservation(1), reservation(2, { 'reservation-status': 9 }), reservation(3, { 'source-of-business': 'Website' })];
  const { out } = await run('--vhp-probe', 'uluwatu', 'rsvList', wita(-1));
  assert.match(out, /Dasar filter terbukti: tanggal pembuatan reservasi/);
  assert.match(out, /Kolom identitas properti: tidak ada/);
  assert.deepEqual([state.reports[0].fromDate, state.reports[0].toDate].map(iso), [wita(-1), wita(-1)]);
  const first = await day(wita(-1));
  assert.deepEqual([first.version, first.figures.totals, first.figures.duplicates, first.complete, first.synthetic], [1, [2, 4, 6000000], 1, true, true]);
  for (const name of await readdir(data, { recursive: true })) {
    const text = await readFile(join(data, name), 'utf8').catch(() => '');
    for (const secret of [GUEST, 'tamu@', 'token-rahasia', 'sandi']) assert.ok(!text.includes(secret), `${name} memuat ${secret}`);
  }
  assert.match((await run('--vhp-pull', 'uluwatu', 'rsvList', wita(-1))).out, /v1 \(tidak berubah\)/);
  const again = await day(wita(-1));
  assert.equal(again.loaded_at, first.loaded_at);
  assert.notEqual(again.checked_at, first.checked_at);
  state.rows.rsvList[3]['reservation-status'] = 9;
  await run('--vhp-pull', 'uluwatu', 'rsvList', wita(-1));
  const changed = await day(wita(-1));
  assert.deepEqual([changed.version, changed.figures.totals], [2, [1, 2, 3000000]], 'pembatalan terbaca pada tarikan ulang');
  // Respons kosong atau kolom rusak tidak mengganti angka yang sah.
  for (const rows of [[], [reservation(1, { nights: 'dua' })], [reservation(1), reservation(1, { nights: 3 })]]) {
    state.rows.rsvList = rows;
    assert.notEqual((await run('--vhp-pull', 'uluwatu', 'rsvList', wita(-1))).code, 0);
    const kept = await day(wita(-1));
    assert.deepEqual([kept.version, kept.figures, typeof kept.failed_at], [2, changed.figures, 'string']);
  }
  // Simpanan yang rusak dilaporkan, bukan ditimpa seolah baru.
  state.rows.rsvList = [reservation(1)];
  const path = join(data, 'uluwatu/rsvList', `${wita(-1)}.json`);
  await writeFile(path, '{');
  assert.match((await run('--vhp-pull', 'uluwatu', 'rsvList', wita(-1))).out, /rusak. Tidak ditimpa/);
  assert.equal(await readFile(path, 'utf8'), '{');
});

test('pilot tetap menampilkan kolom bila angkanya tidak dapat dihitung', async (t) => {
  const { state, run, data } = await setup(t);
  state.rows.rsvList = [reservation(1, { 'creation-date': wita(-1), nights: 'dua' })];
  const { code, out } = await run('--vhp-probe', 'uluwatu', 'rsvList', wita(-1));
  assert.ok(code === 0 && /nights: teks, terisi 1\/1/.test(out) && /belum dapat dihitung: Kolom nights/.test(out), out);
  assert.deepEqual(await readdir(join(data, 'uluwatu')).then((names) => names.includes('rsvList')), false);
  assert.match((await run('--vhp-pull', 'uluwatu', 'rsvList', wita(-1))).out, /belum terbukti/);
});

test('penjadwal hanya menarik yang lolos pilot, melanjutkan setelah terputus, dan tidak berjalan ganda', async (t) => {
  const { state, start, run, day, file, account } = await setup(t);
  assert.match((await run('--vhp-sync')).out, /uluwatu: belum ada endpoint yang lolos pilot[^]*collective: kredensial belum lengkap/);
  assert.deepEqual([state.logins, state.reports.length], [0, 0]);
  const guest = { 'inhouse-date': wita(-1), 'room-number': '101', 'room-type': 'DLX', lodging: '1,500,000.00', compliment: '0', 'last-name': GUEST };
  state.rows.inhouseGuestList = [guest];
  state.rows.historyOOO = [{ 'rec-type': 'ACTIVE', roomno: '102', ind: 1, 'from-date': wita(-1), 'to-date': wita(1), reason: 'AC' },
    { 'rec-type': 'HISTORY', roomno: '103', ind: 0, 'from-date': wita(-9), 'to-date': wita(9), reason: 'AC' }];
  await run('--vhp-probe', 'uluwatu', 'rsvList', wita(-1));
  await run('--vhp-probe', 'uluwatu', 'inhouseGuestList', wita(-1));
  assert.match((await run('--vhp-probe', 'uluwatu', 'historyOOO', wita(-1))).out, /malam yang sudah lewat tidak dapat dihitung/);
  await run('--vhp-probe', 'uluwatu', 'historyOOO', wita(0));
  assert.deepEqual([(await day(wita(-1), 'inhouseGuestList')).figures.lodging, (await day(wita(0), 'historyOOO')).figures.rooms], [1500000, 1]);

  // Server menggantung di tengah penarikan, lalu prosesnya mati paksa.
  state.reports.length = 0;
  state.hang = true;
  const stuck = start('--vhp-sync');
  while (!state.reports.length) await new Promise((done) => setTimeout(done, 20));
  assert.match((await run('--vhp-sync')).out, /sedang berjalan/);
  assert.equal(state.reports.length, 1, 'proses kedua tidak mengirim request');
  stuck.kill('SIGKILL');
  await once(stuck, 'close');
  state.hang = false;

  // Satu endpoint gagal, yang lain tetap selesai. Putaran berikutnya hanya mengulang yang belum.
  state.reports.length = 0;
  state.fail = [{ code: 404 }];
  assert.notEqual((await run('--vhp-sync')).code, 0);
  assert.deepEqual(state.reports.map(({ path }) => path.split('/').at(-1)), ['rsvList'], 'in-house kemarin dan OOO hari ini baru saja diperiksa');
  assert.equal(typeof (await day(wita(-1))).failed_at, 'string');
  state.reports.length = 0;
  assert.equal((await run('--vhp-sync')).code, 0);
  assert.equal(state.reports.length, 1);
  assert.deepEqual([iso(state.reports[0].fromDate), iso(state.reports[0].toDate)], [wita(-6), wita(0)], 'sepekan terakhir dibaca ulang dalam satu request');
  assert.deepEqual([(await day(wita(-1))).failed_at, (await day(wita(0))).complete], [null, false]);
  assert.match((await run('--vhp-sync')).out, /semua tanggal baru saja diperiksa/);
  assert.equal(state.reports.length, 1);
  await writeFile(file, account('ULUWATU') + account('COLLECTIVE'), { mode: 0o600 });
  assert.match((await run('--vhp-status')).out, /collective: kredensial terisi/);
});

test('jadwal tidak mengirim request sebelum G2 dan G3 tercatat, lalu meluas per tahap', async (t) => {
  const { state, run, file, account, config, data } = await setup(t);
  await writeFile(file, account('ULUWATU') + account('COLLECTIVE'), { mode: 0o600 });
  state.rows.rsvList.push(reservation(3, { 'creation-date': wita(-5) }));
  for (const name of ['uluwatu', 'collective']) await run('--vhp-probe', name, 'rsvList', wita(-5));
  const calls = () => [state.logins, state.reports.length];
  const before = calls();
  const permit = (value) => writeFile(join(config, 'vhp-izin.json'), typeof value === 'string' ? value : JSON.stringify(value), { mode: 0o600 });
  const plan = async () => JSON.parse(await readFile(join(data, 'rencana.json'), 'utf8'));
  const G2 = { tanggal: wita(-1), rujukan: 'Balasan penyedia', request_per_hari: 6 };
  const G3 = { tanggal: wita(-1), rujukan: 'Balasan Revenue' };

  // Tanpa keputusan, tanpa salah satunya, dengan berkas rusak, atau dengan --vhp-plan: tidak ada login maupun request.
  assert.match((await run('--vhp-schedule')).out, /Dry-run: tidak ada login atau request. Menunggu G2[^.]+ dan G3/);
  await permit({ G2 });
  assert.match((await run('--vhp-schedule')).out, /Menunggu G3: penerimaan rekonsiliasi/);
  await permit('{"G2": ');
  const broken = await run('--vhp-schedule');
  assert.equal(broken.code, 1);
  assert.match(broken.out, /vhp-izin.json rusak/);
  await permit({ G2, G3 });
  assert.match((await run('--vhp-plan')).out, /Dry-run/);
  assert.deepEqual(calls(), before);
  assert.deepEqual([(await plan()).mode, (await plan()).akun.uluwatu.rencana.map(({ mulai, akhir }) => [mulai, akhir])], ['dry-run', [[wita(-6), wita(0)]]], 'hari yang terlewat ikut dalam satu request');

  // Tahap 1 hanya Uluwatu. Putaran kedua tidak meminta tanggal yang baru dibaca.
  const first = await run('--vhp-schedule');
  assert.equal(first.code, 0, first.out);
  assert.match(first.out, /Rekonsiliasi Uluwatu 14 hari: 0 cocok, 0 berbeda, 14 belum punya pembanding/);
  assert.deepEqual(calls(), [before[0], before[1] + 1], 'sesi lama dipakai ulang');
  assert.equal(state.reports.at(-1).username, 'pengguna-ULUWATU');
  await run('--vhp-schedule');
  assert.equal(state.reports.length, before[1] + 1);
  await permit({ G2, G3, tahap: 2 });
  await run('--vhp-schedule');
  assert.deepEqual([state.reports.length, state.reports.at(-1).username], [before[1] + 2, 'pengguna-COLLECTIVE']);
  assert.equal((await plan()).mode, 'aktif');

  // Batas dari penyedia berlaku, dan setiap request tercatat tanpa kredensial atau data tamu.
  await permit({ G2: { ...G2, request_per_hari: 1 }, G3, tahap: 1 });
  await rm(join(data, 'uluwatu', 'rsvList', `${wita(0)}.json`));
  const limited = await run('--vhp-schedule');
  assert.equal(limited.code, 1);
  assert.match(limited.out, /Batas 1 request per hari/);
  const audit = (await readFile(join(data, 'audit.jsonl'), 'utf8')).trim();
  for (const secret of [PASSWORD, 'pengguna-', 'token-rahasia', GUEST, 'tamu@', '3000000']) assert.ok(!audit.includes(secret), secret);
  const lines = audit.split('\n').map((line) => JSON.parse(line));
  assert.equal(lines.filter(({ peristiwa }) => peristiwa === 'request').length, state.logins + state.reports.length);
  assert.ok(lines.some(({ peristiwa, hasil, ms }) => peristiwa === 'request' && hasil === 'dijawab' && ms >= 0));
  assert.equal((await stat(join(data, 'audit.jsonl'))).mode & 0o777, 0o600);
});

test('rekonsiliasi membandingkan tanpa menjumlahkan dan tidak mengganti sumber', async (t) => {
  const { root, run } = await setup(t);
  await run('--vhp-probe', 'uluwatu', 'rsvList', wita(-1));
  const folder = join(root, 'tasks/snapshots/pick-up/uluwatu');
  await mkdir(folder, { recursive: true });
  const at = `${wita(-1)}T18:57:00+08:00`;
  const save = (nights, synthetic = true) => writeFile(join(folder, `${wita(-1)}.json`), JSON.stringify({ report: 'pick-up', property: 'GRÜN Uluwatu', business_date: wita(-1),
    version: 1, loaded_at: at, checked_at: at, failed_at: null, synthetic, loads: [],
    days: { [wita(-1)]: { metrics: [2, nights, 6000000], loaded: at, complete: true, channels: [['OTA', [2, nights, 6000000]]], channels_failed: false } } }));
  await save(4);
  assert.match((await run('--vhp-reconcile', wita(-1))).out, /SINTETIS[^]*cocok untuk tanggal ini. Sumber resmi tetap Supabase/);
  await save(5);
  assert.match((await run('--vhp-reconcile', wita(-1))).out, /Room nights: VHP 4, Supabase 5, selisih -1[^]*BERBEDA/);
  await save(4, false);
  assert.match((await run('--vhp-reconcile', wita(-1))).out, /tidak dibandingkan/);
});

test('input kredensial tidak tampil di layar dan tersimpan privat', { skip: process.platform === 'win32' }, async (t) => {
  const home = await mkdtemp(join(tmpdir(), 'grun-vhp-home-'));
  t.after(() => rm(home, { recursive: true }));
  const script = fileURLToPath(new URL('../scripts/vhp.py', import.meta.url));
  // Terminal semu: jawaban dikirim setelah tiap pertanyaan muncul.
  const driver = `
import os, pty, sys, json
answers = json.loads(sys.argv[2]); seen = b""; asked = 0
pid, fd = pty.fork()
if pid == 0: os.execvp("python3", ["python3", "-B", sys.argv[1], "--isi", "uluwatu"])
while True:
    try: part = os.read(fd, 4096)
    except OSError: break
    if not part: break
    seen += part
    if asked < len(answers) and seen.count(b": ") > asked:
        os.write(fd, answers[asked].encode() + b"\\n"); asked += 1
sys.stdout.buffer.write(seen); sys.exit(os.waitstatus_to_exitcode(os.waitpid(pid, 0)[1]))`;
  const fill = async (answers) => {
    const child = spawn('python3', ['-c', driver, script, JSON.stringify(answers)], { env: { PATH: process.env.PATH, HOME: home }, stdio: ['ignore', 'pipe', 'inherit'] });
    let out = '';
    child.stdout.on('data', (part) => { out += part; });
    const [code] = await once(child, 'close');
    return { code, out };
  };
  const url = 'https://contoh.vhp-node1.com:8443/Uji/rest/vhp';
  const { code, out } = await fill([url, 'nama-akun', PASSWORD]);
  assert.equal(code, 0, out);
  assert.ok(!out.includes('nama-akun') && !out.includes('sandi'), out);
  const path = join(home, '.config/grun-ai-office/vhp.env');
  assert.equal((await stat(path)).mode & 0o777, 0o600);
  assert.equal((await stat(join(path, '..'))).mode & 0o777, 0o700);
  const saved = await readFile(path, 'utf8');
  assert.ok(saved.includes(`VHP_ULUWATU_PASSWORD=${JSON.stringify(PASSWORD)}`));
  assert.notEqual((await fill(['http://contoh.example.com/rest/vhp'])).code, 0);
  assert.equal(await readFile(path, 'utf8'), saved);
  // Enter mempertahankan nilai lama.
  assert.equal((await fill(['', '', ''])).code, 0);
  assert.equal(await readFile(path, 'utf8'), saved);
});
