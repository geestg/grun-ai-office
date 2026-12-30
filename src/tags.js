import * as THREE from 'three';

// Nama karakter tidak tampil permanen. Setiap karakter punya tombol di atas kepalanya yang terlihat saat
// karakternya diarahkan kursor atau tombolnya mendapat fokus; Enter membuka hasil kerjanya (onSelect).
// buttons: { [agentId]: HTMLElement } memakai tombol yang sudah ada di halaman (Operations).
export function createTags(stage, container, { buttons = {}, onSelect } = {}) {
  const items = new Map();
  const v = new THREE.Vector3();

  for (const c of stage.office.chars) {
    const own = buttons[c.agent.id];
    const el = own || document.createElement('button');
    el.classList.add('tag');
    el.dataset.agent = c.agent.id;
    const dot = document.createElement('span');
    dot.className = 's';
    const name = document.createElement('span');
    name.className = 'n';
    name.textContent = c.agent.name;
    el.replaceChildren(dot, name);
    if (!own) {
      el.type = 'button';
      el.addEventListener('click', () => onSelect(c.agent.id, el));
      container.append(el);
    }
    items.set(c.agent.id, { c, el, last: '', bubble: null });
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

  // Bubble aktivitas: sementara, dan hanya untuk pekerjaan yang benar-benar terjadi. Isinya menyebut nama
  // agennya, karena namanya tidak tertulis di kantor. `ms` nol berarti sampai pekerjaannya selesai.
  function quiet(id) {
    const it = items.get(id);
    if (!it?.bubble) return;
    clearTimeout(it.timer);
    it.bubble.remove();
    it.bubble = null;
    it.el.classList.remove('saying');
  }
  function say(id, text, { ms = 7000, action = '', onAction } = {}) {
    const it = items.get(id);
    if (!it) return;
    quiet(id);
    const bubble = document.createElement('div');
    bubble.className = 'say';
    bubble.dataset.from = id;
    bubble.ariaHidden = 'true'; // hasil yang sama ada di halaman Koordinator dan notifikasi
    const name = document.createElement('small');
    name.textContent = it.c.agent.name;
    const line = document.createElement('span');
    line.textContent = text;
    bubble.append(name, line);
    if (action) {
      const button = document.createElement('button');
      button.type = 'button';
      button.tabIndex = -1; // jalan keyboard ke hasil yang sama adalah tombol karakternya dan menu Tim
      button.textContent = action;
      button.addEventListener('click', () => { quiet(id); onAction(); });
      bubble.append(button);
    }
    it.bubble = bubble;
    it.el.classList.add('saying');
    container.append(bubble);
    if (ms) it.timer = setTimeout(() => quiet(id), ms);
  }

  return { say, quiet, mark, setHovered(id) { hoveredId = id; } };
}
