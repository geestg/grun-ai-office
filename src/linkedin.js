import { getCode } from './chat.js';

// Halaman LinkedIn yang laporannya disediakan backend, dibaca dari panel Social Media.
export const LINKEDIN_AGENT = 'social-media';
export const LINKEDIN_ACCOUNTS = [['grun-resorts', 'GRÜN Resorts'], ['stilt-studios', 'Stilt Studios']];

const $ = (id) => document.getElementById(id);
// Keterangan bahwa panel menampilkan versi briefing, dengan jalan ke data terbaru.
export function versionNote(root, onLatest) {
  root.querySelector('button').addEventListener('click', onLatest);
  return (version) => {
    root.hidden = !version;
    root.querySelector('span').textContent = version ? `Versi briefing ${version}` : '';
  };
}
const count = (text) => (/^\d+$/.test(text) ? Number(text).toLocaleString('id-ID') : text);
const day = (iso, options) => new Date(`${iso}T00:00:00Z`).toLocaleDateString('id-ID', { timeZone: 'UTC', ...options });
const period = (start, end) => {
  const format = new Intl.DateTimeFormat('id-ID', { timeZone: 'UTC', day: 'numeric', month: 'long', year: 'numeric' });
  return format.formatRange(new Date(`${start}T00:00:00Z`), new Date(`${end}T00:00:00Z`));
};

// Endpoint menyajikan laporan sebagai HTML. Hanya teksnya yang dibaca; markup tidak pernah dipasang ke halaman.
function parse(html) {
  const page = new DOMParser().parseFromString(html, 'text/html');
  const text = (selector) => page.querySelector(selector)?.textContent.trim() || '';
  const lines = [...page.querySelectorAll('main > p')].map((p) => p.textContent).join('\n');
  const range = /(\d{4}-\d{2}-\d{2}) sampai (\d{4}-\d{2}-\d{2})/.exec(lines);
  const source = /^Sumber data (.+) · Akun (\d+)(.*)$/.exec(text('footer p'));
  if (!range || !source || !text('h1') || !text('tfoot td')) throw new Error('Format laporan tidak dikenal.');
  const fixture = /^Fixture sintetis(?: · )?/.exec(source[1]);
  const origin = fixture ? source[1].slice(fixture[0].length) : source[1];
  const complete = /Kelengkapan (.+)/.exec(lines)?.[1] || '';
  return {
    name: text('h1'), account: source[2], start: range[1], end: range[2], fixture: Boolean(fixture),
    source: origin.charAt(0).toUpperCase() + origin.slice(1),
    // Snapshot fixture dibuat saat halaman diminta, jadi waktunya bukan umur data.
    retrieved: fixture ? '' : source[3],
    complete: complete.startsWith('Lengkap') ? 'Lengkap' : complete,
    total: text('tfoot td'),
    days: [...page.querySelectorAll('tbody tr')].map((row) => [...row.children].map((cell) => cell.textContent.trim())),
  };
}

export function createLinkedin({ onAccount, onNeedCode }) {
  const select = $('linkedin-account');
  const status = $('linkedin-status');
  const report = $('linkedin-report');
  select.append(...LINKEDIN_ACCOUNTS.map(([value, name]) => new Option(name, value)));
  // Ganti akun tetap di versi briefing yang sedang dibaca.
  select.addEventListener('change', () => onAccount([select.value, view.split('/')[1]].filter(Boolean).join('/')));
  $('linkedin-retry').addEventListener('click', () => load(...view.split('/')));
  let request = null;
  let view = '';
  const versionBar = versionNote($('linkedin-version'), () => onAccount(select.value));

  function fill(r) {
    $('linkedin-period').textContent = `${period(r.start, r.end)} (UTC)`;
    $('linkedin-fixture').hidden = !r.fixture;
    $('linkedin-total').textContent = count(r.total);
    $('linkedin-days').replaceChildren(...r.days.map(([date, value]) => {
      const row = document.createElement('tr');
      const head = document.createElement('th');
      head.scope = 'row';
      head.textContent = day(date, { weekday: 'long', day: 'numeric', month: 'short' });
      const cell = document.createElement('td');
      cell.textContent = count(value);
      row.append(head, cell);
      return row;
    }));
    $('linkedin-about').replaceChildren(...[
      ['Akun', `${r.name} · ${r.account}`], ['Sumber', r.source], ['Kelengkapan', r.complete], ['Pembaruan', r.retrieved],
    ].filter(([, value]) => value).flatMap(([label, value]) => {
      const term = document.createElement('dt');
      const detail = document.createElement('dd');
      term.textContent = label;
      detail.textContent = value;
      return [term, detail];
    }));
  }

  async function load(account, version) {
    request?.abort();
    const current = request = new AbortController();
    // Angka akun lama tidak boleh terbaca di bawah nama akun baru; ruangnya dipertahankan supaya isi tidak melompat.
    if (report.dataset.account !== account || report.dataset.version !== (version || '')) report.classList.add('waiting');
    $('linkedin-retry').hidden = true;
    status.textContent = report.hidden ? 'Memuat laporan…' : '';
    try {
      const response = await fetch(`/api/pilot/linkedin/${account}${version ? `?briefing=${encodeURIComponent(version)}` : ''}`, { headers: { 'x-access-code': getCode() }, signal: current.signal });
      if (response.status === 401) { onNeedCode(); return; }
      if (!response.ok) throw new Error(`HTTP ${response.status}`);
      const data = parse(await response.text());
      if (request !== current) return;
      fill(data);
      report.dataset.account = account;
      report.dataset.version = version || '';
      report.hidden = false;
      report.classList.remove('waiting');
      status.textContent = '';
    } catch {
      if (request !== current) return;
      report.hidden = true;
      report.dataset.account = '';
      status.textContent = 'Laporan LinkedIn tidak dapat dimuat.';
      $('linkedin-retry').hidden = false;
    }
  }

  return {
    // Dari briefing: 'akun/versi' membaca salinan yang tersimpan bersama briefing itu.
    load(next) {
      view = next;
      const [account, version] = view.split('/');
      select.value = account;
      versionBar(version);
      return load(account, version);
    },
    stop() {
      request?.abort();
      request = null;
    },
  };
}
