import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { agentsIn, listNames, sharedAlready } from '../ai';

test('finds the agents set up in a project', () => {
  const dir = mkdtempSync(join(tmpdir(), 'curator-ai-'));
  assert.deepEqual(agentsIn(dir), []);
  writeFileSync(join(dir, 'CLAUDE.md'), '# x\n');
  mkdirSync(join(dir, '.cursor'));
  assert.deepEqual(agentsIn(dir), ['Claude Code', 'Cursor']);
});

test('reads `curator ai status --json`', () => {
  assert.equal(sharedAlready('{"complete": true}'), true);
  assert.equal(sharedAlready('{"complete": false, "missing": ["mcp"]}'), false);
  assert.equal(sharedAlready('not json'), false);
});

test('lists names in a sentence', () => {
  assert.equal(listNames(['Cursor']), 'Cursor');
  assert.equal(listNames(['Claude Code', 'Cursor', 'Windsurf']), 'Claude Code, Cursor and Windsurf');
});
