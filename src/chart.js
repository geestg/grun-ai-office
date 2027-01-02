import { drift, reorder, shapeOf, tick } from './motion.js';

// Penyaji grafik untuk laporan, kartu, analisis fungsi bisnis, dan Morning Board. Urutan, teks angka, sumbu, titik acuan, dan
// pencilan datang dari ChartSpec di backend (contracts/visualization.md); di sini hanya posisi dan interaksinya.
const MANY = 16; // di atas ini titik garis hanya digambar pada nilai yang penting
const GAP = 'belum tersedia';

function el(tag, props = {}, ...children) {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children.filter(Boolean));
  return node;
}
const pct = (value) => `${Math.round(value * 1e4) / 1e4}%`;
const ISO = /^\d{4}-\d{2}-\d{2}$/;
const MONTH = /^\d{4}-\d{2}$/;
const date = (text, options) => (MONTH.test(text) ? new Date(`${text}-01T00:00:00Z`).toLocaleDateString('id-ID', { timeZone: 'UTC', month: options.month, year: 'numeric' }) : ISO.test(text) ? new Date(`${text}T00:00:00Z`).toLocaleDateString('id-ID', { timeZone: 'UTC', ...options }) : text);
const long = (text) => date(text, { day: 'numeric', month: 'long', year: 'numeric' });
const short = (text) => date(text, { day: 'numeric', month: 'short' });

// Potongan garis yang bersambung. Tanggal tanpa data memutusnya, tidak pernah dilewati.
export function runs(values) {
  const out = [];
  values.forEach((value, at) => {
    if (value === null) return;
    if (at && values[at - 1] !== null) out.at(-1).push(at); else out.push([at]);
  });
  return out;
}
// Yang dibaca saat satu elemen ditunjuk: namanya, semua serinya dengan satuan, dan keadaannya. Kotak kalender milik satu seri.
export function reading(spec, measure, row, only) {
  const { series, outliers } = spec.measures[measure];
  if (spec.calendar) {
    const { label, shown } = series[only];
    const kind = spec.calendar.legend[spec.calendar.levels[only][row]];
    // Selisih harga menyebut penjualnya. Posisi OTA menyebut nomornya, atau keadaannya bila tidak punya nomor.
    const value = spec.baseline ? { label: spec.details?.[only].shown[row] || spec.baseline.label, shown: shown[row] ?? GAP } : { label: 'Posisi', shown: shown[row] ?? kind ?? GAP };
    return { name: `${label}, ${long(spec.labels[row])}`, values: [value], states: [kind].filter((text) => text && text !== value.shown) };
  }
  const values = series.map(({ label, shown, values: raw }) => ({ label, shown: shown[row] ?? GAP, zero: raw[row] === 0 }));
  if (spec.details) values.push(...spec.details.map(({ label, shown }) => ({ label, shown: shown[row] ?? GAP })));
  const states = [
    spec.partial.includes(row) && 'Masih parsial, nilainya bisa berubah.',
    outliers.includes(row) && 'Pencilan: jauh di atas hari-hari lain pada periode ini.',
    !spec.details && values.every(({ zero }) => zero) && 'Nol tercatat di sumber.',
    spec.form === 'diverging' && !spec.details && Math.abs(series[0].values[row] ?? 0) <= spec.neutral && `Setara dengan ${spec.baseline.label}.`,
  ].filter(Boolean);
  const column = spec.grid?.columns[Math.max(...spec.grid.cells.map((cells) => cells.indexOf(row)))];
  return { name: [long(spec.labels[row]), column].filter(Boolean).join(', '), values, states };
}
const spoken = ({ name, values, states }) => `${name}: ${values.map(({ label, shown }) => `${label} ${shown}`).join(', ')}. ${states.join(' ')}`.trim();

// ---------- bentuk ----------
const TONES = { diverging: (value, spec) => (Math.abs(value) <= spec.neutral ? 'equal' : value < 0 ? 'below' : 'above') };

// Batang mendatar: peringkat, perbandingan periode, selisih, dan capaian. Semuanya berpangkal di nol.
function bars(spec, measure, { limit, mark, kept, full }) {
  const { series, order } = spec.measures[measure];
  const rows = order.slice(0, limit);
  const drawn = spec.form === 'bullet' ? series.slice(0, 1) : series;
  const all = rows.flatMap((row) => series.map(({ values }) => values[row] ?? 0));
  const [low, high] = [Math.min(...all, 0), Math.max(...all, 0)];
  const span = high - low || 1;
  const at = (value) => pct(((value - low) / span) * 100);
  const room = Math.max(...rows.flatMap((row) => drawn.map(({ shown }) => (shown[row] ?? GAP).length)));
  const details = full ? spec.details || [] : [];
  const nodes = rows.map((row) => {
    const node = kept?.get(row) || mark(row, el('span', { textContent: spec.labels[row] }), el('b', {}, ...drawn.flatMap((_, s) => {
      const parts = [el('i'), el('em')];
      for (const part of parts) part.dataset.s = s;
      return parts;
    }), spec.form === 'bullet' && el('s')), ...details.map(({ shown }) => el('small', { textContent: shown[row] ?? GAP })));
    // Status dibaca dengan tandanya sendiri, jadi warnanya tidak berdiri sendiri.
    if (details.length) node.lastElementChild.dataset.tone = TONES[spec.form]?.(series[0].values[row] ?? 0, spec) || '';
    drawn.forEach(({ values, shown }, s) => {
      const [bar, value] = node.querySelectorAll(`[data-s="${s}"]`);
      const known = values[row];
      const end = known ?? 0;
      bar.style.left = at(Math.min(end, 0));
      bar.style.width = pct((Math.abs(end) / span) * 100);
      bar.dataset.tone = TONES[spec.form]?.(end, spec) || '';
      const text = shown[row] ?? GAP;
      if (value.dataset.now && value.dataset.now !== text) tick(value, value.dataset.now, text); else if (!value.dataset.now) value.textContent = text;
      value.dataset.now = text;
      value.className = known === null ? 'none' : end < 0 ? 'left' : '';
      value.style.left = at(end);
    });
    const target = node.querySelector('s');
    if (target) { target.hidden = series[1].values[row] === null; target.style.left = at(series[1].values[row] ?? 0); }
    // Nilai capaian ditulis di luar garis targetnya.
    const ahead = target ? series[1].values[row] - (series[0].values[row] ?? 0) : 0;
    if (ahead > 0 && ahead / span < 0.35) node.querySelector('em').style.left = at(series[1].values[row]);
    return node;
  });
  const zero = at(0);
  if (details.length) nodes.unshift(el('div', { className: 'heads', ariaHidden: 'true' }, ...['Penjual', series[0].label, ...details.map(({ label }) => label)].map((textContent) => el('small', { textContent }))));
  return { nodes, detailed: details.length > 0, count: rows.length, style: { '--zero': zero, '--room': `${room + 1}ch`, '--room-left': low < 0 ? `${room + 1}ch` : '0px' }, hidden: order.length - rows.length };
}

// Tempat paling lengang di sepanjang garis acuan untuk namanya, di atas atau di bawahnya. Yang dihitung adalah garis di
// antara titik, bukan titiknya saja, karena garis yang menyeberang juga menimpa namanya. Bila sama lengang, tepi didahulukan.
const LABEL = { wide: 0.2, tall: 0.12 };
export function clearSide(series, level, height) {
  const between = (values, x) => {
    const at = Math.min(Math.max(x * values.length - 0.5, 0), values.length - 1);
    const [from, to] = [values[Math.floor(at)], values[Math.ceil(at)]];
    return from === null || to === null ? null : from + (to - from) * (at % 1);
  };
  const crowd = (start, under) => series.reduce((sum, { values }) => sum + Array.from({ length: 13 }, (_, k) => between(values, start + (LABEL.wide * k) / 12))
    .filter((value) => value !== null).map((value) => (under ? level - value : value - level) / height).filter((gap) => gap > -0.01 && gap < LABEL.tall).length, 0);
  const starts = [0, 1 - LABEL.wide, ...Array.from({ length: 15 }, (_, k) => (k + 1) / 20)];
  return starts.flatMap((start) => [false, true].map((under) => ({ start, under, count: crowd(start, under) }))).sort((a, b) => a.count - b.count)[0];
}

function line(spec, measure, { mark, mini }) {
  const { series, ticks, peak, outliers } = spec.measures[measure];
  const count = spec.labels.length;
  const known = series.flatMap(({ values }) => values.map((value) => value ?? 0));
  const own = mini && !spec.shared; // tanpa angka sumbu, jadi seluruh tingginya untuk datanya
  const [low, top] = own ? [Math.min(...known, 0), Math.max(...known, Math.min(...known) < 0 ? 0 : 1)] : [ticks[0].value, ticks.at(-1).value];
  const x = (at) => ((at + 0.5) / count) * 100;
  const y = (value) => (1 - (value - low) / (top - low)) * 100;
  const partial = new Set(spec.partial);
  const empty = spec.labels.map((_, at) => series.every(({ values }) => values[at] === null));
  const paths = series.flatMap(({ values }, s) => runs(values).flatMap((run) => {
    const point = (at) => `${x(at).toFixed(3)} ${y(values[at]).toFixed(3)}`;
    const solid = run.filter((at) => !partial.has(at));
    return [solid.length > 1 && [solid.map(point), ''], ...run.slice(1).filter((at) => partial.has(at)).map((at) => [[point(at - 1), point(at)], 'dash'])]
      .filter(Boolean).map(([points, dash]) => `<path data-s="${s}" class="${dash}" d="M${points.join('L')}"/>`);
  }));
  const canvas = el('div', { className: 'ink', innerHTML: `<svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">${paths.join('')}</svg>` });
  series.forEach(({ values }, s) => values.forEach((value, at) => {
    if (value === null) return;
    const key = outliers.includes(at) || (at === peak && !s);
    const alone = (values[at - 1] ?? null) === null && (values[at + 1] ?? null) === null;
    const last = at === count - 1;
    if (!(mini ? last || alone : count <= MANY || key || alone || last || partial.has(at))) return;
    const dot = el('u', { className: [partial.has(at) && 'open', key && !mini && 'key'].filter(Boolean).join(' ') });
    dot.dataset.s = s;
    Object.assign(dot.style, { left: pct(x(at)), top: pct(y(value)) });
    canvas.append(dot);
    if (at !== peak || s || mini) return;
    const label = el('strong', { textContent: `${series[s].shown[at]}${outliers.includes(at) ? ' · pencilan' : ''}` });
    label.className = [x(at) > 85 ? 'end' : x(at) < 15 && 'start', low < 0 && y(value) < 88 && 'low'].filter(Boolean).join(' ');
    Object.assign(label.style, { left: pct(x(at)), top: pct(y(value)) });
    canvas.append(label);
  }));
  const { baseline } = spec;
  const guides = mini ? [] : ticks.map(({ value, shown }) => { const node = el('span', { className: 'tick', textContent: shown }); node.style.top = pct(y(value)); return node; });
  if (baseline) {
    const node = el('span', { className: 'baseline' }, !mini && el('small', { textContent: `${baseline.label} ${baseline.shown}` }));
    node.style.top = pct(y(baseline.value));
    if (!mini) {
      const { start, under } = clearSide(series, baseline.value, top - low);
      node.classList.toggle('under', under);
      node.classList.toggle('after', start === 1 - LABEL.wide);
      node.style.setProperty('--at', pct(start * 100));
    }
    guides.push(node);
  }
  const every = Math.ceil(count / (spec.shared ? 3 : 8));
  const nodes = spec.labels.map((label, at) => {
    const node = mark(at, !mini && el('small', { textContent: (count - 1 - at) % every ? '' : short(label) }));
    if (empty[at]) node.classList.add('empty');
    return node;
  });
  canvas.prepend(...guides); // satu bidang dengan titiknya, jadi garis bantu dan nilai selalu sejajar
  return { nodes: [canvas, ...nodes], style: { '--axis': `${Math.max(...ticks.map(({ shown }) => shown.length)) + 1}ch` }, absent: empty.filter(Boolean).length, broken: spec.labels.some((_, at) => !empty[at] && series.some(({ values }) => values[at] === null)) };
}

function heatmap(spec, measure, { mark }) {
  const { shown } = spec.measures[measure].series[0];
  const { rows, columns, cells, levels } = spec.grid;
  const place = (name) => name.replace(/^GRÜN /, '');
  return { style: { '--cols': columns.length, '--cell': rows.length > 12 ? '22px' : '32px' }, nodes: [el('span'), ...columns.map((name) => el('small', { textContent: place(name), title: name })),
    ...rows.flatMap((name, r) => [el('span', { textContent: short(name), title: long(name) }), ...cells[r].map((row) => {
      if (row === null || shown[row] === null) return el('div', { className: 'cell none', textContent: '—', title: `${long(name)}: tidak tercatat` });
      const node = mark(row, shown[row]);
      node.classList.add('cell');
      node.dataset.level = levels[row];
      return node;
    })])] };
}
// Satu baris per seri dan satu kotak per tanggal. Tanggalnya dibagi menjadi potongan 15 malam yang berjajar selama muat,
// lalu turun ke bawah di layar sempit dengan nama baris yang sama.
const BAND = 15;
function calendar(spec, measure, { mark }) {
  const { series } = spec.measures[measure];
  const { levels } = spec.calendar;
  // Nama baris terpanjang menentukan lebar kolomnya di setiap potongan.
  const name = Math.max(...series.map(({ label }) => label.length));
  // Kalender mingguan hanya punya sedikit kotak per potongan, jadi tanggalnya ditulis setiap empat pekan.
  const step = new Date(spec.labels[1]) - new Date(spec.labels[0]) > 86400e3 ? 4 : BAND;
  const placed = (node, rule) => { for (const [key, value] of Object.entries(rule)) node.style.setProperty(key, value); return node; };
  const bands = Array.from({ length: Math.ceil(spec.labels.length / BAND) }, (_, b) => {
    const from = b * BAND;
    const days = spec.labels.slice(from, from + BAND);
    const dates = days.flatMap((date, d) => (d % step ? [] : [placed(el('small', { className: 'date', textContent: short(date) }), { '--at': d + 1, '--span': Math.min(step, days.length - d) })]));
    return el('div', { className: 'band' }, ...dates, ...series.flatMap(({ label }, s) => [
      placed(el('span', { textContent: label }), { 'grid-row': s + 2 }),
      ...days.map((_, d) => {
        const row = from + d;
        if (levels[s][row] === null) return placed(el('div', { className: 'cell none', title: `${label}, ${long(spec.labels[row])}: ${spec.details?.[s].shown[row] || GAP}` }), { 'grid-row': s + 2 });
        const node = placed(mark(row, s), { 'grid-row': s + 2 });
        node.classList.add('cell');
        node.dataset.level = levels[s][row];
        return node;
      }),
    ]));
  });
  return { nodes: bands, style: { '--band': Math.min(BAND, spec.labels.length), '--name': `calc(${name}ch + 8px)` } };
}
const FORMS = { line, heatmap, calendar };

// ---------- grafik ----------
// `mini` untuk Morning Board dan daftar fungsi: tanpa sumbu, tanpa interaksi. `onPick(row, elemen)` dipakai kartu laporan dan
// arsip; `hint` menyebut akibatnya bagi pembaca layar.
// `full` menampilkan rincian setiap batang beserta seluruh barisnya, di panel baca.
export function chart(spec, { limit = 15, mini = false, full = false, onPick, hint = '' } = {}) {
  const plot = el('div');
  const tip = el('div', { className: 'tip', hidden: true });
  const caption = el('figcaption', { textContent: spec.title, title: spec.purpose });
  const switcher = el('div', { className: 'measures', role: 'group', ariaLabel: 'Ukuran' });
  const legend = el('div', { className: 'legend' });
  const note = el('p', { className: 'chart-note' });
  const figure = el('figure', { className: mini ? 'chart mini' : 'chart' }, !mini && el('div', { className: 'chart-head' }, caption, switcher), plot, legend, !mini && note, !mini && tip);
  let measure = 0;
  let marks = new Map();

  // Kotak kalender dikenali dari tanggal dan serinya; bentuk lain cukup dari barisnya.
  const key = (node) => (spec.calendar ? `${node.dataset.row}/${node.dataset.s}` : Number(node.dataset.row));
  const read = (node) => reading(spec, measure, Number(node.dataset.row), Number(node.dataset.s ?? 0));
  function mark(row, ...children) {
    const node = el(mini ? 'div' : 'button', { className: 'mark' }, ...(spec.calendar ? [] : children));
    node.dataset.row = row;
    if (spec.calendar) [node.dataset.s] = children;
    marks.set(key(node), node);
    if (mini) return node;
    node.type = 'button';
    node.tabIndex = -1;
    return node;
  }
  function draw(fresh = true) {
    const { form } = spec;
    const bar = !FORMS[form];
    const kept = fresh || !bar ? null : marks;
    const before = !fresh && form === 'line' ? shapeOf(plot) : null;
    marks = new Map(kept || []);
    const drawn = (FORMS[form] || bars)(spec, measure, { limit: full && spec.details ? Infinity : limit, mark, mini, kept, full });
    plot.className = `plot ${bar ? 'bars' : form}${drawn.detailed ? ' detailed' : ''}`;
    plot.dataset.form = form;
    for (const [name, value] of Object.entries(drawn.style)) plot.style.setProperty(name, value);
    if (kept) reorder(plot, drawn.nodes); else plot.replaceChildren(...drawn.nodes);
    if (before) drift(plot, before);
    for (const [row, node] of marks) if (!node.isConnected && !drawn.nodes.includes(node)) marks.delete(row);
    if (form === 'diverging' && !mini) plot.dataset.baseline = `${spec.baseline.label} = 0${spec.measures[measure].unit === 'change' ? '%' : ''}`; else delete plot.dataset.baseline;
    const { series } = spec.measures[measure];
    if (mini) { plot.role = 'img'; plot.ariaLabel = `${spec.title}. ${[...marks.values()].map((node) => spoken(read(node))).join(' ')}`; }
    else {
      plot.role = 'group';
      plot.ariaLabel = `${spec.title}. Panah untuk berpindah.`;
      for (const node of marks.values()) node.ariaLabel = [spoken(read(node)), hint].filter(Boolean).join(' ');
      const first = form === 'line' ? marks.get(spec.labels.length - 1) : [...marks.values()][0];
      for (const node of marks.values()) node.tabIndex = node === first ? 0 : -1;
    }
    if (spec.calendar) legend.replaceChildren(...spec.calendar.legend.map((text, level) => { const key = el('i'); key.dataset.level = level; return el('span', {}, key, text); })
      .filter((_, level) => spec.calendar.levels.some((row) => row.includes(level))));
    else legend.replaceChildren(...(series.length > 1 && form !== 'bullet' ? series.map(({ label }, s) => {
      const key = el('i');
      key.dataset.s = s;
      if (mini) return el('span', {}, key, label);
      const node = el('button', { type: 'button', ariaPressed: 'false' }, key, label);
      node.addEventListener('click', () => {
        const on = figure.dataset.focus !== String(s);
        if (on) figure.dataset.focus = s; else delete figure.dataset.focus;
        [...legend.children].forEach((other, index) => { other.ariaPressed = String(on && index === s); });
      });
      return node;
    }) : []));
    const step = /^\d{2}\.00$/.test(spec.labels[0]) ? 'jam' : 'tanggal';
    note.textContent = [
      drawn.hidden > 0 && `${drawn.count} dari ${drawn.count + drawn.hidden} baris. Seluruhnya ada di PDF dan HTML.`,
      drawn.absent > 0 && `${drawn.absent} dari ${spec.labels.length} ${step} belum tersedia, garisnya terputus di sana.`,
      drawn.broken && `Garis terputus di ${step} yang datanya belum tersedia.`,
      form === 'line' && spec.partial.length > 0 && 'Titik kosong masih parsial.',
      spec.measures[measure].outliers.length > 0 && 'Pencilan: jauh di atas hari lain.',
      form === 'heatmap' && 'Makin gelap, makin besar. Tanda — berarti tidak tercatat.',
      form === 'calendar' && `${onPick ? 'Pilih satu kotak untuk melihat harga setiap penjual malam itu. ' : ''}${spec.calendar.note}`,
      form === 'bullet' && `Garis tegak: ${series[1].label.toLowerCase()}.`,
      spec.context.stale && 'Datanya usang.',
    ].filter(Boolean).join(' ');
  }
  function measures() {
    switcher.replaceChildren(...(spec.measures.length > 1 ? spec.measures.map(({ label }, at) => {
      const node = el('button', { type: 'button', textContent: label.replace(/^Perubahan (.)/, (_, first) => first.toUpperCase()), ariaPressed: String(at === measure) });
      node.addEventListener('click', () => {
        if (at === measure) return;
        measure = at;
        [...switcher.children].forEach((other, index) => { other.ariaPressed = String(index === at); });
        tip.hidden = true;
        draw(false);
      });
      return node;
    }) : []));
  }

  // Panah naik dan turun pindah properti pada malam yang sama. Baris tanpa harga malam itu dilewati.
  function beside({ dataset: { row, s } }, name) {
    const step = { ArrowUp: -1, ArrowDown: 1 }[name];
    if (!step) return null;
    for (let at = Number(s) + step; at >= 0 && at < spec.calendar.levels.length; at += step) if (marks.has(`${row}/${at}`)) return marks.get(`${row}/${at}`);
    return marks.get(`${row}/${s}`);
  }

  // Keterangan angka mengikuti elemen yang ditunjuk, difokus, atau disentuh, dan tidak keluar dari grafiknya.
  function tell(node) {
    if (!node) { tip.hidden = true; return; }
    const { name, values, states } = read(node);
    const { source, status } = spec.context;
    tip.replaceChildren(el('strong', { textContent: name }), ...values.map(({ label, shown }, s) => {
      const key = el('i');
      key.dataset.s = s;
      return el('p', {}, values.length > 1 && spec.form !== 'bullet' && !spec.details && key, el('span', { textContent: label }), el('b', { textContent: shown }));
    }), ...states.map((textContent) => el('small', { textContent })), el('small', { textContent: [source, status].filter(Boolean).join(' · ') }));
    tip.hidden = false;
    const [frame, box] = [figure.getBoundingClientRect(), node.getBoundingClientRect()];
    const tall = spec.form === 'line';
    const left = Math.min(Math.max(box.left - frame.left + box.width / 2 - tip.offsetWidth / 2, 0), Math.max(frame.width - tip.offsetWidth, 0));
    const above = box.top - frame.top - tip.offsetHeight - 6;
    const beside = box.left - frame.left > frame.width / 2 ? box.left - frame.left - tip.offsetWidth - 8 : box.right - frame.left + 8;
    Object.assign(tip.style, tall ? { left: `${beside}px`, top: `${box.top - frame.top}px` } : { left: `${left}px`, top: `${above + frame.top > 0 && above > -tip.offsetHeight ? above : box.bottom - frame.top + 6}px` });
  }
  if (!mini) {
    const under = (e) => e.target.closest('.mark');
    // Isi yang bergeser di bawah penunjuk yang diam bukan pilihan pembaca.
    let place = '';
    plot.addEventListener('pointerover', (e) => {
      const here = `${e.clientX},${e.clientY}`;
      tell(here === place ? null : under(e));
      place = here;
    });
    plot.addEventListener('pointerleave', () => tell(plot.querySelector('.mark:focus-visible')));
    plot.addEventListener('focusin', (e) => { if (e.target.matches(':focus-visible')) tell(under(e)); });
    plot.addEventListener('focusout', () => tell(null));
    plot.addEventListener('click', (e) => { const node = under(e); if (node) { tell(node); onPick?.(Number(node.dataset.row), node, spec); } });
    plot.addEventListener('keydown', (e) => {
      const list = [...plot.querySelectorAll('.mark')];
      if (spec.calendar) list.sort((a, b) => a.dataset.s - b.dataset.s || a.dataset.row - b.dataset.row);
      const at = list.indexOf(under(e));
      const by = { ArrowRight: 1, ArrowDown: spec.grid ? spec.grid.columns.length : 1, ArrowLeft: -1, ArrowUp: spec.grid ? -spec.grid.columns.length : -1, Home: -at, End: list.length - 1 - at }[e.key];
      if (e.key === 'Escape' && !tip.hidden) { tip.hidden = true; e.stopPropagation(); return; }
      if (by === undefined || at < 0) return;
      e.preventDefault();
      e.stopPropagation();
      const next = (spec.calendar && beside(list[at], e.key)) || list[Math.min(Math.max(at + by, 0), list.length - 1)];
      for (const node of list) node.tabIndex = node === next ? 0 : -1;
      next.focus({ preventScroll: true });
    });
  }
  measures();
  draw();
  let drawnFrom = JSON.stringify(spec);
  // Data baru untuk grafik yang sama: batangnya bergerak dari nilai lamanya. Data yang sama tidak mengubah apa pun.
  figure.renew = (next) => {
    const text = JSON.stringify(next);
    if (text === drawnFrom) return true;
    if (next.form !== spec.form || next.title !== spec.title || next.measures.length !== spec.measures.length || next.measures[0].series.length !== spec.measures[0].series.length) return false;
    const same = JSON.stringify(next.labels) === JSON.stringify(spec.labels);
    spec = next;
    drawnFrom = text;
    draw(!same);
    return true;
  };
  return figure;
}
