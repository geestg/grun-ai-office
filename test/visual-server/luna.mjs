// Klien Luna: API chat completions yang kompatibel dengan OpenAI, dengan streaming SSE.
// baseUrl dari env LUNA_BASE_URL (mis. https://api.example.com/v1). Kunci hanya dari env LUNA_API_KEY.
// HTTP tanpa TLS hanya diizinkan ke loopback (mock lokal); alamat lain wajib HTTPS.

export function checkBaseUrl(input) {
  let url;
  try {
    url = new URL(input);
  } catch {
    throw new Error('LUNA_BASE_URL tidak valid.');
  }
  const loopback = ['127.0.0.1', '[::1]', 'localhost'].includes(url.hostname);
  if (url.username || url.password || url.search || url.hash) throw new Error('LUNA_BASE_URL tidak boleh berisi kredensial, query, atau fragmen.');
  if (url.protocol === 'http:' && !loopback) throw new Error('LUNA_BASE_URL tanpa HTTPS hanya untuk loopback.');
  if (!['http:', 'https:'].includes(url.protocol)) throw new Error('LUNA_BASE_URL harus HTTP(S).');
  return { url: url.href.replace(/\/$/, ''), loopback };
}

/**
 * @param {object} o
 * @param {string} o.baseUrl
 * @param {string} [o.apiKey]
 * @param {string} [o.model]
 * @param {number} [o.maxTokens]
 */
export function createLuna({ baseUrl, apiKey = '', model = 'gpt-6-luna', maxTokens = 1500 }) {
  const { url, loopback } = checkBaseUrl(baseUrl);
  const key = apiKey.trim();
  return {
    // Seperti backend Rust: dianggap terkonfigurasi bila ada kunci, atau bila memakai mock loopback.
    configured: Boolean(key) || loopback,
    endpoint: `${url}/chat/completions`,
    async complete({ system, messages, signal, onDelta = () => {} }) {
      if (!this.configured) throw new Error('GPT-6 Luna belum dikonfigurasi: isi LUNA_API_KEY.');
      const response = await fetch(`${url}/chat/completions`, {
        method: 'POST',
        signal,
        headers: { 'content-type': 'application/json', ...(key ? { authorization: `Bearer ${key}` } : {}) },
        body: JSON.stringify({ model, stream: true, store: false, max_tokens: maxTokens, messages: [{ role: 'system', content: system }, ...messages] }),
      }).catch((error) => {
        if (signal?.aborted) throw error;
        throw new Error('Luna tidak dapat dihubungi.');
      });
      if (!response.ok) throw new Error(`Luna menolak permintaan (HTTP ${response.status}).`);
      const decoder = new TextDecoder();
      let buffer = '';
      let full = '';
      for await (const chunk of response.body) {
        buffer += decoder.decode(chunk, { stream: true });
        let idx;
        while ((idx = buffer.indexOf('\n')) >= 0) {
          const line = buffer.slice(0, idx).trim();
          buffer = buffer.slice(idx + 1);
          if (!line.startsWith('data:')) continue;
          const data = line.slice(5).trim();
          if (data === '[DONE]') return full;
          let event;
          try { event = JSON.parse(data); } catch { continue; }
          const text = event.choices?.[0]?.delta?.content;
          if (typeof text === 'string' && text) {
            full += text;
            onDelta(text);
          }
        }
      }
      return full;
    },
  };
}
