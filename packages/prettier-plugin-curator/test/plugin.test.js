// Runs Prettier with the plugin against the debug build of `curator` (cargo build first).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import * as prettier from 'prettier';
import * as plugin from '../index.js';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '../../..');
const curatorPath = process.env.CURATOR_BIN || join(root, 'target/debug/curator');
assert.ok(existsSync(curatorPath), `build the CLI first: ${curatorPath}`);

const input = `import {useState} from 'react'
import {unused} from './unused'
export function Card({title}) {
  const onPress = () => setOpen(!open)
  const [open, setOpen] = useState(false)
  return <Button title={title} onPress={onPress} />
}
`;

const format = (text, extra = {}) =>
  prettier.format(text, { parser: 'typescript', filepath: 'src/Card.tsx', plugins: [plugin], curatorPath, ...extra });

test('curates, then formats', async () => {
  const out = await format(input);
  assert.equal(
    out,
    `import { useState } from "react";
export function Card({ title }) {
  const [open, setOpen] = useState(false);

  const onPress = () => setOpen(!open);

  return <Button title={title} onPress={onPress} />;
}
`,
  );
  assert.equal(await format(out), out, 'stable');
});

test('organise only keeps unused imports', async () => {
  const out = await format(input, { curatorPasses: 'organise' });
  assert.match(out, /from "\.\/unused"/);
  assert.ok(out.indexOf('useState(false)') < out.indexOf('const onPress'));
});

test('off and babel parser', async () => {
  const off = await format(input, { curatorPasses: 'off' });
  assert.match(off, /unused/);
  // JS at `safe`: a whole unused import stays (the module may run code when it loads).
  const js = await format(input, { parser: 'babel', filepath: 'src/Card.jsx' });
  assert.match(js, /from "\.\/unused"/);
  assert.match(js, /useState\(false\)[\s\S]*const onPress/);
});

test('uses the project config', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'curator-prettier-'));
  writeFileSync(join(dir, 'curator.config.json'), JSON.stringify({ ignore: ['**/*.tsx'] }));
  const out = await format(input, { filepath: join(dir, 'Card.tsx') });
  assert.match(out, /unused/, 'ignored by config: formatted only');
});

test('missing binary: formats without curating', async () => {
  const out = await format(input, { curatorPath: '/nonexistent/curator' });
  assert.match(out, /unused/);
  assert.match(out, /const onPress[\s\S]*useState\(false\)/);
});
