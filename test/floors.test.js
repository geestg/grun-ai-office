import assert from 'node:assert/strict';
import test from 'node:test';
import { AGENTS, DIVISIONS, FLOORS, floorByLevel, discoverAgents } from '../shared/roster.js';
import { renderMarkdown } from '../src/md.js';

test('Lantai 1 untuk Sales & Marketing dan lantai 2 untuk Operations & Performance', () => {
  assert.deepEqual(FLOORS.map((floor) => [floor.level, floor.room, floor.name]), [
    [1, 'sales-marketing', 'Sales & Marketing'],
    [2, 'operations-performance', 'Operations & Performance'],
  ]);
  assert.equal(floorByLevel(2).room, 'operations-performance');
  assert.equal(floorByLevel(3), undefined);
});

test('Roster Sales di lantai 1 sama dengan roster backend', () => {
  assert.equal(AGENTS.length, 9);
  assert.equal(DIVISIONS.length, 6);
  assert.equal(AGENTS.filter((agent) => agent.leader).length, 1);
  assert.ok(AGENTS.every((agent) => DIVISIONS.some((division) => division.id === agent.division)));
  assert.deepEqual(discoverAgents('company-reporting').map((agent) => agent.id), ['reporting-desk']);
});

test('Chat menampilkan konten pihak ketiga dengan aman', () => {
  const rendered = renderMarkdown('<img src=x onerror=alert(1)> [x](javascript:alert(1))');
  assert.ok(!rendered.includes('<img'));
  assert.ok(!rendered.includes('<a'));
  assert.match(rendered, /&lt;img/);
});

test('Karakter Operations hanya ada di lantai 2 dan tidak masuk roster agen backend', () => {
  const ops = floorByLevel(2).character;
  assert.equal(ops.id, 'operations-desk');
  assert.ok(ops.name && ops.role && ops.look);
  assert.equal(floorByLevel(1).character, undefined);
  assert.equal(AGENTS.some((agent) => agent.id === ops.id), false);
});
