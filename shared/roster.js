import roster from './roster.json' with { type: 'json' };

export const { office: OFFICE, skin: SKIN, floors: FLOORS, divisions: DIVISIONS, agents: AGENTS } = roster;
export const floorByLevel = (level) => FLOORS.find((floor) => floor.level === level);
export const agentById = (id) => AGENTS.find((agent) => agent.id === id);
export const divisionById = (id) => DIVISIONS.find((division) => division.id === id);
export const agentsOf = (id) => AGENTS.filter((agent) => agent.division === id);

export function discoverAgents(skill = '') {
  const query = skill.trim().toLowerCase();
  return AGENTS.filter((agent) => agent.active && (!query || agent.skills.some((item) =>
    [item.id, item.name, ...item.tags].some((value) => value.toLowerCase().includes(query))
  )));
}
