import { titleOf } from './conversations.js';
import { downloads, el, office, REPORT_VIEW, statusLabel } from './reports.js';
import { BOARD_VIEW } from './briefing.js';

// Halaman penuh Koordinator: navigasi, riwayat percakapan, dan riwayat laporan. Percakapan dan
// Morning Board memakai elemen yang sama dengan panel kecil, yang dipindahkan ke sini saat halaman terbuka.
export const PAGE = 'ruang-koordinator';
const $ = (id) => document.getElementById(id);
const PROPERTIES = ['Uluwatu', 'Canggu', 'Ubud'];
// [label, butuh properti, butuh periode]
const KINDS = [
  ['Sales Production', true, true], ['Pick Up', true, true], ['Channels', true, true], ['Harga tampil', false, true],
  ['Prioritas B2B', false, false], ['LinkedIn', false, false], ['Morning Board', false, false],
];
const PERIODS = ['kemarin', '7 hari', 'minggu lalu', 'bulan ini', 'bulan lalu'];
const EXAMPLES = ['Buat laporan Pick Up Uluwatu 22 Desember 2026', 'Buat laporan prioritas B2B', 'Buat laporan Morning Board dalam PDF'];

const longDate = (iso) => new Date(`${iso}T00:00:00Z`).toLocaleDateString('id-ID', { timeZone: 'UTC', day: 'numeric', month: 'long', year: 'numeric' });
export function requestText({ kind, property, period, start, end, format }) {
  const [, needsProperty, needsPeriod] = KINDS.find(([name]) => name === kind);
  const range = period !== 'tanggal' ? period : start === end || !end ? longDate(start) : `${longDate(start)} sampai ${longDate(end)}`;
  return ['Buat laporan', kind, needsProperty && property, needsPeriod && range, { pdf: 'dalam PDF', html: 'dalam HTML' }[format]].filter(Boolean).join(' ');
}

export function createWorkspace({ go, archive, conversation, ask, onNeedCode, canLoad, onSeen }) {
  const root = $('workspace');
  const reports = $('ws-reports');
  let turn = 0;

  // ---------- riwayat percakapan ----------
  function history() {
    const current = conversation.messages();
    const busy = conversation.busy();
    $('ws-new').disabled = busy || !current.length;
    const line = ({ id, title, at }, active) => {
      const open = el('button', { type: 'button', className: 'talk', disabled: busy && !active }, el('span', { textContent: title }),
        el('small', { textContent: active ? 'Sedang dibuka' : new Date(at).toLocaleString('id-ID', { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' }) }));
      if (active) open.setAttribute('aria-current', 'true');
      open.addEventListener('click', () => { if (!active) conversation.open(id); $('ws-history').open = !narrow.matches; go(`#${PAGE}`); });
      if (active) return el('li', {}, open);
      const remove = el('button', { type: 'button', className: 'talk-remove', textContent: 'Hapus', ariaLabel: `Hapus percakapan ${title}` });
      let sure = 0;
      remove.addEventListener('click', () => {
        if (sure) { clearTimeout(sure); archive.remove(id); history(); return; }
        remove.textContent = 'Yakin?';
        sure = setTimeout(() => { sure = 0; remove.textContent = 'Hapus'; }, 3000);
      });
      return el('li', {}, open, remove);
    };
    const title = titleOf(current);
    const saved = archive.list();
    $('ws-talks').replaceChildren(...(title ? [line({ title }, true)] : []), ...saved.map((item) => line(item, false)));
    $('ws-talks-empty').hidden = Boolean(title || saved.length);
  }
  const narrow = matchMedia('(max-width: 900px)');
  const fold = () => { $('ws-history').open = !narrow.matches; };
  narrow.addEventListener('change', fold);
  fold();
  $('ws-new').addEventListener('click', () => { conversation.fresh(); go(`#${PAGE}`); });
  for (const button of root.querySelectorAll('[data-go]')) button.addEventListener('click', () => go(`#${PAGE}${button.dataset.go && `/${button.dataset.go}`}`));
  $('ws-start').append(...EXAMPLES.map((text) => {
    const button = el('button', { type: 'button', textContent: text });
    button.addEventListener('click', () => ask(text));
    return button;
  }));

  // ---------- laporan ----------
  const select = (name, label, options) => el('label', {}, label, el('select', { name }, ...options.map(([value, textContent]) => el('option', { value, textContent }))));
  const field = (name, label) => el('label', {}, label, el('input', { type: 'date', name }));
  const form = el('form', { className: 'report-form' },
    select('kind', 'Jenis laporan', KINDS.map(([name]) => [name, name])),
    select('property', 'Properti', PROPERTIES.map((name) => [name, name])),
    select('period', 'Periode (WITA)', [...PERIODS.map((name) => [name, name[0].toUpperCase() + name.slice(1)]), ['tanggal', 'Pilih tanggal']]),
    field('start', 'Dari'), field('end', 'Sampai'),
    select('format', 'Format', [['', 'PDF dan HTML'], ['pdf', 'PDF'], ['html', 'HTML']]),
    el('button', { type: 'submit', className: 'retry primary', textContent: 'Minta ke Koordinator' }));
  const hint = el('p', { className: 'note', role: 'status' });
  function shape() {
    const [, property, period] = KINDS.find(([name]) => name === form.kind.value);
    const dated = period && form.period.value === 'tanggal';
    const single = form.kind.value === 'Harga tampil'; // satu tanggal inap
    for (const [name, shown] of Object.entries({ property, period, start: dated, end: dated && !single })) {
      form[name].disabled = !shown;
      form[name].parentElement.hidden = !shown;
    }
    form.start.required = form.end.required = dated;
    for (const option of form.period.options) option.hidden = option.disabled = single && !['kemarin', 'tanggal'].includes(option.value);
    if (form.period.selectedOptions[0]?.disabled) { form.period.value = 'tanggal'; shape(); }
    hint.textContent = '';
  }
  form.addEventListener('change', shape);
  form.addEventListener('submit', (e) => {
    e.preventDefault();
    if (conversation.busy()) { hint.textContent = 'Koordinator masih mengerjakan permintaan sebelumnya.'; return; }
    ask(requestText(Object.fromEntries(new FormData(form))));
  });
  shape();

  function fail(error, mine) {
    if (mine !== turn) return;
    if (error.code === 401) { onNeedCode(); return; }
    reports.querySelector('[data-body]')?.replaceChildren(el('p', { textContent: error.code === 503 ? 'Laporan memerlukan PIN kantor pada backend.' : error.message }));
  }
  async function library() {
    const mine = (turn += 1);
    const list = el('div', {}, el('p', { textContent: 'Memuat riwayat laporan…' }));
    list.dataset.body = '';
    reports.replaceChildren(el('h1', { textContent: 'Laporan' }), form, hint, el('h2', { textContent: 'Riwayat laporan' }), list);
    try {
      const found = (await office('reports')).reports;
      if (mine !== turn) return;
      list.replaceChildren(found.length ? el('ul', { className: 'report-list' }, ...found.map((card) => {
        const open = el('button', { type: 'button', className: 'library-open' }, el('strong', { textContent: card.title }),
          el('span', { textContent: `${card.period} · dibuat ${new Date(card.created_at).toLocaleString('id-ID', { timeZone: 'Asia/Makassar', day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' })} WITA` }));
        open.addEventListener('click', () => go(`#${PAGE}/${REPORT_VIEW}/${card.id}`));
        return el('li', {}, open, statusLabel(card), el('div', { className: 'report-actions' }, ...downloads(card, onNeedCode)));
      })) : el('p', { textContent: 'Belum ada laporan. Permintaan yang datanya kosong tidak menghasilkan dokumen.' }));
    } catch (error) { fail(error, mine); }
  }
  async function preview(id) {
    const mine = (turn += 1);
    const back = el('button', { type: 'button', className: 'link', textContent: 'Semua laporan' });
    back.addEventListener('click', () => go(`#${PAGE}/${REPORT_VIEW}`));
    const holder = el('div', { className: 'preview' }, el('p', { textContent: 'Memuat pratinjau…' }));
    holder.dataset.body = '';
    reports.replaceChildren(back, holder);
    try {
      const [card, page] = await Promise.all([office(`reports/${encodeURIComponent(id)}`), office(`reports/${encodeURIComponent(id)}/laporan.html`, 'text')]);
      if (mine !== turn) return;
      onSeen(`laporan:${id}`);
      // Dokumen yang sama dengan unduhan HTML, tanpa skrip dan tanpa akses ke halaman ini.
      const frame = el('iframe', { title: `Pratinjau ${card.title}`, srcdoc: page });
      frame.setAttribute('sandbox', '');
      holder.replaceChildren(el('div', { className: 'preview-head' }, statusLabel(card), el('div', { className: 'report-actions' }, ...downloads(card, onNeedCode))), frame);
    } catch (error) { fail(error, mine); }
  }

  return {
    history,
    show(view = '', id = '') {
      root.dataset.view = view;
      for (const button of root.querySelectorAll('[data-go]')) button.setAttribute('aria-current', String(button.dataset.go === view));
      history();
      if (view === REPORT_VIEW) this.load(id);
      else { turn += 1; reports.replaceChildren(); }
    },
    load(id = location.hash.split('/')[2] || '') {
      if (root.dataset.view !== REPORT_VIEW || !canLoad()) return;
      if (id) preview(id); else library();
    },
    views: ['', BOARD_VIEW, REPORT_VIEW],
  };
}
