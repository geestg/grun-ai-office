import * as THREE from 'three';

// Nama karakter tidak tampil permanen. Setiap karakter punya tombol di atas kepalanya yang terlihat saat
// karakternya diarahkan kursor atau tombolnya mendapat fokus. Tombol itu sama dengan mengeklik karakternya (onSelect).
export function createTags(stage, container, { onSelect } = {}) {
  const items = new Map();
  const v = new THREE.Vector3();

  for (const c of stage.office.chars) {
    const el = document.createElement('button');
    el.type = 'button';
    el.className = 'tag';
    el.dataset.agent = c.agent.id;
    const dot = document.createElement('span');
    dot.className = 's';
    const name = document.createElement('span');
    name.className = 'n';
    name.textContent = c.agent.name;
    el.replaceChildren(dot, name);
    el.addEventListener('click', () => onSelect(c.agent.id, el));
    container.append(el);
    items.set(c.agent.id, { c, el, last: '', bubble: null, standing: null, done: null });
  }

  let hoveredId = null;

  // Status ditulis saat berubah juga, bukan hanya pada bingkai berikutnya: bingkai berhenti di tab yang tersembunyi.
  function mark(id) {
    const { c, el } = items.get(id);
    el.classList.toggle('working', c.status === 'working');
    el.classList.toggle('done', c.status === 'done');
  }

  const body = new THREE.Vector3();
  const canvas = stage.renderer.domElement;
  stage.onFrame(() => {
    const rect = canvas.getBoundingClientRect();
    for (const [id, it] of items) {
      const { c, el, bubble } = it;
      c.headAnchor(v);
      const p = stage.project(v);
      // titik tubuh dalam koordinat viewport: sasaran klik kanvas untuk uji E2E
      c.root.getWorldPosition(body);
      body.y += 0.9;
      const q = stage.project(body);
      el.dataset.bodyX = (rect.left + q.x).toFixed(1);
      el.dataset.bodyY = (rect.top + q.y).toFixed(1);
      const state = `${p.visible ? 1 : 0}|${c.status}|${id === hoveredId ? 1 : 0}|${c.action || ''}|${c.routine}`;
      if (state !== it.last) {
        it.last = state;
        el.dataset.action = c.action || c.routine; // mis. wave, out (berjalan), seated
        if (c.action === 'wave' && it.action !== 'wave') el.dataset.waves = String(Number(el.dataset.waves || 0) + 1);
        it.action = c.action;
        el.classList.toggle('on', p.visible);
        mark(id);
        el.classList.toggle('hover', id === hoveredId);
      }
      el.style.transform = `translate3d(${p.x.toFixed(1)}px, ${p.y.toFixed(1)}px, 0) translate(-50%, -100%)`;
      if (!bubble) continue;
      // Bubble digeser secukupnya supaya utuh di dalam kanvas; ekornya tetap menunjuk karakternya.
      const half = bubble.offsetWidth / 2 + 8;
      const x = Math.min(Math.max(p.x, half), Math.max(half, rect.width - half));
      const below = p.y - bubble.offsetHeight < 74;
      bubble.style.setProperty('--shift', `${(p.x - x).toFixed(1)}px`);
      bubble.classList.toggle('below', below);
      bubble.style.transform = `translate3d(${x.toFixed(1)}px, ${(p.y + (below ? 9 : -4)).toFixed(1)}px, 0) translate(-50%, ${below ? 0 : -100}%)`;
    }
  });

  // Bubble selalu sementara dan hanya berisi pekerjaan yang benar-benar terjadi. Namanya ikut tertulis, karena nama
  // agen tidak tampil di kantor.
  const heard = document.createElement('p');
  heard.className = 'sr';
  heard.setAttribute('role', 'status');
  container.append(heard);
  const make = (tag, className, text) => Object.assign(document.createElement(tag), { className, textContent: text });
  function hush(it) {
    if (!it?.bubble) return;
    clearTimeout(it.timer);
    it.bubble.remove();
    it.bubble = null;
    it.el.classList.remove('saying');
    const { done } = it;
    it.done = null;
    done?.();
  }
  function open(id, it, parts, ms) {
    hush(it);
    const bubble = make('div', 'say', '');
    bubble.dataset.from = id;
    bubble.ariaHidden = 'true'; // isinya dibacakan lewat `heard`, atau ada di halaman Koordinator dan notifikasi
    bubble.append(make('small', '', it.c.agent.name), ...parts);
    it.bubble = bubble;
    it.el.classList.add('saying');
    container.append(bubble);
    // Pekerjaan yang masih berjalan tampil lagi setelah keterangan sementaranya hilang.
    if (ms) it.timer = setTimeout(() => { hush(it); if (it.standing) open(id, it, [make('span', '', it.standing)], 0); }, ms);
    return bubble;
  }
  function quiet(id) {
    const it = items.get(id);
    if (!it) return;
    it.standing = null;
    hush(it);
  }
  // Kabar dari pekerjaan yang sedang berjalan. `ms` nol berarti sampai pekerjaannya selesai.
  function say(id, text, { ms = 7000, action = '', onAction } = {}) {
    const it = items.get(id);
    if (!it) return;
    it.standing = ms ? null : text;
    const parts = [make('span', '', text)];
    if (action) {
      const button = make('button', '', action);
      button.type = 'button';
      button.tabIndex = -1; // jalan keyboard ke hasil yang sama adalah notifikasi dan halaman Koordinator
      button.addEventListener('click', () => { quiet(id); onAction(); });
      parts.push(button);
    }
    open(id, it, parts, ms);
  }
  // Perkenalan saat karakternya diklik: status dan pekerjaannya, tanpa tombol. Satu perkenalan pada satu waktu.
  let told = null;
  function tell(id, { state, status, work }, { ms = 6000, onEnd } = {}) {
    const it = items.get(id);
    if (!it) return;
    if (told && told !== it && told.bubble?.matches('.info')) hush(told);
    told = it;
    const line = make('span', 'state', status);
    line.dataset.state = state;
    open(id, it, [line, make('span', 'work', work)], ms).classList.add('info');
    it.done = onEnd;
    heard.textContent = `${it.c.agent.name}. ${status}. ${work}`;
  }

  // Perkenalan hanya untuk Kantor, jadi tidak menunggu di balik halaman yang dibuka.
  function hushTold() {
    if (told?.bubble?.matches('.info')) hush(told);
    told = null;
  }

  return { say, tell, hushTold, quiet, mark, setHovered(id) { hoveredId = id; } };
}
