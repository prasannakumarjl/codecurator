'use strict';
// Where the `curator` binary for this platform is: CURATOR_BIN, then the @codecurator/cli-<os>-<cpu> package.
const path = require('node:path');

function binPath() {
  if (process.env.CURATOR_BIN) return process.env.CURATOR_BIN;
  const pkg = `@codecurator/cli-${process.platform}-${process.arch}`;
  const exe = process.platform === 'win32' ? 'curator.exe' : 'curator';
  try {
    return path.join(path.dirname(require.resolve(`${pkg}/package.json`)), 'bin', exe);
  } catch {
    throw new Error(
      `curator: no prebuilt binary for ${process.platform}-${process.arch} (${pkg} is not installed). ` +
        'Reinstall without --no-optional, or set CURATOR_BIN to a curator binary.',
    );
  }
}

module.exports = { binPath };
