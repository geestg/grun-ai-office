import { agentById } from '../shared/roster.js';
import { el, office } from './reports.js';
import { icon } from './icons.js';
import { createMorph } from './motion.js';

// Notification center. Backend memberi kunci tetap untuk setiap kejadian; browser hanya mencatat
// kunci mana yang sudah dibaca dan mana yang sudah pernah muncul sebagai popup.
const KEY = 'grun-ai-office.notices.v1';
const POLL_MS = 120_000;
const LIMIT_MS = 20_000; // satu pemeriksaan yang macet tidak menahan pemeriksaan berikutnya
const POPUPS = 2;
const RANK = { tinggi: 0, sedang: 1, rendah: 2 };
const $ = (id) => document.getElementById(id);

export function createSeen(storage = globalThis.localStorage) {
  const read = () => {
    try {
      const { read = [], popped = [] } = JSON.parse(storage.getItem(KEY) || '{}');
      return { read, popped };
    } catch { return { read: [], popped: [] }; }
  };
  const add = (field, ids) => {
    const state = read();
    state[field] = [...new Set([...state[field], ...ids])].slice(-400);
    try { storage.setItem(KEY, JSON.stringify(state)); } catch { /* status baca hanya bertahan di tab ini */ }
  };
  return { read, add };
}

// Yang layak muncul sebagai popup: belum dibaca, belum pernah muncul, paling penting dulu. Briefing sudah
// diantar balon Koordinator, jadi hanya masuk daftar.
export function toPop(notices, { read, popped }) {
  const known = new Set([...read, ...popped]);
  return notices.filter((notice) => !known.has(notice.id) && !notice.id.startsWith('briefing:')).sort((a, b) => RANK[a.priority] - RANK[b.priority]);
}

const when = (iso) => {
  const time = new Date(iso);
  const day = (value) => value.toLocaleDateString('id-ID', { timeZone: 'Asia/Makassar', day: 'numeric', month: 'short' });
  const clock = time.toLocaleTimeString('id-ID', { timeZone: 'Asia/Makassar', hour: '2-digit', minute: '2-digit' });
  return `${day(time) === day(new Date()) ? 'Hari ini' : day(time)} ${clock} WITA`;
};

export function createNotifications({ isReady, onOpen, onNeedCode }) {
  const seen = createSeen();
  const button = $('notice-button');
  const menu = createMorph($('notice-menu'));
  const toasts = $('toasts');
  let notices = [];
  let trouble = '';

  function open(notice) {
    seen.add('read', [notice.id]);
    show(false);
    toasts.querySelector(`[data-id="${CSS.escape(notice.id)}"]`)?.remove();
    draw();
    onOpen(notice.link);
  }
  function item(notice, unread) {
    const node = el('button', { type: 'button', className: 'notice' },
      el('span', { className: 'notice-meta' }, el('b', { className: `priority ${notice.priority}`, textContent: `Prioritas ${notice.priority}` }), ` ${when(notice.at)}`),
      el('strong', { textContent: notice.title }), el('span', { textContent: notice.text }),
      el('small', { textContent: `${agentById(notice.agent)?.name || 'Koordinator'} · ${unread ? 'Belum dibaca' : 'Sudah dibaca'}` }));
    node.dataset.id = notice.id;
    node.dataset.unread = String(unread);
    node.addEventListener('click', () => open(notice));
    return node;
  }
  function draw() {
    const read = new Set(seen.read().read);
    const unread = notices.filter((notice) => !read.has(notice.id)).length;
    $('notice-count').hidden = !unread;
    $('notice-count').textContent = unread > 9 ? '9+' : unread;
    button.setAttribute('aria-label', unread ? `Notifikasi, ${unread} belum dibaca` : 'Notifikasi');
    $('notice-read').hidden = !unread;
    $('notice-status').textContent = trouble || (notices.length ? '' : 'Belum ada notifikasi.');
    $('notice-list').replaceChildren(...notices.map((notice) => item(notice, !read.has(notice.id))));
  }
  function show(open) {
    if (open === menu.shown) return;
    button.setAttribute('aria-expanded', String(open));
    if (!open) { menu.close(button); return; }
    toasts.replaceChildren();
    draw();
    menu.open(button);
  }
  function pop() {
    const fresh = toPop(notices, seen.read());
    if (!fresh.length) return;
    // Semua ditandai sekaligus: sisanya ada di daftar, bukan antre sebagai popup berikutnya.
    seen.add('popped', fresh.map((notice) => notice.id));
    if (menu.shown) return;
    for (const notice of fresh.slice(0, POPUPS).reverse()) {
      const close = el('button', { type: 'button', className: 'icon-btn', innerHTML: icon('close'), ariaLabel: 'Tutup notifikasi' });
      const toast = el('div', { className: 'toast' }, item(notice, true), close);
      toast.dataset.id = notice.id;
      close.addEventListener('click', () => toast.remove());
      toasts.prepend(toast);
      // Di kantor prioritas tinggi menunggu manajer. Di dashboard temuannya sudah tampil, jadi semuanya sebentar.
      if (notice.priority !== 'tinggi' || document.body.dataset.panel === 'page') setTimeout(() => { if (!toast.matches(':hover, :focus-within')) toast.remove(); }, 12_000);
    }
    while (toasts.children.length > POPUPS) toasts.lastChild.remove();
  }

  let running = null;
  function load() {
    if (!isReady()) return Promise.resolve();
    running ??= office('notifications', 'json', AbortSignal.timeout(LIMIT_MS)).then((found) => {
      notices = found.notifications;
      trouble = '';
      draw();
      pop();
    }).catch((error) => {
      if (error.code === 401) { onNeedCode(); return; }
      // Kantor tanpa PIN atau backend lama tidak menyediakan notifikasi.
      trouble = [404, 503].includes(error.code) ? '' : 'Notifikasi belum dapat dimuat.';
      draw();
    }).finally(() => { running = null; });
    return running;
  }
  button.addEventListener('click', () => { show(!menu.shown); if (menu.shown) load(); });
  $('notice-read').addEventListener('click', () => { seen.add('read', notices.map((notice) => notice.id)); draw(); });
  addEventListener('pointerdown', (e) => { if (!e.target.closest('.notice-wrap')) show(false); });
  addEventListener('storage', draw);
  document.addEventListener('visibilitychange', () => { if (!document.hidden) load(); });
  setInterval(() => { if (!document.hidden) load(); }, POLL_MS);
  return {
    load,
    get open() { return menu.shown; },
    close: () => show(false),
    // Laporan yang baru dibuka atau dibuat di tab ini tidak perlu diberitahukan lagi.
    known(id) { seen.add('read', [id]); toasts.querySelector(`[data-id="${CSS.escape(id)}"]`)?.remove(); draw(); },
    clear: () => toasts.replaceChildren(),
    reset() { notices = []; toasts.replaceChildren(); show(false); draw(); },
  };
}
