import { test } from 'node:test';
import assert from 'node:assert/strict';
import { serverCommand, whyTitle } from '../server';

test('server command: setting, then CURATOR_BIN, then PATH', () => {
  assert.deepEqual(serverCommand('/opt/curator', {}), { command: '/opt/curator', args: ['lsp'] });
  assert.deepEqual(serverCommand('  ', { CURATOR_BIN: '/x/curator' }), { command: '/x/curator', args: ['lsp'] });
  assert.deepEqual(serverCommand(undefined, {}), { command: 'curator', args: ['lsp'] });
});

test('notes title', () => {
  assert.equal(whyTitle('/p/src/Card.tsx', 'Card.onPress'), 'Curator notes: Card.tsx › Card.onPress');
  assert.equal(whyTitle('C:\\p\\Card.tsx', '(file)'), 'Curator notes: Card.tsx');
});
