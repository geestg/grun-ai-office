import { AGENTS, FLOORS } from '../shared/roster.js';
import { moment } from './reports.js';

// Siapa yang ada di Kantor, apa yang sedang dikerjakannya, dan apa yang terjadi saat karakternya diklik. Hanya Koordinator
// yang membuka halaman kerjanya. Karakter lain hanya menyebut pekerjaan yang benar-benar sedang berjalan. Tanpa pekerjaan
// tidak ada bubble dan tidak ada keterangan di menu Tim.
export const WORKSPACE_AGENT = 'coordinator';
export const CHARACTERS = [...AGENTS, ...FLOORS.flatMap(({ character }) => (character ? [character] : []))];

export function pickCharacter(id, { openWorkspace, showBubble }) {
  if (id === WORKSPACE_AGENT) openWorkspace(); else showBubble(id);
}

const RUNNING = ['TASK_STATE_SUBMITTED', 'TASK_STATE_WORKING'];
// `live` berisi pekerjaan yang sedang berjalan di kantor ini menurut agennya; `feed` tugas yang tercatat di backend.
export function workOf(id, { live = new Map(), feed = null } = {}, now = new Date()) {
  if (live.has(id)) return live.get(id);
  const task = feed?.agents.find(({ agent }) => agent === id)?.task;
  return RUNNING.includes(task?.state) ? `Mengerjakan tugas sejak ${moment(task.at, now)}` : '';
}
