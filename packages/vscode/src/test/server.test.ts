import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, realpathSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { projectBinary, serverCommand, whyTitle } from '../server';

const pkg = (dir: string, name: string) => {
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, 'package.json'), JSON.stringify({ name, version: '0.1.0' }));
};

/** A project as `npm i -D codecurator` lays it out (flat node_modules). Returns [project, binary]. */
function npmProject(platform = 'darwin', arch = 'arm64'): [string, string] {
  const root = realpathSync(mkdtempSync(join(tmpdir(), 'curator-npm-')));
  pkg(root, 'app');
  pkg(join(root, 'node_modules/codecurator'), 'codecurator');
  const cli = join(root, `node_modules/@codecurator/cli-${platform}-${arch}`);
  pkg(cli, `@codecurator/cli-${platform}-${arch}`);
  const exe = join(cli, 'bin', platform === 'win32' ? 'curator.exe' : 'curator');
  mkdirSync(join(cli, 'bin'));
  writeFileSync(exe, '');
  return [root, exe];
}

test('project binary: npm layout, also from a subfolder', () => {
  const [root, exe] = npmProject();
  assert.equal(projectBinary(root, 'darwin', 'arm64'), exe);
  mkdirSync(join(root, 'src/screens'), { recursive: true });
  assert.equal(projectBinary(join(root, 'src/screens'), 'darwin', 'arm64'), exe);
});

test('project binary: Windows name', () => {
  const [root, exe] = npmProject('win32', 'x64');
  assert.equal(projectBinary(root, 'win32', 'x64'), exe);
  assert.ok(exe.endsWith('curator.exe'));
});

test('project binary: pnpm layout (platform package only next to codecurator in the store)', () => {
  const root = realpathSync(mkdtempSync(join(tmpdir(), 'curator-pnpm-')));
  pkg(root, 'app');
  const store = join(root, 'node_modules/.pnpm/codecurator@0.1.0/node_modules');
  pkg(join(store, 'codecurator'), 'codecurator');
  const cli = join(store, '@codecurator/cli-linux-x64');
  pkg(cli, '@codecurator/cli-linux-x64');
  mkdirSync(join(cli, 'bin'));
  writeFileSync(join(cli, 'bin/curator'), '');
  symlinkSync(join(store, 'codecurator'), join(root, 'node_modules/codecurator'), 'dir');
  assert.equal(projectBinary(root, 'linux', 'x64'), join(cli, 'bin/curator'));
});

test('project binary: none when not installed, or the platform package is missing', () => {
  const empty = realpathSync(mkdtempSync(join(tmpdir(), 'curator-none-')));
  assert.equal(projectBinary(empty, 'darwin', 'arm64'), undefined);
  const [root] = npmProject('darwin', 'arm64');
  assert.equal(projectBinary(root, 'linux', 'x64'), undefined);
});

test('server command: setting, then CURATOR_BIN, then the project, then PATH', () => {
  const [root, exe] = npmProject(process.platform, process.arch);
  assert.deepEqual(serverCommand('/opt/curator', {}, [root]), { command: '/opt/curator', args: ['lsp'] });
  assert.deepEqual(serverCommand('  ', { CURATOR_BIN: '/x/curator' }, [root]), { command: '/x/curator', args: ['lsp'] });
  assert.deepEqual(serverCommand(undefined, {}, [root]), { command: exe, args: ['lsp'] });
  assert.deepEqual(serverCommand(undefined, {}, []), { command: 'curator', args: ['lsp'] });
  assert.deepEqual(serverCommand(undefined, {}), { command: 'curator', args: ['lsp'] });
});

test('notes title', () => {
  assert.equal(whyTitle('/p/src/Card.tsx', 'Card.onPress'), 'Curator notes: Card.tsx › Card.onPress');
  assert.equal(whyTitle('C:\\p\\Card.tsx', '(file)'), 'Curator notes: Card.tsx');
});
