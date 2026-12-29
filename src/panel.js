import { agentById } from '../shared/roster.js';
import { renderMarkdown } from './md.js';
import { displayReply } from './report.js';
import { getHistory, setHistory, clearHistory, streamChat } from './chat.js';
import { createLinkedin, LINKEDIN_ACCOUNTS, LINKEDIN_AGENT } from './linkedin.js';

const $ = (id) => document.getElementById(id);

// Laporan Sales Production dijawab rute Koordinator di backend; formulirnya ada di panel Reporting.
const REPORTING = 'reporting-desk';
const renderReply = (text) => renderMarkdown(displayReply(text));
const PROBLEMS = ['INPUT_REQUIRED', 'FAILED', 'CANCELED'];

const labels = {
  SUBMITTED: 'Masuk antrean', WORKING: 'Dikerjakan', COMPLETED: 'Selesai',
  INPUT_REQUIRED: 'Butuh keterangan', FAILED: 'Gagal', CANCELED: 'Dibatalkan',
};

// Isi yang berganti di dalam panel yang tetap terbuka: nama, percakapan, atau laporan.
const calm = matchMedia('(prefers-reduced-motion: reduce)');
function settle(...elements) {
  for (const el of elements) {
    el.animate(calm.matches ? { opacity: [0, 1] } : { opacity: [0, 1], translate: ['0 4px', '0 0'] },
      { duration: 180, easing: 'cubic-bezier(.22,1,.36,1)' });
  }
}

export function createPanel({ onSelect, onView, onClose, onStatus, onNeedCode, canLoad }) {
  const els = {
    name: $('who-name'),
    activity: $('task-activity'),
    messages: $('messages'),
    thread: $('thread'),
    views: $('views'),
    viewChat: $('view-chat'),
    viewLinkedin: $('view-linkedin'),
    report: $('linkedin'),
    salesProduction: $('sales-production'),
    salesProductionForm: $('sales-production-form'),
    salesProductionSubmit: $('sales-production-submit'),
    form: $('composer'),
    input: $('input'),
    send: $('btn-send'),
    export: $('btn-export'),
    reset: $('btn-reset'),
    close: $('btn-close'),
  };

  const linkedin = createLinkedin({ onAccount: onView, onNeedCode });

  let currentId = null;
  let account = ''; // akun LinkedIn yang dibaca; kosong berarti percakapan
  const drafts = new Map();
  function switchDraft(id) {
    drafts.set(currentId || 'coordinator', els.input.value);
    currentId = id;
    els.input.value = drafts.get(id || 'coordinator') || '';
    autosize();
    syncSend();
  }
  const activities = new Map();
  const pending = new Map();
  const live = new Map(); // agentId -> { text, el, abort }

  const scrollDown = (force = false) => {
    const m = els.messages;
    const near = m.scrollHeight - m.scrollTop - m.clientHeight < 140;
    if (force || near) m.scrollTo({ top: m.scrollHeight, behavior: force ? 'instant' : 'smooth' });
  };

  function bubble(role, html, { text } = {}) {
    const wrap = document.createElement('div');
    wrap.className = `msg ${role}`;
    const b = document.createElement('div');
    b.className = 'bubble';
    if (role === 'user') b.textContent = text;
    else b.innerHTML = html;
    wrap.appendChild(b);
    if (role === 'assistant') {
      const tools = document.createElement('div');
      tools.className = 'tools';
      tools.innerHTML = '<button type="button" data-copy>Salin</button>';
      wrap.appendChild(tools);
    }
    return wrap;
  }
  // Animasi masuk hanya untuk gelembung yang baru dibuat; riwayat yang dibuka kembali tampil langsung.
  function arrive(el) {
    el.classList.add('new');
    els.messages.appendChild(el);
    return el;
  }

  const typingHtml = '<span class="typing" aria-label="Sedang mengetik"><i></i><i></i><i></i></span>';

  function paint(l) {
    if (!l.el) return;
    const b = l.el.querySelector('.bubble');
    b.innerHTML = l.text ? renderReply(l.text) : typingHtml;
    scrollDown();
  }

  function renderActivity(agentId) {
    // Selesai tanpa masalah tidak perlu dilaporkan; tugas utama sudah terlihat dari indikator mengetik.
    const tasks = [...(activities.get(agentId)?.values() || [])].filter((task) => {
      const state = task.state.replace('TASK_STATE_', '');
      return task.partial || PROBLEMS.includes(state) || (task.parentTaskId && state !== 'COMPLETED');
    });
    els.activity.hidden = !tasks.length;
    const list = document.createElement('ul');
    for (const task of tasks) {
      const line = document.createElement('li');
      const label = labels[task.state.replace('TASK_STATE_', '')] || task.state;
      const from = task.fromAgentId ? ` ← ${agentById(task.fromAgentId)?.name}` : '';
      line.textContent = `${agentById(task.agentId)?.name}${from} · ${label}${task.partial ? ' (hasil parsial)' : ''}`;
      line.title = task.id;
      list.appendChild(line);
    }
    els.activity.replaceChildren('Aktivitas tugas', list);
  }

  function render(agentId) {
    const agent = agentById(agentId);
    els.name.textContent = agent.name;
    els.salesProduction.hidden = agentId !== REPORTING;
    els.salesProduction.open = !getHistory(agentId).length && !live.has(agentId);

    renderActivity(agentId);
    els.messages.innerHTML = '';
    const history = getHistory(agentId);
    const l = live.get(agentId);
    for (const item of live.values()) item.el = null;
    for (const m of history) {
      els.messages.appendChild(m.role === 'user' ? bubble('user', '', { text: m.content }) : bubble('assistant', renderReply(m.content)));
    }
    if (l) {
      l.el = bubble('assistant', typingHtml);
      els.messages.appendChild(l.el);
      paint(l);
    }
    scrollDown(true);
    syncSend();
  }

  function showView() {
    const report = Boolean(account);
    els.views.hidden = currentId !== LINKEDIN_AGENT;
    els.viewChat.setAttribute('aria-current', String(!report));
    els.viewLinkedin.setAttribute('aria-current', String(report));
    els.report.hidden = !report;
    if (!report) linkedin.stop();
    for (const el of [els.thread, els.form, els.export, els.reset]) el.hidden = report;
  }

  function syncSend() {
    const busy = live.has(currentId || 'coordinator');
    els.send.disabled = busy || !els.input.value.trim() || agentById(currentId)?.active === false;
    els.salesProductionSubmit.disabled = busy;
    els.input.placeholder = busy ? `${agentById(currentId || 'coordinator').name.split(' ')[0]} sedang bekerja…` : currentId ? 'Tulis pesan…' : 'Tanya Koordinator…';
  }

  async function submit(text, { route } = {}) {
    const id = currentId;
    text = (text || '').trim();
    if (!id || !text || live.has(id) || agentById(id)?.active === false) return;

    const history = getHistory(id);
    const sent = [...history, { role: 'user', content: text }];
    setHistory(id, sent);

    arrive(bubble('user', '', { text }));
    if (!route) els.input.value = '';
    autosize();

    const tasks = new Map();
    activities.set(id, tasks);
    renderActivity(id);
    const l = { text: '', el: null, abort: new AbortController() };
    live.set(id, l);
    l.el = arrive(bubble('assistant', typingHtml));
    scrollDown(true);
    onStatus(id, 'working');
    syncSend();

    try {
      const full = await streamChat(route || id, route ? sent.slice(-1) : sent, {
        signal: l.abort.signal,
        taskId: route ? undefined : pending.get(id),
        onTask: (event) => {
          tasks.set(event.id, event);
          if (!event.parentTaskId) {
            if (event.state === 'TASK_STATE_INPUT_REQUIRED') pending.set(id, event.id);
            else pending.delete(id);
          }
          if (!event.parentTaskId || !live.has(event.agentId)) {
            const visual = event.state === 'TASK_STATE_WORKING' ? 'working' : event.state === 'TASK_STATE_COMPLETED' ? 'done' : 'idle';
            onStatus(event.agentId, visual);
          }
          if (currentId === id) renderActivity(id);
        },
        onText: (_t, all) => {
          l.text = all;
          if (!l.raf) {
            l.raf = requestAnimationFrame(() => {
              l.raf = 0;
              paint(l);
            });
          }
        },
      });
      setHistory(id, [...sent, { role: 'assistant', content: full }]);
      if (live.get(id) !== l) return;
      live.delete(id);
      if (l.el && currentId === id) l.el.querySelector('.bubble').innerHTML = renderReply(full);
      onStatus(id, pending.has(id) ? 'idle' : 'done');
    } catch (err) {
      if (live.get(id) !== l) return;
      live.delete(id);
      onStatus(id, 'idle');
      if (err.name === 'AbortError') {
        setHistory(id, sent.slice(0, -1));
      } else {
        // kembalikan teks ke kolom input supaya bisa dikirim ulang
        setHistory(id, sent.slice(0, -1));
        if (currentId === id) {
          l.el?.remove();
          const e = bubble('assistant', '');
          e.classList.add('error');
          e.querySelector('.bubble').textContent = err.message;
          e.querySelector('.tools')?.remove();
          arrive(e);
          if (route) els.salesProduction.open = true;
          else els.input.value = text;
          autosize();
          scrollDown(true);
        }
        if (err.code === 401) onNeedCode();
      }
    } finally {
      syncSend();
    }
  }

  function autosize() {
    els.input.style.height = 'auto';
    if (els.input.scrollHeight) els.input.style.height = `${Math.min(els.input.scrollHeight, 140)}px`;
  }

  // ---------- event ----------
  els.form.addEventListener('submit', (e) => {
    e.preventDefault();
    const message = els.input.value;
    if (!message.trim()) return;
    if (!currentId) onSelect('coordinator');
    submit(message);
  });
  els.salesProductionForm.addEventListener('submit', (e) => {
    e.preventDefault();
    if (currentId !== REPORTING || live.has(currentId)) return;
    const selection = new FormData(e.currentTarget);
    els.salesProduction.open = false;
    // "funnel" meminta rincian kanal dan funnel selain ringkasan produksi.
    submit(`Tampilkan Sales Production ${selection.get('property')} ${selection.get('period')} beserta funnel.`, { route: 'coordinator' });
  });
  els.input.addEventListener('input', () => {
    autosize();
    syncSend();
  });
  els.input.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) {
      e.preventDefault();
      els.form.requestSubmit();
    }
  });
  els.close.addEventListener('click', () => onClose());
  els.viewChat.addEventListener('click', () => onView(''));
  els.viewLinkedin.addEventListener('click', () => onView(LINKEDIN_ACCOUNTS[0][0]));
  els.reset.addEventListener('click', () => {
    if (!currentId) return;
    live.get(currentId)?.abort.abort();
    live.delete(currentId);
    onStatus(currentId, 'idle');
    pending.delete(currentId);
    activities.delete(currentId);
    clearHistory(currentId);
    render(currentId);
  });
  els.messages.addEventListener('click', (e) => {
    const copyCode = e.target.closest('.copy');
    const copyMsg = e.target.closest('[data-copy]');
    const flash = (btn, t) => {
      const old = btn.textContent;
      btn.textContent = t;
      setTimeout(() => { btn.textContent = old; }, 1200);
    };
    const write = async (text, btn) => {
      try {
        await navigator.clipboard.writeText(text);
        flash(btn, 'Tersalin');
      } catch {
        flash(btn, 'Gagal');
      }
    };
    if (copyCode) write(copyCode.parentElement.querySelector('code').textContent, copyCode);
    else if (copyMsg) write(copyMsg.closest('.msg').querySelector('.bubble').innerText, copyMsg);
  });

  return {
    // Kerangka panel tetap; hanya nama dan isi yang berganti. Memilih agen yang sama tidak menggambar ulang.
    open(agentId, nextAccount = '') {
      const opening = !currentId;
      const swapped = agentId !== currentId;
      const viewed = Boolean(nextAccount) !== Boolean(account);
      const reload = nextAccount && (swapped || nextAccount !== account);
      account = nextAccount;
      if (swapped) {
        switchDraft(agentId);
        render(agentId);
      }
      showView();
      if (viewed && !account) scrollDown(true);
      if (reload) this.load();
      if (opening) return;
      if (swapped) settle(els.name);
      if (swapped || viewed) settle(account ? els.report : els.thread);
    },
    load() {
      if (account && canLoad()) linkedin.load(account);
    },
    focus() {
      if (account) {
        if (!els.views.contains(document.activeElement) && !els.report.contains(document.activeElement)) $('panel').focus({ preventScroll: true });
      } else if (matchMedia('(hover: hover)').matches) els.input.focus({ preventScroll: true });
      else $('panel').focus({ preventScroll: true });
    },
    close() {
      switchDraft(null);
      account = '';
      showView();
    },
    get current() {
      return currentId;
    },
  };
}
