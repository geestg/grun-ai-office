// Riwayat percakapan Koordinator di browser ini. Percakapan aktif tetap berada di riwayat chat biasa,
// jadi panel kecil dan halaman Koordinator selalu menampilkan pesan yang sama.
const KEY = 'grun-ai-office.conversations.v1';
const LIMIT = 30;

export const titleOf = (messages) => {
  const first = messages.find((m) => m.role === 'user')?.content.replace(/\s+/g, ' ').trim() || '';
  return first.length > 64 ? `${first.slice(0, 63).trimEnd()}…` : first;
};

export function createArchive(storage = globalThis.localStorage) {
  const read = () => {
    try {
      const list = JSON.parse(storage.getItem(KEY) || '[]');
      return Array.isArray(list) ? list.filter((item) => item?.id && Array.isArray(item.messages)) : [];
    } catch { return []; }
  };
  // Ruang simpan browser terbatas: yang terlama dilepas lebih dulu, bukan yang baru disimpan.
  const write = (list) => {
    for (let kept = list.slice(0, LIMIT); ; kept = kept.slice(0, -1)) {
      try { storage.setItem(KEY, JSON.stringify(kept)); return kept.length === Math.min(list.length, LIMIT); } catch { if (!kept.length) return false; }
    }
  };
  return {
    key: KEY,
    list: read,
    // Percakapan tanpa pesan manajer hanya berisi briefing, yang tetap ada di Morning Board.
    save(messages, taskId) {
      const title = titleOf(messages);
      if (!title) return null;
      const item = { id: crypto.randomUUID(), title, at: new Date().toISOString(), messages, ...(taskId && { taskId }) };
      write([item, ...read()]);
      return item.id;
    },
    take(id) {
      const list = read();
      const found = list.find((item) => item.id === id);
      if (found) write(list.filter((item) => item !== found));
      return found || null;
    },
    remove(id) { write(read().filter((item) => item.id !== id)); },
  };
}
