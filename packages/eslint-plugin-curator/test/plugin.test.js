import { test } from 'node:test';
import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';
import path from 'node:path';
import fs from 'node:fs';
import { Linter } from 'eslint';
import plugin from '../index.js';

const here = path.dirname(fileURLToPath(import.meta.url));
process.env.CURATOR_BIN ??= path.join(here, '../../../target/release/curator');

const config = [
  {
    files: ['**/*.ts', '**/*.tsx'],
    ...plugin.configs.recommended,
    languageOptions: { parserOptions: { ecmaFeatures: { jsx: true } } },
  },
];

test('reports and fixes an uncurated file', () => {
  const linter = new Linter();
  const code = "import {x} from './x';\nexport const a = 1;\n";
  const messages = linter.verify(code, config, { filename: path.join(here, 'a.ts') });
  assert.equal(messages.length, 1);
  assert.equal(messages[0].ruleId, 'curator/curated');
  assert.match(messages[0].message, /Not curated: removed unused import `x`/);
  const fixed = linter.verifyAndFix(code, config, { filename: path.join(here, 'a.ts') });
  assert.equal(fixed.output, 'export const a = 1;\n');
  assert.equal(fixed.messages.length, 0);
});

test('a curated file is quiet', () => {
  const linter = new Linter();
  const messages = linter.verify('export const a = 1;\n', config, { filename: path.join(here, 'b.ts') });
  assert.deepEqual(messages, []);
});

test('warnings are reported at their line', () => {
  // Report-only rules are warnings when the config asks for them.
  const dir = fs.mkdtempSync(path.join(here, 'tmp-'));
  fs.writeFileSync(path.join(dir, 'curator.config.json'), '{ "clean": { "rules": { "lintSuppressions": "report" } } }');
  const linter = new Linter();
  const code = 'export const a = 1;\n// eslint-disable-next-line\nexport const b = 2;\n';
  const messages = linter.verify(code, config, { filename: path.join(dir, 'c.ts') });
  fs.rmSync(dir, { recursive: true, force: true });
  const finding = messages.find((m) => /lint-suppression/.test(m.message));
  assert.ok(finding, JSON.stringify(messages));
  assert.equal(finding.line, 2);
});
