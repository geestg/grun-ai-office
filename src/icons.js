// Satu set ikon garis (viewBox 24, currentColor). Ukuran 16 px dan garis 1,5 px diatur CSS lewat .ico.
const PATHS = {
  close: 'M6 6l12 12M18 6L6 18',
  download: 'M12 4v11m-5-5l5 5 5-5M5 20h14',
  reset: 'M4 12a8 8 0 1 0 2.4-5.7M4 4v5h5',
  send: 'M12 19V5m-6 6l6-6 6 6',
  external: 'M8 16L16 8m-7 0h7v7',
  'chevron-down': 'M6 9l6 6 6-6',
  expand: 'M14 4h6v6M20 4l-7 7M10 20H4v-6M4 20l7-7',
  'arrow-right': 'M5 12h13m-5-5l5 5-5 5',
  'chevron-left': 'M15 6l-6 6 6 6',
  'chevron-right': 'M9 6l6 6-6 6',
  back: 'M19 12H6m5-5l-5 5 5 5',
  search: 'M11 5a6 6 0 1 0 0 12 6 6 0 0 0 0-12zM15.5 15.5L20 20',
  check: 'M5 12.5l4.5 4.5L19 7.5',
  refresh: 'M5 12a7 7 0 0 1 12-4.9L19 9M19 5v4h-4M19 12a7 7 0 0 1-12 4.9L5 15M5 19v-4h4',
  bell: 'M6 10a6 6 0 0 1 12 0c0 5 2 6 2 7H4c0-1 2-2 2-7zM10 20h4',
  chat: 'M5 5h14v11H10l-5 4z',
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
