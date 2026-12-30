import { agentById } from '../shared/roster.js';
import { renderMarkdown } from './md.js';
import { displayReply } from './report.js';
import { getHistory, setHistory, clearHistory, onHistoryChange, streamChat } from './chat.js';
import { createLinkedin, LINKEDIN_ACCOUNTS, LINKEDIN_AGENT } from './linkedin.js';
import { createSales, SALES_AGENT, SALES_VIEW } from './sales.js';
import { createBoard, BRIEFING_AGENT, BOARD_VIEW } from './briefing.js';
import { el as node, reportCard } from './reports.js';

const $ = (id) => document.getElementById(id);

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

export function createPanel({ onSelect, onView, onClose, onStatus, onNeedCode, canLoad, onLink, onBriefing, onReport, onOpenReport, onTalk, archive }) {
  const els = {
    name: $('who-name'),
    activity: $('task-activity'),
    messages: $('messages'),
    thread: $('thread'),
    views: $('views'),
    viewChat: $('view-chat'),
    viewReport: $('view-report'),
    linkedin: $('linkedin'),
    sales: $('sales'),
    board: $('board'),
    form: $('composer'),
    input: $('input'),
    send: $('btn-send'),
    export: $('btn-export'),
    reset: $('btn-reset'),
    close: $('btn-close'),
    expand: $('btn-expand'),
  };

  const linkedin = createLinkedin({ onAccount: onView, onNeedCode });
  const sales = createSales({
    onNeedCode,
    onLatest: () => onView(SALES_VIEW),
    // Pertanyaan data dijawab rute Koordinator, yang meneruskannya ke Reporting Desk.
    // Laporan dari briefing dibahas dengan versi yang sama.
    onAsk: (message, version) => {
      if (live.has(SALES_AGENT)) return;
      onView('');
      submit(message, { route: 'coordinator', briefing: version });
    },
  });
  const board = createBoard({ onNeedCode, onLink, onUpdate: onBriefing });
  // Laporan yang dibaca di samping percakapan, per agen.
  const views = {
    [LINKEDIN_AGENT]: { label: 'LinkedIn', el: els.linkedin, first: LINKEDIN_ACCOUNTS[0][0], load: (view) => linkedin.load(view), stop: linkedin.stop },
    [BRIEFING_AGENT]: { label: 'Morning Board', el: els.board, first: BOARD_VIEW, load: board.load, stop: board.stop },
    [SALES_AGENT]: { label: 'Sales Production', el: els.sales, first: SALES_VIEW, load: sales.load, stop: sales.stop },
  };

  let currentId = null;
  let account = ''; // laporan yang dibaca (akun LinkedIn atau Sales Production); kosong berarti percakapan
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
  // Siapa mengerjakan apa pada satu permintaan: delegasi antaragen dan pemeriksaan backend, berurutan.
  function trail(steps, done) {
    const list = node('ol', {}, ...steps.map((step) => {
      const line = node('li', {}, node('span', { textContent: step.name }), node('small', { textContent: step.label }));
      line.dataset.state = step.state;
      return line;
    }));
    if (!done) return node('div', { className: 'trail' }, list);
    return node('details', { className: 'trail' }, node('summary', { textContent: `Dikerjakan melalui ${steps.length} langkah` }), list);
  }
  const STAGES = { berjalan: ['WORKING', 'Diperiksa'], selesai: ['COMPLETED', 'Selesai'], gagal: ['FAILED', 'Gagal'] };
  function stepOf(event) {
    const state = event.state.replace('TASK_STATE_', '');
    const from = event.fromAgentId ? `dari ${agentById(event.fromAgentId)?.name} · ` : '';
    return { id: event.id, name: agentById(event.agentId)?.name || event.agentId, state, label: `${from}${labels[state] || state}${event.partial ? ' (data parsial)' : ''}` };
  }
  // Pesan briefing membawa jalan ke rincian versi yang sama.
  const assistantBubble = (m) => dress(bubble('assistant', renderReply(m.content)), m);
  function dress(el, m) {
    if (m.briefing) {
      el.dataset.briefing = m.briefing;
      el.querySelector('.tools').remove();
      const link = document.createElement('button');
      link.type = 'button';
      link.className = 'link';
      link.textContent = 'Lihat Morning Board';
      link.addEventListener('click', () => onView(`${BOARD_VIEW}/${m.briefing}`));
      el.querySelector('.bubble').append(link);
    }
    if (m.report) el.querySelector('.bubble').append(reportCard(m.report, { onOpen: onOpenReport, onNeedCode }));
    if (m.steps?.length > 1) el.prepend(trail(m.steps, true));
    return el;
  }
  const showStart = (el) => { els.messages.scrollTop = el.offsetTop - els.messages.offsetTop - 12; };
  const unseen = new Set(); // briefing yang datang saat percakapannya tertutup, supaya masuknya tetap terlihat sekali
  const waiting = []; // pesan yang datang selagi agennya menjawab, supaya riwayat tidak saling menimpa
  function flush() {
    for (const { id, message, saved } of waiting.splice(0)) addMessage(id, message, saved);
  }
  function addMessage(id, message, saved) {
    if (live.has(id)) { waiting.push({ id, message, saved }); return; }
    const near = els.messages.scrollHeight - els.messages.scrollTop - els.messages.clientHeight < 140;
    setHistory(id, [...getHistory(id), message]);
    saved?.();
    if (currentId !== id) { if (message.briefing) unseen.add(message.briefing); return; }
    const el = arrive(assistantBubble(message));
    blank();
    if (near) showStart(el);
  }

  // Animasi masuk hanya untuk gelembung yang baru dibuat; riwayat yang dibuka kembali tampil langsung.
  function arrive(el) {
    el.classList.add('new');
    els.messages.appendChild(el);
    return el;
  }

  // Jawaban yang sedang ditulis: satu bubble dari titik mengetik sampai teksnya selesai.
  function pendingBubble() {
    const el = bubble('assistant', typingHtml);
    el.ariaBusy = 'true';
    return el;
  }
  const typingHtml = '<span class="typing" aria-label="Sedang mengetik"><i></i><i></i><i></i></span>';

  function paint(l) {
    if (!l.el) return;
    l.el.querySelector('.bubble').innerHTML = l.text ? renderReply(l.text) : typingHtml;
    l.el.querySelector('.trail')?.remove();
    if (l.steps.size > 1) l.el.prepend(trail([...l.steps.values()]));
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
    renderActivity(agentId);
    els.messages.innerHTML = '';
    const history = getHistory(agentId);
    const l = live.get(agentId);
    for (const item of live.values()) item.el = null;
    for (const m of history) {
      const el = m.role === 'user' ? bubble('user', '', { text: m.content }) : assistantBubble(m);
      if (unseen.delete(m.briefing)) el.classList.add('new');
      els.messages.appendChild(el);
    }
    if (l) {
      l.el = pendingBubble();
      els.messages.appendChild(l.el);
      paint(l);
    }
    blank();
    scrollDown(true);
    const last = els.messages.lastElementChild;
    if (last?.dataset.briefing) showStart(last);
    syncSend();
  }

  // Sapaan halaman Koordinator hanya untuk percakapan yang masih kosong.
  const blank = () => { $('ws-start').hidden = currentId !== BRIEFING_AGENT || els.messages.childElementCount > 0; };

  function showView() {
    const report = Boolean(account);
    els.views.hidden = !views[currentId];
    els.expand.hidden = currentId !== BRIEFING_AGENT;
    els.viewReport.textContent = views[currentId]?.label || '';
    els.viewChat.setAttribute('aria-current', String(!report));
    els.viewReport.setAttribute('aria-current', String(report));
    for (const [id, view] of Object.entries(views)) {
      view.el.hidden = !report || id !== currentId;
      if (view.el.hidden) view.stop();
    }
    for (const el of [els.thread, els.export, els.reset]) el.hidden = report;
  }

  function syncSend() {
    const busy = live.has(currentId || 'coordinator');
    els.send.disabled = busy || !els.input.value.trim() || agentById(currentId)?.active === false;
    sales.setBusy(live.has(SALES_AGENT));
    els.input.placeholder = busy ? `${agentById(currentId || 'coordinator').name.split(' ')[0]} sedang bekerja…` : currentId ? 'Tulis pesan…' : 'Tanya Koordinator…';
  }

  async function submit(text, { route, briefing } = {}) {
    const id = currentId;
    text = (text || '').trim();
    if (!id || !text || live.has(id) || agentById(id)?.active === false) return;

    const history = getHistory(id);
    const sent = [...history, { role: 'user', content: text }];
    setHistory(id, sent);
    // Riwayat terkini, karena tab lain mungkin menambah pesan selama jawaban ditunggu.
    const own = (list) => list.findLastIndex((m) => m.role === 'user' && m.content === text);
    const settled = () => (own(getHistory(id)) < 0 ? sent : getHistory(id));
    const unsent = () => { const list = getHistory(id); const at = own(list); return at < 0 ? list : list.toSpliced(at, 1); };

    arrive(bubble('user', '', { text }));
    blank();
    if (!route) els.input.value = '';
    autosize();

    const tasks = new Map();
    activities.set(id, tasks);
    renderActivity(id);
    const l = { text: '', el: null, abort: new AbortController(), steps: new Map(), report: null };
    live.set(id, l);
    l.el = arrive(pendingBubble());
    scrollDown(true);
    onStatus(id, 'working');
    syncSend();
    onTalk(id);

    try {
      const full = await streamChat(route || id, route ? sent.slice(-1) : sent, {
        signal: l.abort.signal,
        taskId: route ? undefined : pending.get(id),
        briefing: route ? briefing : history.findLast((m) => m.briefing)?.briefing,
        onStage: (stage) => {
          const [state, label] = STAGES[stage.state] || STAGES.berjalan;
          l.steps.set(stage.id, { id: stage.id, name: stage.label, state, label });
          paint(l);
        },
        onReport: (report) => { l.report = report; },
        onTask: (event) => {
          tasks.set(event.id, event);
          l.steps.set(event.id, stepOf(event));
          if (event.parentTaskId) paint(l);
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
      const message = { role: 'assistant', content: full, ...(l.report && { report: l.report }), ...(l.steps.size > 1 && { steps: [...l.steps.values()] }) };
      cancelAnimationFrame(l.raf);
      setHistory(id, [...settled(), message]);
      if (l.report) onReport(l.report);
      if (live.get(id) !== l) return;
      live.delete(id);
      if (l.el && currentId === id) {
        l.el.querySelector('.bubble').innerHTML = renderReply(full);
        l.el.querySelector('.trail')?.remove();
        l.el.ariaBusy = null;
        dress(l.el, message);
        if (l.report) showStart(l.el);
      }
      onStatus(id, pending.has(id) ? 'idle' : 'done');
    } catch (err) {
      if (live.get(id) !== l) return;
      live.delete(id);
      onStatus(id, 'idle');
      if (err.name === 'AbortError') {
        setHistory(id, unsent());
      } else {
        // kembalikan teks ke kolom input supaya bisa dikirim ulang
        setHistory(id, unsent());
        if (currentId === id) {
          l.el?.remove();
          const e = bubble('assistant', '');
          e.classList.add('error');
          e.querySelector('.bubble').textContent = err.message;
          e.querySelector('.tools')?.remove();
          arrive(e);
          if (!route) els.input.value = text;
          autosize();
          scrollDown(true);
        }
        if (err.code === 401) onNeedCode();
      }
    } finally {
      syncSend();
      if (!live.has(id)) flush();
      onTalk(id);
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
    if (!currentId) onSelect(BRIEFING_AGENT);
    else if (account) onView(''); // ditulis di samping laporan, dijawab di percakapan
    submit(message);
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
  // Animasi masuk hanya sekali: tanpa ini, elemen yang sama bergerak lagi setiap kali tabnya dibuka.
  for (const type of ['animationend', 'animationcancel']) els.messages.addEventListener(type, (e) => e.target.classList.remove('new'));
  // Seluruh permukaan kolom pesan menerima klik, bukan hanya baris teksnya.
  els.form.addEventListener('pointerdown', (e) => {
    if (e.target !== els.form) return;
    e.preventDefault();
    els.input.focus({ preventScroll: true });
  });
  // Isi panel bergulir di belakang kolom pesan; ruang bawahnya mengikuti tinggi kolom itu.
  new ResizeObserver(() => {
    const near = els.messages.scrollHeight - els.messages.scrollTop - els.messages.clientHeight < 60;
    document.body.style.setProperty('--composer', `${els.form.offsetHeight}px`);
    if (near) scrollDown(true);
  }).observe(els.form);
  els.close.addEventListener('click', () => onClose());
  els.viewChat.addEventListener('click', () => onView(''));
  els.viewReport.addEventListener('click', () => onView(views[currentId].first));
  els.reset.addEventListener('click', () => {
    if (!currentId) return;
    // Percakapan Koordinator masuk riwayat, bukan hilang.
    if (currentId === BRIEFING_AGENT) archive.save(getHistory(currentId), pending.get(currentId));
    live.get(currentId)?.abort.abort();
    live.delete(currentId);
    onStatus(currentId, 'idle');
    pending.delete(currentId);
    activities.delete(currentId);
    clearHistory(currentId);
    render(currentId);
    onTalk(currentId);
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

  onHistoryChange(() => { if (currentId && !live.has(currentId)) render(currentId); onTalk(currentId); });

  // Percakapan Koordinator yang aktif. Selama jawaban ditulis percakapannya tidak dapat ditukar.
  const conversation = {
    messages: () => getHistory(BRIEFING_AGENT),
    busy: () => live.has(BRIEFING_AGENT),
    fresh() { if (!this.busy()) this.swap([]); },
    open(id) {
      if (this.busy()) return;
      const found = archive.take(id);
      if (found) this.swap(found.messages, found.taskId);
    },
    swap(messages, taskId) {
      archive.save(getHistory(BRIEFING_AGENT), pending.get(BRIEFING_AGENT));
      setHistory(BRIEFING_AGENT, messages);
      if (taskId) pending.set(BRIEFING_AGENT, taskId);
      else pending.delete(BRIEFING_AGENT);
      activities.delete(BRIEFING_AGENT);
      if (currentId === BRIEFING_AGENT) render(BRIEFING_AGENT);
      onTalk(BRIEFING_AGENT);
    },
  };

  return {
    conversation,
    submit,
    // Setelah elemen percakapan dipindah ke halaman lain, posisi gulirnya hilang.
    moved() { autosize(); scrollDown(true); },
    addMessage,
    isReading: (id) => currentId === id && !account,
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
      if (swapped || viewed) settle(account ? views[currentId].el : els.thread);
    },
    load() {
      if (account && canLoad()) views[currentId].load(account);
    },
    focus() {
      if (account) {
        if (!els.views.contains(document.activeElement) && !views[currentId].el.contains(document.activeElement)) els.form.parentElement.focus({ preventScroll: true });
      } else if (matchMedia('(hover: hover)').matches) els.input.focus({ preventScroll: true });
      else els.form.parentElement.focus({ preventScroll: true });
    },
    close() {
      switchDraft(null);
      account = '';
      showView();
    },
    get view() { return account; },
    get current() {
      return currentId;
    },
  };
}
