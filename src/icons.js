// Satu set ikon garis (viewBox 24, stroke 2, currentColor). Ukuran diatur CSS lewat .ico.
const PATHS = {
  close: 'M6 6l12 12M18 6L6 18',
  download: 'M12 4v11m-5-5l5 5 5-5M5 20h14',
  reset: 'M4 12a8 8 0 1 0 2.4-5.7M4 4v5h5',
  send: 'M12 19V5m-6 6l6-6 6 6',
  external: 'M8 16L16 8m-7 0h7v7',
  'chevron-left': 'M15 6l-6 6 6 6',
  'chevron-right': 'M9 6l6 6-6 6',
  report: 'M7 3h7l4 4v14H7zM14 3v4h4M10 12h5m-5 4h5',
};

export function icon(name) {
  const d = PATHS[name];
  if (!d) throw new Error(`Ikon tidak dikenal: ${name}`);
  return `<svg class="ico" viewBox="0 0 24 24" aria-hidden="true" focusable="false"><path d="${d}"/></svg>`;
}

export function applyIcons(root) {
  for (const el of root.querySelectorAll('[data-icon]')) el.innerHTML = icon(el.dataset.icon);
}

export const ICON_NAMES = Object.keys(PATHS);
