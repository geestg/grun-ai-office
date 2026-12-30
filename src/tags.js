import * as THREE from 'three';

const GAP = 1;
// Layar sempit: tag yang bertumpuk digeser ke atas secukupnya. Diproses dari yang paling depan (bawah),
// jadi urutan tag tetap mengikuti urutan karakter. Tiap kotak: { x, y (dasar tag), w, h } → jarak geser.
export function stackTags(boxes) {
  const placed = [];
  const lifts = new Map();
  for (const box of [...boxes].sort((a, b) => b.y - a.y)) {
    let y = box.y;
    for (let moved = true; moved;) {
      moved = false;
      for (const p of placed) {
        if (Math.abs(p.x - box.x) < (p.w + box.w) / 2 + GAP && y > p.y - p.h - GAP && p.y > y - box.h - GAP) {
          y = p.y - p.h - GAP;
          moved = true;
        }
      }
    }
    placed.push({ ...box, y });
    lifts.set(box.id, box.y - y);
  }
  return lifts;
}

// Tag nama kecil di atas kepala tiap karakter: titik status + nama. Tidak ada label ruang yang melayang.
// buttons: { [agentId]: HTMLElement } memakai elemen yang sudah ada (mis. tombol Operations yang bisa difokus).
export function createTags(stage, container, { buttons = {} } = {}) {
  const items = new Map();
  const v = new THREE.Vector3();

  for (const c of stage.office.chars) {
    const el = buttons[c.agent.id] || document.createElement('div');
    el.classList.add('tag');
    el.dataset.agent = c.agent.id;
    el.replaceChildren();
    const dot = document.createElement('span');
    dot.className = 's';
    const name = document.createElement('span');
    name.className = 'n';
    name.textContent = c.agent.name;
    el.append(dot, name);
    if (!buttons[c.agent.id]) container.appendChild(el);
    items.set(c.agent.id, { c, el, last: '' });
  }

  let hoveredId = null;
  let selectedId = null;

  const body = new THREE.Vector3();
  const canvas = stage.renderer.domElement;
  const narrow = matchMedia('(max-width: 760px)');
  stage.onFrame(() => {
    const rect = canvas.getBoundingClientRect();
    const boxes = [];
    for (const [id, it] of items) {
      const { c, el } = it;
      c.headAnchor(v);
      const p = stage.project(v);
      // titik tubuh dalam koordinat viewport: sasaran klik kanvas untuk uji E2E
      c.root.getWorldPosition(body);
      body.y += 0.9;
      const q = stage.project(body);
      el.dataset.bodyX = (rect.left + q.x).toFixed(1);
      el.dataset.bodyY = (rect.top + q.y).toFixed(1);
      const state = `${p.visible ? 1 : 0}|${c.status}|${id === selectedId ? 1 : 0}|${id === hoveredId ? 1 : 0}|${c.action || ''}|${c.routine}`;
      if (state !== it.last) {
        it.last = state;
        el.dataset.action = c.action || c.routine; // mis. wave, out (berjalan), seated
        if (c.action === 'wave' && it.action !== 'wave') el.dataset.waves = String(Number(el.dataset.waves || 0) + 1);
        it.action = c.action;
        el.classList.toggle('on', p.visible);
        el.classList.toggle('working', c.status === 'working');
        el.classList.toggle('done', c.status === 'done');
        el.classList.toggle('selected', id === selectedId);
        el.classList.toggle('hover', id === hoveredId);
      }
      it.p = p;
      if (narrow.matches) boxes.push({ id, x: p.x, y: p.y, w: el.offsetWidth, h: el.offsetHeight });
    }
    const lifts = stackTags(boxes);
    for (const [id, { p, el }] of items) {
      el.style.transform = `translate3d(${p.x.toFixed(1)}px, ${(p.y - (lifts.get(id) || 0)).toFixed(1)}px, 0) translate(-50%, -100%)`;
      const { bubble } = items.get(id);
      if (!bubble) continue;
      // Bubble digeser secukupnya supaya utuh di dalam kanvas; ekornya tetap menunjuk karakternya.
      const half = bubble.offsetWidth / 2 + 8;
      const shift = Math.min(Math.max(p.x, half), Math.max(half, rect.width - half)) - p.x;
      bubble.style.setProperty('--shift', `${shift.toFixed(1)}px`);
      bubble.classList.toggle('below', p.y - el.offsetHeight - bubble.offsetHeight < 96);
    }
  });

  // Bubble aktivitas: sementara, dan hanya untuk pekerjaan yang benar-benar terjadi. `ms` nol berarti sampai
  // pekerjaannya selesai.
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
    const line = document.createElement('span');
    line.textContent = text;
    bubble.append(line);
    if (action) {
      const button = document.createElement('button');
      button.type = 'button';
      button.tabIndex = -1; // jalan keyboard ke hasil yang sama ada di menu Tim
      button.textContent = action;
      button.addEventListener('click', () => { quiet(id); onAction(); });
      bubble.append(button);
    }
    it.bubble = bubble;
    it.el.classList.add('saying');
    it.el.append(bubble);
    if (ms) it.timer = setTimeout(() => quiet(id), ms);
  }

  return {
    say,
    quiet,
    setHovered(id) { hoveredId = id; },
    // Langsung di elemennya, tidak menunggu frame kanvas berikutnya.
    setSelected(id) {
      selectedId = id;
      for (const [key, { el }] of items) el.classList.toggle('selected', key === id);
    },
  };
}
