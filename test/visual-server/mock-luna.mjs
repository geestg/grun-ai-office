// Mock Luna lokal: server chat completions (OpenAI-compatible, SSE) di loopback dengan balasan tetap.
// Dipakai bawaan oleh npm run dev/start/test/e2e bila LUNA_BASE_URL tidak diisi. Tidak memanggil jaringan.
import http from 'node:http';

export const MOCK_REPLY = 'Balasan uji Sales dari mock Luna.';

export function createMockLuna({ reply = MOCK_REPLY } = {}) {
  const calls = [];
  const server = http.createServer(async (req, res) => {
    if (req.method !== 'POST' || req.url !== '/v1/chat/completions') {
      res.writeHead(404, { 'content-type': 'application/json' });
      res.end(JSON.stringify({ error: { message: 'not found' } }));
      return;
    }
    let raw = '';
    for await (const chunk of req) raw += chunk;
    let body = {};
    try { body = JSON.parse(raw); } catch { /* abaikan */ }
    calls.push({ model: body.model, messages: body.messages?.length ?? 0 });
    const system = body.messages?.[0]?.content || '';
    // Backend Rust (mode opsional E2E) meminta rencana tugas lebih dulu; jawab "reply" tanpa sub-tugas.
    const text = system.includes('MODE PERENCANAAN') ? JSON.stringify({ action: 'reply', question: '', tasks: [] }) : reply;
    res.writeHead(200, { 'content-type': 'text/event-stream', 'cache-control': 'no-cache' });
    // Dua potongan supaya klien benar-benar menggabungkan stream.
    const half = Math.ceil(text.length / 2);
    for (const part of [text.slice(0, half), text.slice(half)]) {
      res.write(`data: ${JSON.stringify({ choices: [{ delta: { content: part } }] })}\n\n`);
    }
    res.end('data: [DONE]\n\n');
  });
  return {
    server,
    calls,
    listen: () => new Promise((resolve) => server.listen(0, '127.0.0.1', () => resolve(`http://127.0.0.1:${server.address().port}/v1`))),
    close: () => new Promise((resolve) => { server.closeAllConnections?.(); server.close(() => resolve()); }),
  };
}
