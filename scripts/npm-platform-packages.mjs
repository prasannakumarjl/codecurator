// Make the @codecurator/cli-<os>-<cpu> packages from release binaries.
// Usage: node scripts/npm-platform-packages.mjs <binaries-dir> <out-dir> <version>
// <binaries-dir>/<rust-target>/curator[.exe] → <out-dir>/cli-<os>-<cpu>/{package.json,bin/curator[.exe]}
import { chmodSync, copyFileSync, existsSync, mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

export const TARGETS = {
  'aarch64-apple-darwin': ['darwin', 'arm64'],
  'x86_64-apple-darwin': ['darwin', 'x64'],
  'aarch64-unknown-linux-musl': ['linux', 'arm64'],
  'x86_64-unknown-linux-musl': ['linux', 'x64'],
  'x86_64-pc-windows-msvc': ['win32', 'x64'],
};

const [bins, out, version] = process.argv.slice(2);
if (!bins || !out || !version) throw new Error('usage: npm-platform-packages.mjs <binaries-dir> <out-dir> <version>');
for (const [target, [os, cpu]] of Object.entries(TARGETS)) {
  const exe = os === 'win32' ? 'curator.exe' : 'curator';
  const from = join(bins, target, exe);
  if (!existsSync(from)) throw new Error(`missing ${from}`);
  const dir = join(out, `cli-${os}-${cpu}`);
  mkdirSync(join(dir, 'bin'), { recursive: true });
  copyFileSync(from, join(dir, 'bin', exe));
  chmodSync(join(dir, 'bin', exe), 0o755);
  writeFileSync(
    join(dir, 'package.json'),
    JSON.stringify(
      {
        name: `@codecurator/cli-${os}-${cpu}`,
        version,
        description: `The curator binary for ${os}-${cpu}. Install \`codecurator\` instead.`,
        license: 'MIT',
        repository: { type: 'git', url: 'git+https://github.com/prasannakumarjl/codecurator.git' },
        os: [os],
        cpu: [cpu],
        files: ['bin'],
        preferUnplugged: true,
      },
      null,
      2,
    ) + '\n',
  );
  console.log(dir);
}
