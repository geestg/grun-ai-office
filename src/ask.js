import { agentById, AGENTS } from '../shared/roster.js';
import { renderMarkdown } from './md.js';
import { displayReply } from './report.js';
import { getHistory, setHistory, clearHistory, onHistoryChange, streamChat } from './chat.js';
import { titleOf } from './conversations.js';
import { el as node, KINDS as KIND_OF, reportCard } from './reports.js';
import { icon } from './icons.js';
import { createMorph, createScroller } from './motion.js';

// Tanya Koordinator: percakapan pendukung di samping laporan, hanya terbuka bila manajer memilihnya.
// Semua pertanyaan masuk ke Koordinator, yang meneruskannya ke agen terkait.
const AGENT = 'coordinator';
const PROPERTIES = ['Uluwatu', 'Canggu', 'Ubud'];
// [label, butuh properti, butuh periode]
const KINDS = [
  ['Sales Production', true, true], ['Pick Up', true, true], ['Channels', true, true], ['Harga tampil', false, true],
  ['Prioritas B2B', false, false], ['Social Media', false, false], ['Morning Board', false, false],
];
const PERIODS = ['kemarin', '7 hari', 'minggu lalu', 'bulan ini', 'bulan lalu'];
const PROBLEMS = ['INPUT_REQUIRED', 'FAILED', 'CANCELED'];
const LABELS = {
  SUBMITTED: 'Masuk antrean', WORKING: 'Dikerjakan', COMPLETED: 'Selesai',
  INPUT_REQUIRED: 'Butuh keterangan', FAILED: 'Gagal', CANCELED: 'Dibatalkan',
};
const STAGES = { berjalan: ['WORKING', 'Diperiksa'], selesai: ['COMPLETED', 'Selesai'], gagal: ['FAILED', 'Gagal'] };
const TYPING = '<span class="typing" aria-label="Sedang mengetik"><i></i><i></i><i></i></span>';
const KEY_DRAFT = 'grun-ai-office.draft';
const drafts = { read() { try { return sessionStorage.getItem(KEY_DRAFT) || ''; } catch { return ''; } }, keep(text) { try { if (text) sessionStorage.setItem(KEY_DRAFT, text); else sessionStorage.removeItem(KEY_DRAFT); } catch { /* draf tetap ada di kolomnya */ } } };
const $ = (id) => document.getElementById(id);
const phase = (state) => state.replace('TASK_STATE_', '');
const renderReply = (text) => renderMarkdown(displayReply(text));

const longDate = (iso) => new Date(`${iso}T00:00:00Z`).toLocaleDateString('id-ID', { timeZone: 'UTC', day: 'numeric', month: 'long', year: 'numeric' });
export function requestText({ kind, property, period, start, end, format }) {
  const [, needsProperty, needsPeriod] = KINDS.find(([name]) => name === kind);
  const range = period !== 'tanggal' ? period : start === end || !end ? longDate(start) : `${longDate(start)} sampai ${longDate(end)}`;
  return ['Buat laporan', kind, needsProperty && property, needsPeriod && range, { pdf: 'dalam PDF', html: 'dalam HTML' }[format]].filter(Boolean).join(' ');
}

// Percakapan per agen dari versi kantor sebelumnya dipindahkan ke riwayat Koordinator, supaya tidak hilang.
export function adopt(archive, histories = { getHistory, clearHistory }) {
  for (const { id } of AGENTS) {
    if (id === AGENT) continue;
    const messages = histories.getHistory(id);
    if (!messages.length) continue;
    archive.save(messages);
    histories.clearHistory(id);
  }
}

// Yang ikut bersama satu pertanyaan. Tugas yang menunggu keterangan dilanjutkan lebih dulu; selain itu laporan aktif,
// kecuali manajer melepasnya. Isi pesannya sendiri tidak pernah ditambah atau diubah.
export function carried({ pending, subject, dropped }) {
  if (pending) return { taskId: pending };
  if (!subject || subject.key === dropped) return {};
  const { report, module, query } = subject;
  return { context: report ? { report } : { module, query }, about: subject.label };
}

export function createAsk({ archive, version, onOpenReport, onOpenBoard, onReport, onDecided, onActivity, onPhase, onNeedCode, onToggle }) {
  const root = $('ask');
  const messages = $('messages');
  const input = $('input');
  const form = $('composer');
  adopt(archive);
  let live = null; // jawaban yang sedang ditulis: { text, el, abort, steps, report }
  let pending; // tugas yang menunggu keterangan
  let tasks = new Map();
  let origin = null;
  let subject = null; // laporan atau analisis yang sedang dibuka: { key, label, report | module, query }
  let dropped = ''; // konteks yang dilepas manajer, sampai laporan aktifnya berganti

  // ---------- pesan ----------
  const scroller = createScroller(messages);
  // Jawaban yang sedang ditulis diikuti selama manajer berada di ujungnya dan tidak sedang menggulir.
  const scrollDown = (force = false) => {
    const near = messages.scrollHeight - messages.scrollTop - messages.clientHeight < 140;
    if (force) scroller.jump(messages.scrollHeight);
    else if (near && !scroller.busy) messages.scrollTo({ top: messages.scrollHeight, behavior: 'smooth' });
  };
  const showStart = (el) => scroller.jump(el.offsetTop - messages.offsetTop - 12);
  function bubble(role, html, text, about) {
    const inner = node('div', { className: 'bubble' });
    if (role === 'user') inner.textContent = text;
    else inner.innerHTML = html;
    return node('div', { className: `msg ${role}` }, about && node('small', { className: 'msg-about', textContent: about }), inner,
      role === 'assistant' && node('div', { className: 'tools', innerHTML: '<button type="button" data-copy>Salin</button>' }));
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
  function stepOf(event) {
    const state = phase(event.state);
    const from = event.fromAgentId ? `dari ${agentById(event.fromAgentId)?.name} · ` : '';
    return { id: event.id, name: agentById(event.agentId)?.name || event.agentId, state, label: `${from}${LABELS[state] || state}${event.partial ? ' (data parsial)' : ''}` };
  }
  function dress(el, message) {
    // Pesan briefing dari versi kantor sebelumnya tetap membuka versinya.
    if (message.briefing) {
      const link = node('button', { type: 'button', className: 'link', textContent: 'Lihat Morning Board' });
      link.addEventListener('click', () => onOpenBoard(message.briefing));
      el.querySelector('.bubble').append(link);
    }
    if (message.report) el.querySelector('.bubble').append(reportCard(message.report, { onOpen: onOpenReport, onNeedCode }));
    if (message.steps?.length > 1) el.prepend(trail(message.steps, true));
    return el;
  }
  function arrive(el) {
    el.classList.add('new');
    messages.querySelector('.none')?.remove();
    messages.append(el);
    return el;
  }
  function pendingBubble() {
    const el = bubble('assistant', TYPING);
    el.ariaBusy = 'true';
    return el;
  }
  function paint() {
    if (!live?.el) return;
    live.el.querySelector('.bubble').innerHTML = live.text ? renderReply(live.text) : TYPING;
    live.el.querySelector('.trail')?.remove();
    if (live.steps.size > 1) live.el.prepend(trail([...live.steps.values()]));
    scrollDown();
  }
  // Setelah jawabannya selesai atau terputus, kabar dari agen yang masih bekerja tidak akan datang lagi.
  function closeTasks() {
    for (const [id, task] of tasks) if (['SUBMITTED', 'WORKING'].includes(phase(task.state))) { onActivity(task.agentId, 'CANCELED'); tasks.delete(id); }
  }
  function renderActivity() {
    const open = [...tasks.values()].filter((task) => PROBLEMS.includes(phase(task.state)) || (task.parentTaskId && phase(task.state) !== 'COMPLETED'));
    $('task-activity').hidden = !open.length;
    $('task-activity').replaceChildren('Aktivitas tugas', node('ul', {}, ...open.map((task) => node('li', {
      textContent: `${agentById(task.agentId)?.name}${task.fromAgentId ? ` ← ${agentById(task.fromAgentId)?.name}` : ''} · ${LABELS[phase(task.state)] || task.state}` }))));
  }
  function render() {
    const history = getHistory(AGENT);
    messages.replaceChildren(...history.map((m) => (m.role === 'user' ? bubble('user', '', m.content, m.about) : dress(bubble('assistant', renderReply(m.content)), m))));
    if (live) { live.el = pendingBubble(); messages.append(live.el); paint(); }
    else if (!history.length) messages.append(node('p', { className: 'none', textContent: 'Tulis pertanyaan, atau pilih Laporan khusus untuk periode dan properti lain.' }));
    renderActivity();
    scrollDown(true);
    sync();
  }

  function sync() {
    $('btn-send').disabled = Boolean(live) || !input.value.trim();
    input.placeholder = live ? 'Koordinator sedang bekerja…' : 'Tulis pertanyaan atau revisi…';
    $('btn-reset').disabled = Boolean(live) || !getHistory(AGENT).length;
    $('btn-export').disabled = !getHistory(AGENT).length;
    talks();
  }
  function autosize() {
    input.style.height = 'auto';
    input.style.overflowY = 'hidden'; // batang gulir sesaat mengubah lipatan baris yang sedang diukur
    if (input.scrollHeight) input.style.height = `${Math.min(input.scrollHeight, 140)}px`;
    input.style.overflowY = '';
  }
  function draft(text) { input.value = text; drafts.keep(text); autosize(); sync(); }

  // Konteks di atas kolom pesan mengikuti laporan yang sedang dibuka. Yang ditulis manajer tidak disentuh.
  function drawAbout() {
    const box = $('ask-about');
    const off = subject && subject.key === dropped;
    box.hidden = !pending && !subject;
    if (box.hidden) { box.replaceChildren(); return; }
    const act = (label, text, run) => { const button = node('button', { type: 'button', className: text ? 'link' : 'icon-btn', ariaLabel: label, title: label, textContent: text }); if (!text) button.innerHTML = icon('close'); button.addEventListener('click', () => { run(); drawAbout(); input.focus({ preventScroll: true }); }); return button; };
    if (pending) box.replaceChildren(node('span', { textContent: 'Melengkapi permintaan sebelumnya' }), act('Tinggalkan permintaan sebelumnya', '', () => { pending = undefined; tasks = new Map(); renderActivity(); }));
    else if (off) box.replaceChildren(act(`Bahas ${subject.label}`, 'Bahas laporan yang terbuka', () => { dropped = ''; }));
    else box.replaceChildren(node('span', { textContent: subject.label, title: subject.label }), act('Lepas konteks laporan', '', () => { dropped = subject.key; }));
  }
  function follow(next) {
    if (next?.key === subject?.key && next?.label === subject?.label) return;
    if (next?.key !== subject?.key) dropped = '';
    subject = next;
    drawAbout();
    // Formulir laporan khusus dimulai dari jenis dan properti yang sama, selama belum dibuka.
    const kind = KIND_OF[next?.kind === 'linkedin' ? 'social-media' : next?.kind];
    if (!$('ask-report').hidden || !KINDS.some(([name]) => name === kind)) return;
    custom.kind.value = kind;
    const property = PROPERTIES.find((name) => next.property?.endsWith(name));
    if (property) custom.property.value = property;
    shape();
  }

  async function submit(text, { alone = false, briefing = version() } = {}) {
    text = (text || '').trim();
    if (!text || live) return;
    const history = getHistory(AGENT);
    const { taskId, context, about } = alone ? {} : carried({ pending, subject, dropped });
    const sent = [...history, { role: 'user', content: text, ...(about && { about }) }];
    setHistory(AGENT, sent);
    // Riwayat terkini, karena tab lain mungkin menambah pesan selama jawaban ditunggu.
    const own = (list) => list.findLastIndex((m) => m.role === 'user' && m.content === text);
    const settled = () => (own(getHistory(AGENT)) < 0 ? sent : getHistory(AGENT));
    const unsent = () => { const list = getHistory(AGENT); const at = own(list); return at < 0 ? list : list.toSpliced(at, 1); };

    arrive(bubble('user', '', text, about));
    if (!alone) draft('');
    tasks = new Map();
    const mine = live = { text: '', el: null, abort: new AbortController(), steps: new Map(), report: null, raf: 0 };
    live.el = arrive(pendingBubble());
    renderActivity();
    scrollDown(true);
    onActivity(AGENT, 'WORKING');
    sync();
    try {
      const full = await streamChat(AGENT, alone ? sent.slice(-1) : sent, {
        signal: mine.abort.signal,
        taskId,
        briefing,
        context,
        onStage: (stage) => {
          const [state, label] = STAGES[stage.state] || STAGES.berjalan;
          mine.steps.set(stage.id, { id: stage.id, name: stage.label, state, label });
          if (live === mine) paint();
        },
        onPhase: (event) => { if (live === mine) onPhase(event); },
        onReport: (report) => { mine.report = report; },
        onDecided,
        onTask: (event) => {
          if (live !== mine) return;
          tasks.set(event.id, event);
          mine.steps.set(event.id, stepOf(event));
          if (event.parentTaskId) paint();
          else { pending = event.state === 'TASK_STATE_INPUT_REQUIRED' ? event.id : undefined; drawAbout(); }
          onActivity(event.agentId, phase(event.state), event);
          renderActivity();
        },
        onText: (_part, all) => {
          mine.text = all;
          mine.raf ||= requestAnimationFrame(() => { mine.raf = 0; if (live === mine) paint(); });
        },
      });
      cancelAnimationFrame(mine.raf);
      const message = { role: 'assistant', content: full, ...(mine.report && { report: mine.report }), ...(mine.steps.size > 1 && { steps: [...mine.steps.values()] }) };
      setHistory(AGENT, [...settled(), message]);
      if (mine.report) onReport(mine.report);
      if (live !== mine) return;
      live = null;
      mine.el.querySelector('.bubble').innerHTML = renderReply(full);
      mine.el.querySelector('.trail')?.remove();
      mine.el.ariaBusy = null;
      dress(mine.el, message);
      if (mine.report) showStart(mine.el);
      closeTasks();
      renderActivity();
      onActivity(AGENT, pending ? 'INPUT_REQUIRED' : 'COMPLETED');
    } catch (error) {
      if (live !== mine) return;
      live = null;
      closeTasks();
      onActivity(AGENT, 'CANCELED');
      renderActivity();
      setHistory(AGENT, unsent());
      if (error.name !== 'AbortError') {
        mine.el.remove();
        const failed = bubble('assistant', '');
        failed.classList.add('error');
        failed.querySelector('.bubble').textContent = error.message;
        failed.querySelector('.tools').remove();
        arrive(failed);
        // Teksnya kembali ke kolom pesan supaya bisa dikirim ulang.
        if (!alone && !input.value) draft(text);
        scrollDown(true);
        if (error.code === 401) onNeedCode();
      }
    } finally { sync(); }
  }

  // ---------- riwayat ----------
  function swap(next, taskId) {
    archive.save(getHistory(AGENT), pending);
    if (next.length) setHistory(AGENT, next); else clearHistory(AGENT);
    pending = taskId;
    tasks = new Map();
    drawAbout();
    render();
  }
  function talks() {
    const saved = archive.list();
    $('ws-talks-empty').hidden = saved.length > 0;
    $('ws-talks').replaceChildren(...saved.map(({ id, title, at }) => {
      const open = node('button', { type: 'button', className: 'talk', disabled: Boolean(live) }, node('span', { textContent: title }),
        node('small', { textContent: new Date(at).toLocaleString('id-ID', { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' }) }));
      open.addEventListener('click', () => { const found = archive.take(id); drop(''); if (found) swap(found.messages, found.taskId); input.focus({ preventScroll: true }); });
      const remove = node('button', { type: 'button', className: 'talk-remove', textContent: 'Hapus', ariaLabel: `Hapus percakapan ${title}` });
      let sure = 0;
      remove.addEventListener('click', () => {
        if (sure) { clearTimeout(sure); archive.remove(id); talks(); return; }
        remove.textContent = 'Yakin?';
        sure = setTimeout(() => { sure = 0; remove.textContent = 'Hapus'; }, 3000);
      });
      return node('li', {}, open, remove);
    }));
  }

  // ---------- laporan khusus ----------
  const select = (name, label, options) => node('label', {}, label, node('select', { name }, ...options.map(([value, textContent]) => node('option', { value, textContent }))));
  const field = (name, label) => node('label', {}, label, node('input', { type: 'date', name }));
  const custom = node('form', { className: 'report-form' },
    select('kind', 'Jenis laporan', KINDS.map(([name]) => [name, name])),
    select('property', 'Properti', PROPERTIES.map((name) => [name, name])),
    select('period', 'Periode (WITA)', [...PERIODS.map((name) => [name, name[0].toUpperCase() + name.slice(1)]), ['tanggal', 'Pilih tanggal']]),
    field('start', 'Dari'), field('end', 'Sampai'),
    select('format', 'Format', [['', 'PDF dan HTML'], ['pdf', 'PDF'], ['html', 'HTML']]),
    node('button', { type: 'submit', className: 'retry primary', textContent: 'Minta laporan' }));
  $('ask-report').append(custom);
  function shape() {
    const [, property, period] = KINDS.find(([name]) => name === custom.kind.value);
    const dated = period && custom.period.value === 'tanggal';
    const single = custom.kind.value === 'Harga tampil'; // satu tanggal inap
    for (const [name, shown] of Object.entries({ property, period, start: dated, end: dated && !single })) {
      custom[name].disabled = !shown;
      custom[name].parentElement.hidden = !shown;
    }
    custom.start.required = custom.end.required = dated;
    for (const option of custom.period.options) option.hidden = option.disabled = single && !['kemarin', 'tanggal'].includes(option.value);
    if (custom.period.selectedOptions[0]?.disabled) { custom.period.value = 'tanggal'; shape(); }
  }
  custom.addEventListener('change', shape);
  custom.addEventListener('submit', (e) => {
    e.preventDefault();
    if (live) return;
    const text = requestText(Object.fromEntries(new FormData(custom)));
    drop('');
    submit(text, { alone: true });
  });
  shape();

  // Riwayat dan formulir terbuka di atas percakapan, satu per satu.
  function drop(name) {
    for (const [button, section] of [['ask-talks', 'ask-history'], ['ask-custom', 'ask-report']]) {
      const show = button === name && $(section).hidden;
      $(section).hidden = !show;
      $(button).setAttribute('aria-expanded', String(show));
    }
  }
  for (const id of ['ask-talks', 'ask-custom']) $(id).addEventListener('click', () => drop(id));

  // ---------- event ----------
  form.addEventListener('submit', (e) => { e.preventDefault(); submit(input.value); });
  input.addEventListener('input', () => { drafts.keep(input.value); autosize(); sync(); });
  input.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); form.requestSubmit(); }
  });
  form.addEventListener('pointerdown', (e) => {
    if (e.target !== form) return;
    e.preventDefault();
    input.focus({ preventScroll: true });
  });
  for (const type of ['animationend', 'animationcancel']) messages.addEventListener(type, (e) => e.target.classList.remove('new'));
  new ResizeObserver(() => {
    const near = messages.scrollHeight - messages.scrollTop - messages.clientHeight < 60;
    if (near) scrollDown(true);
  }).observe(form);
  $('btn-reset').addEventListener('click', () => { if (!live) { drop(''); swap([]); input.focus({ preventScroll: true }); } });
  $('btn-export').addEventListener('click', () => {
    const text = getHistory(AGENT).map((m) => `## ${m.role === 'user' ? 'Anda' : 'Koordinator'}\n\n${m.content}`).join('\n\n');
    const url = URL.createObjectURL(new Blob([text], { type: 'text/markdown;charset=utf-8' }));
    node('a', { href: url, download: `percakapan-koordinator${titleOf(getHistory(AGENT)) ? '' : '-kosong'}.md` }).click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  });
  messages.addEventListener('click', async (e) => {
    const button = e.target.closest('.copy, [data-copy]');
    if (!button) return;
    const text = button.matches('.copy') ? button.parentElement.querySelector('code').textContent : button.closest('.msg').querySelector('.bubble').innerText;
    const before = button.textContent;
    button.textContent = await navigator.clipboard.writeText(text).then(() => 'Tersalin', () => 'Gagal');
    setTimeout(() => { button.textContent = before; }, 1200);
  });
  onHistoryChange(() => { if (!live) render(); });
  input.value = drafts.read(); // draf bertahan setelah halaman dimuat ulang

  // Panelnya mengembang dari tombol yang membukanya dan menyusut ke tombol yang sama.
  const morph = createMorph(root);
  function toggle(show, from, instant = false) {
    if (show === morph.shown) return;
    if (show) {
      origin = from || $('ask-open');
      morph.open(origin, () => onToggle(true));
      render();
      autosize();
      if (matchMedia('(hover: hover)').matches) input.focus({ preventScroll: true }); else root.focus({ preventScroll: true });
      return;
    }
    drop('');
    onToggle(false);
    // Laporannya bisa sudah digambar ulang selama percakapan; tombol yang sama di laporan itu menggantikannya.
    const seen = (node) => node?.isConnected && node.offsetWidth > 0 && node;
    const back = seen(origin) || (origin?.dataset?.focus && seen(document.querySelector(`#reader [data-focus="${origin.dataset.focus}"]`))) || seen($('reader-ask')) || seen($('ask-open'));
    morph.close(back, { instant });
    if (back && !instant) back.focus({ preventScroll: true });
    origin = null;
  }
  $('ask-close').addEventListener('click', () => toggle(false));

  return {
    submit,
    open: (from) => toggle(true, from),
    close: (instant = false) => toggle(false, null, instant),
    get shown() { return morph.shown; },
    get busy() { return Boolean(live); },
    follow,
  };
}
