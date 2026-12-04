import { agentById, discoverAgents, OFFICE } from '../shared/roster.js';

const version = '1.0';

export function agentCard(agent, origin, protectedAccess) {
  const card = {
    name: agent.name,
    description: agent.focus,
    version: '1.0.0',
    provider: { organization: OFFICE.name, url: origin },
    supportedInterfaces: [{ url: `${origin}/api/a2a/${agent.id}`, protocolBinding: 'JSONRPC', protocolVersion: version }],
    capabilities: {},
    defaultInputModes: ['text/plain'],
    defaultOutputModes: ['text/plain'],
    skills: agent.skills.map((skill) => ({ ...skill, description: agent.focus, examples: agent.quick })),
  };
  if (protectedAccess) {
    card.securitySchemes = { token: { httpAuthSecurityScheme: { scheme: 'Bearer' } } };
    card.securityRequirements = [{ schemes: { token: { list: [] } } }];
  }
  return card;
}

export function normalizeMessage(message) {
  if (message?.role !== 'ROLE_USER' || typeof message.messageId !== 'string' || !message.messageId.trim()
    || message.messageId.length > 128 || !Array.isArray(message.parts) || !message.parts.length
    || message.parts.length > 8 || message.parts.some((part) => typeof part?.text !== 'string' || !part.text.trim())
    || message.parts.reduce((length, part) => length + part.text.length, 0) > 4000
    || ['taskId', 'contextId'].some((key) => message[key] !== undefined &&
      (typeof message[key] !== 'string' || !message[key].trim() || message[key].length > 128))) {
    throw Object.assign(new Error('Kirim messageId, role ROLE_USER, dan parts teks hingga 4.000 karakter.'), { rpcCode: -32602 });
  }
  return {
    messageId: message.messageId, role: message.role, parts: message.parts.map(({ text }) => ({ text })),
    ...(message.taskId && { taskId: message.taskId }), ...(message.contextId && { contextId: message.contextId }),
  };
}

function withHistory(task, length) {
  const { history, ...data } = task;
  return length > 0 ? { ...data, history: history.slice(-length) } : data;
}

export function installA2A(app, { runtime, requireAccess, rateLimit, dailyCap, port, protectedAccess }) {
  const origin = (process.env.A2A_PUBLIC_URL || `http://127.0.0.1:${port}`).replace(/\/$/, '');
  const card = (agent) => agentCard(agent, origin, protectedAccess);
  app.get('/.well-known/agent-card.json', (_req, res) => res.json(card(agentById('coordinator'))));
  app.get('/api/agents', (req, res) => {
    const skill = typeof req.query.skill === 'string' ? req.query.skill.slice(0, 100) : '';
    res.json({ agents: discoverAgents(skill).map((agent) => ({ id: agent.id, division: agent.division, card: card(agent) })) });
  });
  app.get('/api/a2a/:agentId/agent-card.json', (req, res) => {
    const agent = agentById(req.params.agentId);
    return agent?.active ? res.json(card(agent)) : res.status(404).json({ error: 'Agen tidak ditemukan.' });
  });

  app.post('/api/a2a/:agentId', requireAccess, rateLimit, async (req, res) => {
    const { agentId } = req.params;
    const { id, method, jsonrpc, params = {} } = req.body || {};
    const respond = (fields) => res.json({ jsonrpc: '2.0', id: typeof id === 'number' || typeof id === 'string' ? id : null, ...fields });
    const fail = (code, message) => respond({ error: { code, message } });
    if (!agentById(agentId)?.active) return res.status(404).json({ error: 'Agen tidak ditemukan.' });
    if (jsonrpc !== '2.0' || typeof method !== 'string' || (typeof id !== 'string' && typeof id !== 'number')) {
      return fail(-32600, 'Permintaan JSON-RPC tidak valid.');
    }
    if ((req.get('a2a-version') || req.query['A2A-Version']) !== version) return fail(-32009, 'Gunakan header A2A-Version: 1.0.');
    if (!params || typeof params !== 'object' || Array.isArray(params)) return fail(-32602, 'params harus objek.');
    try {
      const historyLength = Number.isInteger(params.historyLength) ? params.historyLength : 0;
      switch (method) {
        case 'SendMessage': {
          const message = normalizeMessage(params.message);
          if (params.configuration?.pushNotificationConfig) return fail(-32003, 'Push notifications tidak tersedia.');
          let allowed = false;
          dailyCap(req, res, () => { allowed = true; });
          if (!allowed) return;
          const { task, done } = runtime.submit({ agentId, message });
          return respond({ result: { task: params.configuration?.returnImmediately ? task : await done } });
        }
        case 'GetTask':
          return respond({ result: withHistory(runtime.get(agentId, params.id), historyLength) });
        case 'CancelTask':
          return respond({ result: runtime.cancel(agentId, params.id) });
        case 'ListTasks': {
          const records = runtime.list(agentId, params);
          const size = Math.min(100, Math.max(1, params.pageSize || 25));
          const cursor = params.pageToken ? records.findIndex((task) => task.id === params.pageToken) : -1;
          if (params.pageToken && cursor === -1) return fail(-32602, 'pageToken tidak valid.');
          const items = records.slice(cursor + 1, cursor + 1 + size);
          return respond({ result: {
            tasks: items.map((task) => withHistory(task, historyLength)),
            nextPageToken: records.length > cursor + 1 + size ? items.at(-1).id : '',
            totalSize: records.length,
            pageSize: size,
          } });
        }
        default:
          return fail(-32601, 'Metode tidak didukung.');
      }
    } catch (cause) {
      return fail(cause.rpcCode || -32603, cause.rpcCode ? cause.message : 'Pemrosesan permintaan gagal.');
    }
  });
}
