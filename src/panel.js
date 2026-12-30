import { agentById } from '../shared/roster.js';
import { createLinkedin, LINKEDIN_ACCOUNTS, LINKEDIN_AGENT } from './linkedin.js';
import { createSales, SALES_AGENT, SALES_VIEW } from './sales.js';

// Panel laporan di samping kantor: tayangan LinkedIn dan Sales Production dengan pilihan akun, properti,
// dan periode. Tidak ada percakapan di sini; pertanyaan dibuka lewat Koordinator.
export function createPanel({ onView, onClose, onNeedCode, canLoad, onAsk }) {
  const $ = (id) => document.getElementById(id);
  const linkedin = createLinkedin({ onAccount: onView, onNeedCode });
  const sales = createSales({ onNeedCode, onLatest: () => onView(SALES_VIEW), onAsk });
  const views = {
    [LINKEDIN_AGENT]: { el: $('linkedin'), load: linkedin.load, stop: linkedin.stop, first: LINKEDIN_ACCOUNTS[0][0] },
    [SALES_AGENT]: { el: $('sales'), load: sales.load, stop: sales.stop, first: SALES_VIEW },
  };
  let current = '';
  let view = '';
  $('btn-close').addEventListener('click', () => onClose());
  const load = () => { if (current && canLoad()) views[current].load(view); };
  return {
    open(id, next) {
      const changed = id !== current || next !== view;
      [current, view] = [id, next];
      $('who-name').textContent = agentById(id).name;
      for (const [key, item] of Object.entries(views)) {
        item.el.hidden = key !== id;
        if (key !== id) item.stop();
      }
      if (changed) load();
    },
    load,
    focus: () => $('panel').focus({ preventScroll: true }),
    close() {
      for (const item of Object.values(views)) item.stop();
      current = view = '';
    },
    first: (id) => views[id]?.first,
  };
}
