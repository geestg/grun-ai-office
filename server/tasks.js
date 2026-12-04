import { randomUUID } from 'node:crypto';
import { mkdirSync, readFileSync, readdirSync, renameSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { agentById } from '../shared/roster.js';
import { planTask } from './delegate.js';
import { buildSystemPrompt } from './prompts.js';

export const state = (name) => `TASK_STATE_${name}`;
const live = new Set([state('SUBMITTED'), state('WORKING')]);
const now = () => new Date().toISOString();
const error = (message, code = -32602) => Object.assign(new Error(message), { rpcCode: code });
export const agentMessage = (text) => ({ role: 'ROLE_AGENT', messageId: randomUUID(), parts: [{ text }] });
export const textOf = (message) => message.parts.map((part) => part.text).join('\n');
const resultOf = (task) => task.artifacts?.[0]?.parts?.[0]?.text || task.status.message?.parts?.[0]?.text || '';

export class TaskStore {
  constructor(directory) {
    this.directory = directory;
    this.records = new Map();
    mkdirSync(directory, { recursive: true, mode: 0o700 });
    for (const name of readdirSync(directory).filter((file) => /^[a-f\d-]{36}\.json$/.test(file))) {
      const task = JSON.parse(readFileSync(join(directory, name), 'utf8'));
      if (live.has(task.status.state)) {
        task.status = { state: state('FAILED'), timestamp: now(), message: agentMessage('Server berhenti saat tugas berjalan. Ajukan tugas kembali.') };
        this.save(task);
      } else this.records.set(task.id, task);
    }
  }

  save(task) {
    const file = join(this.directory, `${task.id}.json`);
    writeFileSync(file + '.tmp', JSON.stringify(task), { mode: 0o600 });
    renameSync(file + '.tmp', file);
    this.records.set(task.id, task);
  }
}

export class TaskRuntime {
  constructor(store, run, maxTokens) {
    this.store = store;
    this.run = run;
    this.maxTokens = maxTokens;
    this.controllers = new Map();
  }

  get(agentId, taskId) {
    const task = this.store.records.get(taskId);
    if (task?.metadata.agentId !== agentId) throw error('Tugas tidak ditemukan.', -32001);
    return task;
  }

  list(agentId, { contextId, status } = {}) {
    return [...this.store.records.values()]
      .filter((task) => task.metadata.agentId === agentId && (!contextId || task.contextId === contextId)
        && (!status || task.status.state === status))
      .sort((first, second) => second.metadata.createdAt.localeCompare(first.metadata.createdAt) || second.id.localeCompare(first.id));
  }

  cancel(agentId, taskId) {
    const task = this.get(agentId, taskId);
    if (!live.has(task.status.state) && task.status.state !== state('INPUT_REQUIRED')) throw error('Tugas sudah berakhir.', -32002);
    const entry = this.controllers.get(task.id);
    entry?.controller.abort();
    this.update(task, 'CANCELED', entry?.notify, 'Tugas dibatalkan.');
    return task;
  }

  update(task, next, notify, message) {
    task.status = { state: state(next), timestamp: now(), ...(message ? { message: agentMessage(message) } : {}) };
    this.store.save(task);
    notify?.({ task: { id: task.id, contextId: task.contextId, ...task.metadata, state: task.status.state } });
  }

  submit({ agentId, message, conversation, parent, signal, notify = () => {} }) {
    const agent = agentById(agentId);
    if (!agent?.active) throw error('Agen tidak ditemukan.');
    if (!parent && this.controllers.size >= 12) throw error('Antrean penuh. Silakan coba kembali.', -32603);
    let task;
    if (message.taskId) {
      task = this.get(agentId, message.taskId);
      if (task.metadata.parentTaskId || task.status.state !== state('INPUT_REQUIRED')) throw error('Tugas sedang berjalan atau sudah berakhir.');
      if (message.contextId && message.contextId !== task.contextId) throw error('Konteks tugas tidak cocok.');
      if (task.history.some((item) => item.messageId === message.messageId)) throw error('Pesan sudah pernah diproses.');
    } else {
      const duplicate = this.list(agentId).find((record) => record.history.some((item) => item.messageId === message.messageId));
      if (duplicate) throw error('ID pesan sudah digunakan.');
      const id = randomUUID();
      task = {
        id, contextId: parent?.contextId || message.contextId || randomUUID(), history: [], artifacts: [],
        metadata: {
          agentId, rootTaskId: parent?.metadata.rootTaskId || id, createdAt: now(),
          ...(parent ? { parentTaskId: parent.id, fromAgentId: parent.metadata.agentId } : {}),
        },
      };
    }

    task.history = [...task.history.slice(-17), { ...message, taskId: task.id, contextId: task.contextId }];
    this.update(task, 'SUBMITTED', notify);
    const controller = new AbortController();
    const combined = signal ? AbortSignal.any([signal, controller.signal]) : controller.signal;
    this.controllers.set(task.id, { controller, notify });
    const done = Promise.resolve().then(async () => {
      try {
        combined.throwIfAborted();
        this.update(task, 'WORKING', notify);
        const messages = conversation || task.history.map((item) => ({
          role: item.role === 'ROLE_AGENT' ? 'assistant' : 'user', content: textOf(item),
        }));
        const output = await this.execute({ task, agent, messages, signal: combined, notify, leaf: Boolean(parent) });
        combined.throwIfAborted();
        if (output.question) {
          task.history.push(agentMessage(output.question));
          this.update(task, 'INPUT_REQUIRED', notify, output.question);
        } else {
          task.artifacts = [{ artifactId: randomUUID(), name: `Hasil ${agent.name}`, parts: [{ text: output.text }] }];
          if (output.partial) task.metadata.partial = true;
          this.update(task, 'COMPLETED', notify);
        }
      } catch (cause) {
        if (!combined.aborted) {
          this.update(task, 'FAILED', notify, cause.rpcCode || cause.local ? cause.message : 'Pemrosesan gagal. Periksa backend dan Ollama.');
        } else if (task.status.state !== state('CANCELED')) {
          this.update(task, 'CANCELED', notify, 'Tugas dibatalkan.');
        }
      } finally {
        this.controllers.delete(task.id);
      }
      return task;
    });
    return { task, done };
  }

  async generate({ agent, messages, signal, notify, system = buildSystemPrompt(agent) }) {
    let text = '';
    await this.run({ agent, system, messages, signal, maxTokens: this.maxTokens, onText: (chunk) => {
      text += chunk;
      notify?.({ t: chunk });
    } });
    if (!text.trim()) throw error('Ollama mengembalikan hasil kosong.', -32603);
    return { text: text.trim() };
  }

  async execute({ task, agent, messages, signal, notify, leaf }) {
    if (leaf) return this.generate({ agent, messages, signal });
    const plan = await planTask({ agent, messages, signal, run: this.run });
    if (plan.action === 'reply') return this.generate({ agent, messages, signal, notify });
    if (plan.action === 'clarify') {
      notify({ t: plan.question });
      return { question: plan.question };
    }
    const results = [];
    for (const item of plan.tasks) {
      signal.throwIfAborted();
      const child = this.submit({
        agentId: item.target, parent: task, signal, notify,
        message: {
          role: 'ROLE_USER', messageId: randomUUID(),
          parts: [{ text: `Penugasan dari ${agent.name}: ${item.brief}\n\nKonteks tugas dari pemohon:\n${messages.slice(-5).map((entry) => `${entry.role}: ${entry.content}`).join('\n').slice(-10000)}` }],
        },
      });
      results.push(await child.done);
    }
    signal.throwIfAborted();
    const completed = results.filter((child) => child.status.state === state('COMPLETED'));
    if (!completed.length) throw error('Agen tujuan belum menghasilkan jawaban. Periksa status tugas turunannya.', -32603);
    if (plan.action === 'handoff') {
      const text = resultOf(completed[0]);
      notify({ t: text });
      return { text };
    }
    const outputs = results.map((child) => ({
      agent: agentById(child.metadata.agentId).name, taskId: child.id, status: child.status.state, result: resultOf(child).slice(0, 1900),
    }));
    const summary = await this.generate({
      agent, signal, notify,
      system: buildSystemPrompt(agent) + '\nRangkum hasil agen yang tercantum. Sebut bagian yang gagal atau belum terverifikasi.',
      messages: [{ role: 'user', content: JSON.stringify({ request: messages.at(-1).content, results: outputs }) }],
    });
    return { ...summary, partial: completed.length !== results.length };
  }
}
