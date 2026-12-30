import { agentById, AGENTS } from '../shared/roster.js';
import { renderMarkdown } from './md.js';
import { displayReply } from './report.js';
import { getHistory, setHistory, clearHistory, onHistoryChange, streamChat } from './chat.js';
import { titleOf } from './conversations.js';
import { el as node, reportCard } from './reports.js';
import { createMorph } from './motion.js';

// Tanya Koordinator: percakapan pendukung di samping laporan, hanya terbuka bila manajer memilihnya.
// Semua pertanyaan masuk ke Koordinator, yang meneruskannya ke agen terkait.
const AGENT = 'coordinator';
const PROPERTIES = ['Uluwatu', 'Canggu', 'Ubud'];
// [label, butuh properti, butuh periode]
const KINDS = [
  ['Sales Production', true, true], ['Pick Up', true, true], ['Channels', true, true], ['Harga tampil', false, true],
  ['Prioritas B2B', false, false], ['LinkedIn', false, false], ['Morning Board', false, false],
];
const PERIODS = ['kemarin', '7 hari', 'minggu lalu', 'bulan ini', 'bulan lalu'];
// Jenis dokumen backend ke pilihan formulir, supaya revisi dimulai dari laporan yang sedang dibaca.
const KIND_OF = { 'sales-production': 'Sales Production', 'pick-up': 'Pick Up', channels: 'Channels', prices: 'Harga tampil', b2b: 'Prioritas B2B', linkedin: 'LinkedIn', 'morning-board': 'Morning Board' };
const PROBLEMS = ['INPUT_REQUIRED', 'FAILED', 'CANCELED'];
const LABELS = {
  SUBMITTED: 'Masuk antrean', WORKING: 'Dikerjakan', COMPLETED: 'Selesai',
  INPUT_REQUIRED: 'Butuh keterangan', FAILED: 'Gagal', CANCELED: 'Dibatalkan',
};
const STAGES = { berjalan: ['WORKING', 'Diperiksa'], selesai: ['COMPLETED', 'Selesai'], gagal: ['FAILED', 'Gagal'] };
const TYPING = '<span class="typing" aria-label="Sedang mengetik"><i></i><i></i><i></i></span>';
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

export function createAsk({ archive, version, onOpenReport, onOpenBoard, onReport, onActivity, onNeedCode, onToggle }) {
  const root = $('ask');
  const messages = $('messages');
  const input = $('input');
  const form = $('composer');
  adopt(archive);
  let live = null; // jawaban yang sedang ditulis: { text, el, abort, steps, report }
  let pending; // tugas yang menunggu keterangan
  let tasks = new Map();
  let origin = null;
  let subject = null; // laporan yang sedang dibahas: { id, context }, selama pesannya masih diawali konteksnya

  // ---------- pesan ----------
  const scrollDown = (force = false) => {
    const near = messages.scrollHeight - messages.scrollTop - messages.clientHeight < 140;
    if (force || near) messages.scrollTo({ top: messages.scrollHeight, behavior: force ? 'instant' : 'smooth' });
  };
  const showStart = (el) => { messages.scrollTop = el.offsetTop - messages.offsetTop - 12; };
  function bubble(role, html, text) {
    const inner = node('div', { className: 'bubble' });
    if (role === 'user') inner.textContent = text;
    else inner.innerHTML = html;
    return node('div', { className: `msg ${role}` }, inner,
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
    messages.replaceChildren(...history.map((m) => (m.role === 'user' ? bubble('user', '', m.content) : dress(bubble('assistant', renderReply(m.content)), m))));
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
  function draft(text) { input.value = text; autosize(); sync(); }

  async function submit(text, { alone = false, briefing = version() } = {}) {
    text = (text || '').trim();
    if (!text || live) return;
    const history = getHistory(AGENT);
    const sent = [...history, { role: 'user', content: text }];
    setHistory(AGENT, sent);
    // Riwayat terkini, karena tab lain mungkin menambah pesan selama jawaban ditunggu.
    const own = (list) => list.findLastIndex((m) => m.role === 'user' && m.content === text);
    const settled = () => (own(getHistory(AGENT)) < 0 ? sent : getHistory(AGENT));
    const unsent = () => { const list = getHistory(AGENT); const at = own(list); return at < 0 ? list : list.toSpliced(at, 1); };

    arrive(bubble('user', '', text));
    if (!alone) draft('');
    tasks = new Map();
    const report = !alone && subject && text.startsWith(subject.context.trim()) ? subject.id : undefined;
    const mine = live = { text: '', el: null, abort: new AbortController(), steps: new Map(), report: null, raf: 0 };
    live.el = arrive(pendingBubble());
    renderActivity();
    scrollDown(true);
    onActivity(AGENT, 'WORKING');
    sync();
    try {
      const full = await streamChat(AGENT, alone ? sent.slice(-1) : sent, {
        signal: mine.abort.signal,
        taskId: alone || report ? undefined : pending,
        briefing,
        report,
        onStage: (stage) => {
          const [state, label] = STAGES[stage.state] || STAGES.berjalan;
          mine.steps.set(stage.id, { id: stage.id, name: stage.label, state, label });
          if (live === mine) paint();
        },
        onReport: (report) => { mine.report = report; },
        onTask: (event) => {
          if (live !== mine) return;
          tasks.set(event.id, event);
          mine.steps.set(event.id, stepOf(event));
          if (event.parentTaskId) paint();
          else pending = event.state === 'TASK_STATE_INPUT_REQUIRED' ? event.id : undefined;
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
  input.addEventListener('input', () => { autosize(); sync(); });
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
    const back = seen(origin) || (origin?.dataset?.focus && seen(document.querySelector(`#desk-latest [data-focus="${origin.dataset.focus}"]`))) || seen($('ask-open'));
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
    // Pertanyaan tentang satu laporan: jenisnya disiapkan di formulir, konteksnya di kolom pesan.
    about(entry, from) {
      toggle(true, from);
      const kind = KIND_OF[entry.kind];
      if (kind) {
        custom.kind.value = kind;
        const property = PROPERTIES.find((name) => entry.property.endsWith(name));
        if (property) custom.property.value = property;
        shape();
      }
      const [title, period] = [entry.title.replace(/^Laporan /, ''), entry.period].map((text) => text.split(' · '));
      const context = `Tentang laporan ${title.slice(0, 2).join(' ')}, ${period[0]}: `;
      subject = { id: entry.id, context };
      draft(context + input.value.replace(/^Tentang laporan [^:]*: ?/, '')); // draf manajer tetap ada setelah konteksnya
      input.focus({ preventScroll: true });
      input.setSelectionRange(input.value.length, input.value.length);
    },
    // Konteks dari briefing Operations, tanpa menghapus draf manajer.
    prepare(text, from) {
      toggle(true, from);
      if (!input.value.includes(text)) draft([text, input.value.trim()].filter(Boolean).join('\n\n'));
      input.focus({ preventScroll: true });
    },
  };
}
