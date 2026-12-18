// Runs the real WebAssembly build: cargo build -p curator_wasm --target wasm32-unknown-unknown --release
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { loadCurator, diffLines } from '../curator.js';

const wasm = readFileSync(fileURLToPath(new URL('../../../target/wasm32-unknown-unknown/release/curator_wasm.wasm', import.meta.url)));

test('curates in WebAssembly', async () => {
  const { run } = await loadCurator(wasm);
  const r = run({
    path: 'src/Card.tsx',
    source: "import {useState} from 'react';\nimport {x} from './x';\nexport function Card() {\n  const on = () => set(!v);\n  const [v, set] = useState(false);\n  return <B on={on} />;\n}\n",
  });
  assert.equal(r.error, null);
  assert.equal(r.changed, true);
  assert.doesNotMatch(r.output, /\.\/x/);
  assert.match(r.output, /useState\(false\);\n\n  const on/);
  assert.match(r.outline, /Card component/);
  // Many calls: memory is freed, results stay right.
  for (let i = 0; i < 200; i++) assert.equal(run({ path: 'a.ts', source: `export const a${i} = ${i};\n` }).changed, false);
  assert.match(run({ path: 'a.ts', source: 'const = ;' }).findings[0].code, /parse-error/);
  assert.match(run({ path: 'a.ts', source: '', settings: { clean: { nope: 1 } } }).error, /^settings:/);
});

test('line diff', () => {
  assert.deepEqual(diffLines('a\nb\nc', 'b\na\nc').map((d) => d.op + d.line), ['-a', ' b', '+a', ' c']);
});
