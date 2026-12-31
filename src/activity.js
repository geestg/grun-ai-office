import { AGENTS, FLOORS } from '../shared/roster.js';
import { functionOfAgent, functionOfKind } from './functions.js';
import { dataDate, KINDS, moment } from './reports.js';

// Siapa yang ada di Kantor, apa yang sedang dikerjakannya, dan apa yang terjadi saat karakternya diklik. Hanya Koordinator
// yang membuka halaman kerjanya. Karakter lain menyebut nama, status, dan pekerjaannya di bubble yang hilang sendiri.
// Isinya berasal dari tugas yang sedang berjalan, laporan tersimpan, atau alasan sumber; tidak ada pekerjaan karangan.
export const WORKSPACE_AGENT = 'coordinator';
export const CHARACTERS = [...AGENTS, ...FLOORS.flatMap(({ character }) => (character ? [character] : []))];

export function pickCharacter(id, { openWorkspace, showBubble }) {
  if (id === WORKSPACE_AGENT) openWorkspace(); else showBubble(id);
}

const TASKS = { COMPLETED: 'selesai', FAILED: 'gagal', CANCELED: 'dibatalkan', INPUT_REQUIRED: 'menunggu keterangan manajer' };
const RUNNING = ['SUBMITTED', 'WORKING'];
const sentence = (text) => `${text.split(/(?<=\.) (?=\p{Lu})/u)[0].replace(/\.$/, '')}.`;

// `live` berisi pekerjaan yang sedang berjalan di kantor ini menurut agennya; `feed` hasil terakhir dari backend.
export function activityOf(id, { live = new Map(), feed = null } = {}, now = new Date()) {
  if (live.has(id)) return { state: 'working', status: 'Bekerja', work: live.get(id) };
  const idle = (work) => ({ state: 'idle', status: 'Siaga', work });
  if (!feed) return idle('Riwayat pekerjaan belum dimuat.');
  const known = feed.agents.find(({ agent }) => agent === id);
  const task = known?.task;
  const phase = task?.state.replace('TASK_STATE_', '');
  if (RUNNING.includes(phase)) return { state: 'working', status: 'Bekerja', work: `Mengerjakan tugas sejak ${moment(task.at, now)}` };
  const entry = known?.report ? feed.reports.find((item) => item.id === known.report) : feed.reports.find(({ agent }) => agent === id);
  const at = entry && (entry.checked_at || entry.created_at);
  // Yang paling akhir terjadi: laporan yang diperiksa, atau tugas yang diminta lewat Koordinator.
  if (entry && !(task && Date.parse(task.at) > Date.parse(at))) {
    const name = functionOfKind(entry.kind)?.name || KINDS[entry.kind] || entry.title;
    const dated = entry.kind !== 'morning-board' && dataDate(entry.period);
    return idle(`Terakhir: ${name}${dated ? `, data ${dated}` : ''}. Diperiksa ${moment(at, now)}.`);
  }
  if (TASKS[phase]) return idle(`Tugas terakhir ${TASKS[phase]}, ${moment(task.at, now)}.`);
  const reason = known?.reason || feed.functions?.find((item) => item.id === functionOfAgent(id)?.id)?.reason;
  return idle(reason ? sentence(reason) : 'Belum ada pekerjaan yang tercatat.');
}
