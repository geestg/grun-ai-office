// roster.json adalah salinan persis dari shared/roster.json di repo backend (geestg/grun-ai-office, milik Asus, hanya dibaca).
// Agen dan ID-nya harus sama dengan yang dilayani backend; lihat README bagian "Kontrak dengan backend".
import roster from './roster.json' with { type: 'json' };
import floors from './floors.json' with { type: 'json' };

export const { office: OFFICE, skin: SKIN, divisions: DIVISIONS, agents: AGENTS } = roster;
export const FLOORS = floors;
export const agentById = (id) => AGENTS.find((agent) => agent.id === id);
export const divisionById = (id) => DIVISIONS.find((division) => division.id === id);
export const agentsOf = (id) => AGENTS.filter((agent) => agent.division === id);
export const floorByLevel = (level) => FLOORS.find((floor) => floor.level === level);

export function discoverAgents(skill = '') {
  const query = skill.trim().toLowerCase();
  return AGENTS.filter((agent) => agent.active && (!query || agent.skills.some((item) =>
    [item.id, item.name, ...item.tags].some((value) => value.toLowerCase().includes(query))
  )));
}
