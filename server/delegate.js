import { agentById, discoverAgents } from '../shared/roster.js';
import { buildSystemPrompt } from './prompts.js';

const MAX_RECIPIENTS = 3;

export function command(text) {
  const handoff = text.match(/^\/handoff\s+(\S+)\s+([\s\S]+)$/i);
  if (handoff) return { action: 'handoff', target: handoff[1].toLowerCase(), brief: handoff[2].trim() };
  if (/^\/handoff\b/i.test(text)) return { action: 'clarify', question: 'Gunakan /handoff <id-agen-atau-skill> <tugas>.' };
  return { action: 'plan', force: /^\/tim\b/i.test(text) };
}

export function parsePlan(text, agent) {
  try {
    const candidate = JSON.parse(text);
    if (candidate.action === 'reply') return { action: 'reply' };
    if (candidate.action === 'clarify' && typeof candidate.question === 'string' && candidate.question.trim()) {
      return { action: 'clarify', question: candidate.question.trim().slice(0, 700) };
    }
    if (!['delegate', 'handoff'].includes(candidate.action) || !Array.isArray(candidate.tasks)) return null;
    const unique = new Map();
    for (const item of candidate.tasks) {
      const target = typeof item?.target === 'string' && agentById(item.target);
      if (!target?.active || target.id === agent.id || unique.has(target.id) || typeof item.brief !== 'string' || !item.brief.trim()) continue;
      unique.set(target.id, { target: target.id, brief: item.brief.trim().slice(0, 1000) });
      if (unique.size === (candidate.action === 'handoff' ? 1 : MAX_RECIPIENTS)) break;
    }
    return unique.size ? { action: candidate.action, tasks: [...unique.values()] } : null;
  } catch {
    return null;
  }
}

export async function planTask({ agent, messages, run, signal }) {
  const request = command(messages.at(-1).content);
  if (request.action === 'clarify') return request;
  if (request.action === 'handoff') {
    const target = agentById(request.target) || discoverAgents().find((candidate) =>
      candidate.skills.some((skill) => skill.id === request.target));
    if (!target?.active || target.id === agent.id || !request.brief) {
      return { action: 'clarify', question: 'Pilih ID agen lain atau ID skill dari direktori agen, lalu sertakan tugasnya.' };
    }
    return { action: 'handoff', tasks: [{ target: target.id, brief: request.brief }] };
  }
  const team = discoverAgents().filter((candidate) => candidate.id !== agent.id);
  const format = {
    type: 'object',
    required: ['action', 'question', 'tasks'],
    properties: {
      action: { enum: ['reply', 'clarify', 'delegate', 'handoff'] },
      question: { type: 'string' },
      tasks: {
        type: 'array', maxItems: MAX_RECIPIENTS,
        items: {
          type: 'object', required: ['target', 'brief'],
          properties: { target: { enum: team.map((candidate) => candidate.id) }, brief: { type: 'string' } },
        },
      },
    },
  };
  let json = '';
  const system = [
    buildSystemPrompt(agent), 'MODE PERENCANAAN TUGAS. Pilih satu action.',
    'reply: agen ini mampu menjawab sendiri. clarify: tujuan atau input penting belum jelas; tulis satu pertanyaan spesifik.',
    'delegate: perlu satu sampai tiga spesialis dan agen ini merangkum hasil. handoff: tepat satu spesialis mengambil alih hasil akhir.',
    request.force ? 'Pengguna meminta kerja tim melalui /tim: pilih delegate bila ada spesialis yang relevan.' : 'Rutekan secara otomatis bila keahlian agen lain diperlukan.',
    'Satu tugas per agen. Brief berisi tujuan dan hasil yang diharapkan. Jangan merencanakan tindakan eksternal yang tidak tersedia.',
    ...team.map((item) => `${item.id} | ${item.skills.map((skill) => skill.id).join(', ')} | ${item.focus}`),
  ].join('\n');
  await run({ agent, system, messages, format, maxTokens: 600, signal, onText: (chunk) => { json += chunk; } });
  const plan = parsePlan(json, agent);
  if (!plan && request.force) return { action: 'clarify', question: 'Rencana delegasi belum valid. Sebutkan hasil dan spesialis yang ingin dilibatkan, atau gunakan /handoff.' };
  return plan || { action: 'reply' };
}
