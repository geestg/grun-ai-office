import * as THREE from 'three';

// Label DOM di atas kanvas: tag nama karakter, label ruang, dan label lantai.
// Semua posisi dalam koordinat kanvas; kontainer berada di dalam #stage.
export function createTags(stage, container, { onFloor } = {}) {
  const { office } = stage;
  const v = new THREE.Vector3();

  // ---------- tag karakter lantai 1 (Operations punya tombol sendiri di main.js) ----------
  const items = new Map();
  for (const c of office.chars) {
    const el = document.createElement('div');
    el.className = 'tag';
    el.innerHTML = '<span class="s"></span><span class="n"></span><small></small><span class="st"></span>';
    el.querySelector('.n').textContent = c.agent.name;
    el.querySelector('small').textContent = c.agent.role;
    container.appendChild(el);
    const single = office.chars.filter((x) => x.agent.division === c.agent.division).length === 1;
    items.set(c.agent.id, { c, el, st: el.querySelector('.st'), last: '', single, level: 1 });
  }

  // ---------- label ruang: ringkas (nama) secara default, lengkap (anggota) saat hover ----------
  const rooms = new Map();
  for (const room of office.rooms.values()) {
    const el = document.createElement('div');
    el.className = 'room-label';
    el.dataset.room = room.id;
    const name = document.createElement('b');
    name.textContent = room.name;
    const more = document.createElement('span');
    more.textContent = room.members.join(' · ');
    el.append(name, more);
    container.appendChild(el);
    const y = office.levels.get(room.level).y + office.roomTop + 0.5;
    rooms.set(room.id, { el, level: room.level, anchor: new THREE.Vector3(room.center.x, y, room.center.z - room.d / 2), last: '' });
  }

  // ---------- label lantai: di celah kiri antara dua lantai, bisa diklik untuk fokus ----------
  const floors = new Map();
  const levels = [...office.levels.values()].sort((a, b) => a.level - b.level);
  const tips = levels.map((l) => new THREE.Vector3(l.bounds.minX - 2.2, l.y, l.bounds.maxZ + 2.2));
  levels.forEach((l, index) => {
    const el = document.createElement('button');
    el.type = 'button';
    el.className = 'floor-label';
    el.tabIndex = -1; // padanan keyboard: tombol di #floor-focus
    el.dataset.level = l.level;
    el.style.setProperty('--c', l.color);
    const n = document.createElement('b');
    n.textContent = l.level;
    const t = document.createElement('span');
    t.textContent = l.name;
    el.append(n, t);
    el.setAttribute('aria-label', `Fokus ke Lantai ${l.level}: ${l.name}`);
    el.addEventListener('click', () => onFloor?.(l.level));
    container.appendChild(el);
    floors.set(l.level, { el, index });
  });

  let hoveredId = null;
  let selectedId = null;
  let hoveredRoom = null;

  stage.onFrame(() => {
    const scale = stage.scale;
    const focused = stage.floor;
    // Tag kepala hanya saat skala cukup besar supaya tidak menumpuk dengan label ruang.
    const showHeads = scale >= 30;
    const showAll = scale >= 52;

    for (const [id, it] of items) {
      const { c, el } = it;
      const active = c.status !== 'idle' || id === hoveredId || id === selectedId;
      const visible = active || (it.level === focused && (showAll || (showHeads && (c.agent.leader || it.single))));
      c.headAnchor(v);
      const p = stage.project(v);
      const on = visible && p.visible;
      const state = `${on ? 1 : 0}|${c.status}|${id === selectedId ? 1 : 0}`;
      if (state !== it.last) {
        it.last = state;
        el.classList.toggle('on', on);
        el.classList.toggle('working', c.status === 'working');
        el.classList.toggle('done', c.status === 'done');
        el.classList.toggle('selected', id === selectedId);
        it.st.textContent = c.status === 'working' ? 'mengetik…' : c.status === 'done' ? 'selesai' : '';
      }
      if (on) el.style.transform = `translate3d(${p.x.toFixed(1)}px, ${p.y.toFixed(1)}px, 0) translate(-50%, -100%)`;
    }

    for (const [id, it] of rooms) {
      const p = stage.project(it.anchor);
      const state = `${p.visible ? 1 : 0}|${id === hoveredRoom ? 1 : 0}|${it.level === focused ? 1 : 0}`;
      if (state !== it.last) {
        it.last = state;
        it.el.classList.toggle('on', p.visible);
        it.el.classList.toggle('full', id === hoveredRoom);
        it.el.classList.toggle('far', it.level !== focused);
      }
      it.el.style.transform = `translate3d(${p.x.toFixed(1)}px, ${p.y.toFixed(1)}px, 0) translate(-50%, -100%)`;
    }

    // Label lantai di sepertiga bawah (lantai 1) dan atas (lantai 2) celah antara ujung kiri kedua lantai.
    const [a, b] = tips.map((t) => stage.project(t));
    for (const [level, it] of floors) {
      const t = it.index === 0 ? 0.4 : 0.7;
      const x = Math.max(8, a.x + 10);
      const y = a.y + (b.y - a.y) * t;
      it.el.style.transform = `translate3d(${x.toFixed(1)}px, ${y.toFixed(1)}px, 0) translateY(-50%)`;
      it.el.classList.toggle('active', level === focused);
      it.el.setAttribute('aria-pressed', String(level === focused));
    }
  });

  return {
    setHovered(id) { hoveredId = id; },
    setSelected(id) { selectedId = id; },
    setRoom(id) { hoveredRoom = id; },
  };
}
