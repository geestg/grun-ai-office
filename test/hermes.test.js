import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { setTimeout } from 'node:timers/promises';

async function startRust(t, extraEnv = {}) {
  const reserve = http.createServer();
  await new Promise((resolve) => reserve.listen(0, '127.0.0.1', resolve));
  const { port } = reserve.address();
  await new Promise((resolve) => reserve.close(resolve));
  const tasks = await mkdtemp(path.join(os.tmpdir(), 'grun-hermes-test-'));
  const salesToken = 'sales-fixture-' + 's'.repeat(32);
  const opsToken = 'operations-fixture-' + 'o'.repeat(32);
  const base = `http://127.0.0.1:${port}`;
  const osSuffix = process.platform === 'win32' ? '.exe' : '';
  const target = process.env.CARGO_TARGET_DIR ?? 'backend/target';
  const server = spawn(path.resolve(target, 'debug', `grun-ai-office${osSuffix}`), {
    env: {
      ...process.env,
      PORT: String(port),
      TASK_DATA_DIR: tasks,
      GRUN_HERMES_FIXTURE: '1',
      GRUN_HERMES_SALES_TOKEN: salesToken,
      GRUN_HERMES_OPERATIONS_TOKEN: opsToken,
      ...extraEnv,
    },
    stdio: 'ignore',
  });
  t.after(async () => {
    if (server.exitCode === null && server.signalCode === null) {
      const closed = new Promise((resolve) => server.once('close', resolve));
      server.kill();
      await closed;
    }
    await rm(tasks, { recursive: true, force: true });
  });
  let started = false;
  for (let i = 0; i < 80 && !started; i++) {
    started = await fetch(`${base}/api/config`).then((r) => r.ok, () => false);
    if (!started) await setTimeout(50);
  }
  assert.ok(started, 'Rust started');
  return { base, salesToken, opsToken };
}

test('Hermes MCP reads its Rust room fixture and the other room gets HTTP 401', async (t) => {
  const { base, salesToken, opsToken } = await startRust(t);
  const reportPath = (room) => `${base}/api/hermes/rooms/${room}/report`;
  for (const [room, token, otherToken, expected] of [
    ['sales-marketing', salesToken, opsToken, 'Tayangan organik demo'],
    ['operations-performance', opsToken, salesToken, 'Morning Board demo'],
  ]) {
    const forbidden = await fetch(reportPath(room), { headers: { Authorization: `Bearer ${otherToken}` } });
    assert.equal(forbidden.status, 401);
    const noToken = await fetch(reportPath(room));
    assert.equal(noToken.status, 401);
    const write = await fetch(reportPath(room), { method: 'POST', headers: { Authorization: `Bearer ${token}` } });
    assert.equal(write.status, 405);
    const rpc = await new Promise((resolve, reject) => {
      const python = spawn(process.env.PYTHON ?? 'python3', ['hermes/report_mcp.py'], {
        env: { ...process.env, GRUN_HERMES_ROOM: room, GRUN_HERMES_ROOM_TOKEN: token, GRUN_HERMES_RUST_URL: base },
      });
      let stdout = '';
      python.stdout.on('data', (chunk) => { stdout += chunk; });
      python.once('error', reject);
      python.once('close', (code) => code === 0 ? resolve(stdout) : reject(new Error(`MCP exited ${code}`)));
      python.stdin.end(JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name: 'read_room_report' } }) + '\n');
    });
    const payload = JSON.parse(JSON.parse(rpc).result.content[0].text);
    assert.equal(payload.room, room);
    assert.match(JSON.stringify(payload), new RegExp(expected));
    if (room === 'sales-marketing') {
      const check = spawnSync(process.env.PYTHON ?? 'python3', ['-B', 'test/hermes_report_evidence.py'], {
        input: JSON.stringify(payload),
        encoding: 'utf8',
      });
      assert.equal(check.status, 0, check.stderr || check.error?.message);
    }
  }
});

test('Operations reads the fixture file named by the env and fails closed on a bad one', async (t) => {
  const dir = await mkdtemp(path.join(os.tmpdir(), 'grun-ops-fixture-'));
  t.after(() => rm(dir, { recursive: true, force: true }));
  const put = async (name, body) => {
    const file = path.join(dir, name);
    await writeFile(file, typeof body === 'string' ? body : JSON.stringify(body));
    return file;
  };
  const good = await put('good.json', { room: 'operations-performance', synthetic: true, fixture_id: 'OPS-TEST-FILE' });
  const read = async (extraEnv) => {
    const { base, salesToken, opsToken } = await startRust(t, extraEnv);
    const get = (room, token) => fetch(`${base}/api/hermes/rooms/${room}/report`, { headers: { Authorization: `Bearer ${token}` } });
    return { ops: await get('operations-performance', opsToken), sales: await get('sales-marketing', salesToken), cross: await get('operations-performance', salesToken) };
  };
  const withFile = (file) => read({ GRUN_HERMES_OPERATIONS_FIXTURE_FILE: file });

  // Without the env: the bundled fixtures for both rooms, as before.
  const plain = await read();
  assert.equal(plain.ops.status, 200);
  const bundledOps = await plain.ops.json();
  assert.match(JSON.stringify(bundledOps), /Morning Board demo/);
  const bundledSales = await plain.sales.json();
  assert.match(JSON.stringify(bundledSales), /Tayangan organik demo/);

  // A valid synthetic Operations file is served; the Sales response is unchanged.
  const ok = await withFile(good);
  assert.equal(ok.ops.status, 200);
  assert.equal((await ok.ops.json()).fixture_id, 'OPS-TEST-FILE');
  assert.equal(ok.cross.status, 401);
  assert.equal(ok.sales.status, 200);
  assert.deepEqual(await ok.sales.json(), bundledSales);

  // Fail closed: wrong room, synthetic false, and a file over 32 KiB all return 503.
  const bad = {
    'wrong room': await put('wrong-room.json', { room: 'sales-marketing', synthetic: true }),
    'synthetic false': await put('not-synthetic.json', { room: 'operations-performance', synthetic: false }),
    'over 32 KiB': await put('too-big.json', JSON.stringify({ room: 'operations-performance', synthetic: true, pad: 'x'.repeat(32 * 1024) })),
  };
  for (const [label, file] of Object.entries(bad)) {
    const res = await withFile(file);
    assert.equal(res.ops.status, 503, label);
    assert.equal(res.sales.status, 200, `${label}: Sales still served`);
    assert.deepEqual(await res.sales.json(), bundledSales, `${label}: Sales unchanged`);
  }

  // Outside fixture mode the file is ignored and the bundled Operations fixture is used.
  const off = await read({ GRUN_HERMES_FIXTURE: '0', GRUN_HERMES_OPERATIONS_FIXTURE_FILE: bad['wrong room'] });
  assert.equal(off.ops.status, 200);
  assert.deepEqual(await off.ops.json(), bundledOps);
});
